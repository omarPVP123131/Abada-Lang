//! `abaco-ir` — la bajada: IR SSA + ejecución + backend C99 (M2…M32).
//!
//! * [`kernel`] — el núcleo EXACTO compartido Rust/C (`DVal`, `RtErr`,
//!   división redondeada de 5 modos): el espejo documentado del C emitido
//!   (prueba diferencial M2/M11: gcc compila el C y se compara bit a bit).
//! * [`lower`]  — la bajada del AST verificado a SSA con formas φ.
//! * [`opt`]    — plegado constante + copy propagation (idempotente, M5).
//! * [`interp`] — el intérprete de referencia (los oráculos `--exec`).
//! * [`backend_c`] — el backend C99 Zero-Heap (arenas estáticas, E0801)
//!   con ABI documentada y headers `abaco_*.h`.
//! * [`link`]   — la fusión de módulos al IR calificado `{módulo}.{fn}`.
//! * [`mem`]    — el presupuesto de memoria estática por función.
//! * [`json`]   — serialización del IR (`--emit-json`).
//!
//! NOTA M30: `LeerCsv` — I/O de datos estructurada con payload de
//! constantes (ruta/dims/digits/scale); intérprete y C comparten el
//! mismo parser exacto.

//! IR SSA de Ábaco (M2, RFC-0002 §9/§12): cada valor se define una vez,
//! los bucles usan φ para los acumuladores, sin punteros ni GC.
//!
//! Capas: `lower` traduce el AST tipado → IR; `interp` es el oráculo de
//! referencia; `backend_c` emite C99 del universo Exact. Este módulo define
//! la representación, la valida (unicidad SSA) y produce el listado legible.

pub mod json;
pub mod backend_c;
pub mod interp;
pub mod kernel;
pub mod lower;
pub mod link;
pub mod mem;
pub mod opt;

use std::collections::BTreeMap;

pub use kernel::{DVal, RMode, RtErr};
pub use lower::lower_module;

/// Temporal SSA (índice de registro de la función).
pub type Tmp = u32;
pub type BlockId = u32;

/// Especie de valor de un temporal (para el backend C y las aserciones).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Escalar decimal exacto (`scales[t]` da su escala).
    Dec,
    /// Entero de bucle/dimensión (`i`, cotas, rows/cols).
    Int,
    /// Booleano de comparación.
    Bool,
    /// Matriz densa de decimales (`scales[t]` = escala del ELEMENTO).
    Mat,
    /// `Result` escalar producido por `checked` (`aba_res` en C).
    Res,
    /// Escalar IEEE-754 doble (universo Approx, M4).
    F64,
    /// Escalar IEEE-754 simple.
    F32,
    /// Matriz densa de dobles (`aba_fmat` en C).
    MatF64,
    /// Cadena de frontera (M12, O-5): `const char *` en C.
    Str,
    /// M50: UN byte exacto de la frontera (`unsigned char` en C).
    Char,
    /// M43: intervalo de primera clase (`scales[t]` = escala común de los
    /// extremos; `aba_iv` en C).
    Iv,
}

/// M43: operación binaria de intervalos (hacia afuera).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum IvOp {
    Add,
    Sub,
    Mul,
}

/// Instrucción SSA. Los operandos son siempre temporales.
#[derive(Clone, Debug)]
pub enum Ins {
    Const { dst: Tmp, m: i128, s: u8 },
    IntConst { dst: Tmp, v: i64 },
    /// M12 (O-5): literal de cadena — `const char *` al valor escapeado.
    StrLit { dst: Tmp, text: String },
    /// M50: literal de carácter `#c` — UN byte exacto de la frontera.
    CharLit { dst: Tmp, byte: u8 },
    /// M50: `largo(s)` — los bytes de la cadena (espejo de strlen; sin NUL
    /// el espejo es EXACTO).
    Largo { dst: Tmp, src: Tmp },
    /// M50: `byte(s, i)` — el byte i-ésimo (base 1, como las matrices;
    /// fuera de rango → E0403).
    ByteAt { dst: Tmp, src: Tmp, idx: Tmp },
    /// M50: `char(n)` — del código 0..255 al byte (fuera de rango → E0903).
    CharOf { dst: Tmp, src: Tmp },
    /// M50: `codigo(c)` — del byte a su código 0..255.
    Codigo { dst: Tmp, src: Tmp },
    BoolConst { dst: Tmp, v: bool },
    /// M43: construcción `lo..hi` alineada a la escala `s`.
    IvNew { dst: Tmp, lo: Tmp, hi: Tmp, s: u8 },
    /// M43: suma/resta/producto de intervalos (hacia afuera).
    IvBin { dst: Tmp, op: IvOp, lhs: Tmp, rhs: Tmp },
    IvNeg { dst: Tmp, src: Tmp },
    /// `r1'div(r2, F)` — cociente hacia afuera a escala explícita `f`.
    IvDiv { dst: Tmp, lhs: Tmp, rhs: Tmp, f: u8 },
    /// Proyección `'lo` / `'hi` → decimal a la escala del intervalo.
    IvProj { dst: Tmp, src: Tmp, hi_bound: bool },
    /// `'width` = hi − lo (exacto).
    IvWidth { dst: Tmp, src: Tmp },
    /// Membresía/contención `x in r` / `r1 in r2` → Boolean.
    IvIn { dst: Tmp, lhs: Tmp, rhs: Tmp },
    Add { dst: Tmp, lhs: Tmp, rhs: Tmp },
    Sub { dst: Tmp, lhs: Tmp, rhs: Tmp },
    /// Escalar × escalar o matriz × matriz (matmul verificado en compila).
    Mul { dst: Tmp, lhs: Tmp, rhs: Tmp },
    /// Hadamard elementwise (matrices de iguales dims).
    Hadamard { dst: Tmp, lhs: Tmp, rhs: Tmp },
    Neg { dst: Tmp, src: Tmp },
    Pow { dst: Tmp, base: Tmp, exp: u32 },
    /// `x'div(y, F, modo)` — un solo redondeo a escala `f`.
    DivMode { dst: Tmp, lhs: Tmp, rhs: Tmp, f: u8, mode: RMode },
    /// `x'mod(m)` — módulo Ada exacto (M13, RFC-0002 §3.9): signo del
    /// divisor, |r| < |m|; escala resultado = máx de las escalas. Puede
    /// abortar (E0601 si m = 0) — NUNCA en la lista blanca del DCE.
    Mod { dst: Tmp, lhs: Tmp, rhs: Tmp },
    /// `x'round(F, modo)`.
    RoundMode { dst: Tmp, src: Tmp, f: u8, mode: RMode },
    /// M17: raíz EXACTA correctamente redondeada `x'sqrt(F, modo)`.
    SqrtMode { dst: Tmp, src: Tmp, f: u8, mode: RMode },
    /// M19: raíz N-ésima EXACTA (`'nroot(n, F, modo)`) — grado `n` ∈
    /// [2,255] (el presupuesto acota nF ≤ 76 < 255), elemento a elemento
    /// en matrices (espejo de SqrtMode). El umbral 2N ≥ rⁿ+(r+1)ⁿ NO
    /// tiene empates por paridad (consecutivos → suma impar, 2N par).
    NrootMode { dst: Tmp, src: Tmp, n: u8, f: u8, mode: RMode },
    /// M17: Dec escala-0 → Int (coordenada de índice demostrada).
    ToInt { dst: Tmp, src: Tmp },
    /// Ensanchamiento EXACTO de escala (padding de ceros) al asignar a una
    /// variable con escala declarada mayor (RFC-0002 §3.7, widening).
    Widen { dst: Tmp, src: Tmp, to: u8 },
    /// Literal flotante (universo Approx) — bits IEEE del f64, ancho 32|64.
    FLit { dst: Tmp, bits: u64, width: u8 },
    /// `approx(e)`: Exact → Approx (total, redondeo al más cercano).
    ToF { dst: Tmp, src: Tmp, width: u8 },
    /// `exact_checked<P, F>(e)`: Approx → Exact como `Result` (E0702 si no).
    ToExact { dst: Tmp, src: Tmp, p: u8, f: u8 },
    /// `assume(cond);` — assert en runtime (perfil dev, RFC-0002 §4.4).
    Assert { cond: Tmp },
    /// M44: `print(e1, e2, …);` — salida de texto. Efecto puro de I/O:
    /// sin dst (no alimenta cálculos), conservada SIEMPRE (fuera de la
    /// lista blanca del DCE), y el render del intérprete y del C emitido
    /// son ESPEJO del valor exacto.
    Print { args: Vec<Tmp> },
    /// M48: `texto(e1, e2, …)` — composición de texto EXACTA que produce
    /// una cadena de frontera (Kind::Str): el render de cada argumento es
    /// el MISMO de Print (espejo intérprete/C byte a byte).
    Texto { dst: Tmp, args: Vec<Tmp> },
    /// División flotante (solo universo Approx; en Exact está prohibida, R3).
    FDiv { dst: Tmp, lhs: Tmp, rhs: Tmp },
    Abs { dst: Tmp, src: Tmp },
    Cmp { dst: Tmp, op: abaco_lang::ast::CmpOp, lhs: Tmp, rhs: Tmp },
    /// `checked(x)` contra el rango del tipo destino `[lo .. hi]` a escala
    /// `s_t`: cabe → `Ok`, no cabe → `Err(E0501)` (RFC-0002 §3.7/§4.4).
    Checked { dst: Tmp, src: Tmp, lo: i128, hi: i128, s_t: u8 },
    /// `saturate(x)`: recorte al rango destino (advertido en manifiesto).
    Saturate { dst: Tmp, src: Tmp, lo: i128, hi: i128, s_t: u8 },
    /// `x?` — propagación: `Err` aborta la función con ese mismo `Err`.
    Propagate { dst: Tmp, src: Tmp },
    MatLit { dst: Tmp, rows: u32, cols: u32, elems: Vec<Tmp> },
    Transpose { dst: Tmp, src: Tmp },
    Sum { dst: Tmp, src: Tmp },
    /// M30 — I/O de datos estructurada: leer un CSV EXACTO de disco
    /// (ruta/dims/digits/scale como payload — constantes de compilación).
    /// El parser del intérprete y del C emitido son espejo (prueba
    /// diferencial); E0802 si el archivo no cuadra.
    LeerCsv { dst: Tmp, path: String, rows: i64, cols: i64, digits: u8, scale: u8 },
    /// `sum_axis(m, eje)` (M14): reducción por eje — eje 0 suma filas →
    /// vector fila 1×C; eje 1 suma columnas → vector columna R×1.
    SumAxis { dst: Tmp, src: Tmp, axis: u8 },
    /// Función matemática del universo Approx (M14): 0=sqrt 1=exp 2=ln
    /// 3=sin 4=cos 5=abs. El checker verifica la unidad del argumento
    /// (sqrt exige exponentes pares; las demás, dimensionless).
    MathFn { dst: Tmp, src: Tmp, which: u8 },
    /// Función matemática de DOS argumentos del universo Approx (M18):
    /// 9=atan2 10=pow 11=hypot. El checker exige argumentos escalares;
    /// atan2/pow dimensionless (las unidades no atraviesan la
    /// transcedental) y hypot con unidades IGUALES (homogéneas).
    MathFn2 { dst: Tmp, a: Tmp, b: Tmp, which: u8 },
    /// `M[i, j] := x` (M15): escritura EN SITIO sobre la matriz `var`
    /// (la variable es la celda, no la versión — P6 extendido). Verifica
    /// límites en runtime (E0403, espejo de Index).
    SetIndex { src: Tmp, row: Tmp, col: Tmp, val: Tmp },
    /// M16: semántica de valor — copia PROFUNDA de matriz Exact. El alias
    /// del registro compartiría el buffer en C (puntero); la escritura a
    /// elemento exige buffer propio.
    CopyMat { dst: Tmp, src: Tmp },
    /// `m[fila, col]` — índices base 1 (Int).
    Index { dst: Tmp, src: Tmp, row: Tmp, col: Tmp },
    /// Valor del genérico de dimensión `name` en esta instanciación.
    DimParam { dst: Tmp, name: String },
    RowsOf { dst: Tmp, src: Tmp },
    ColsOf { dst: Tmp, src: Tmp },
    /// `fuente.valor()` — desempaqueta procedencia.
    FuenteVal { dst: Tmp, src: Tmp },
    /// Llamada a función del módulo (o del mismo módulo, recursiva no en corpus).
    Call { dst: Option<Tmp>, func: String, args: Vec<Tmp>, generics: Vec<i64> },
}

impl Ins {
    pub fn dst(&self) -> Option<Tmp> {
        self.def_dst()
    }

    fn def_dst(&self) -> Option<Tmp> {
        match *self {
            Ins::Const { dst, .. }
            | Ins::IntConst { dst, .. }
            | Ins::BoolConst { dst, .. }
            | Ins::Add { dst, .. }
            | Ins::Sub { dst, .. }
            | Ins::Mul { dst, .. }
            | Ins::Hadamard { dst, .. }
            | Ins::Neg { dst, .. }
            | Ins::Pow { dst, .. }
            | Ins::DivMode { dst, .. }
            | Ins::Mod { dst, .. }
            | Ins::RoundMode { dst, .. }
            | Ins::SqrtMode { dst, .. }
            | Ins::NrootMode { dst, .. }
            | Ins::ToInt { dst, .. }
            | Ins::Widen { dst, .. }
            | Ins::FLit { dst, .. }
            | Ins::ToF { dst, .. }
            | Ins::ToExact { dst, .. }
            | Ins::FDiv { dst, .. }
            | Ins::Abs { dst, .. }
            | Ins::Cmp { dst, .. }
            | Ins::Checked { dst, .. }
            | Ins::Saturate { dst, .. }
            | Ins::Propagate { dst, .. }
            | Ins::MatLit { dst, .. }
            | Ins::Transpose { dst, .. }
            | Ins::Sum { dst, .. }
            | Ins::SumAxis { dst, .. }
            | Ins::MathFn { dst, .. }
            | Ins::MathFn2 { dst, .. }
            | Ins::Index { dst, .. }
            | Ins::DimParam { dst, .. }
            | Ins::RowsOf { dst, .. }
            | Ins::ColsOf { dst, .. }
            | Ins::FuenteVal { dst, .. }
            | Ins::StrLit { dst, .. }
            | Ins::LeerCsv { dst, .. }
            | Ins::IvNew { dst, .. }
            | Ins::IvBin { dst, .. }
            | Ins::IvNeg { dst, .. }
            | Ins::IvDiv { dst, .. }
            | Ins::IvProj { dst, .. }
            | Ins::IvWidth { dst, .. }
            | Ins::IvIn { dst, .. }
            | Ins::CopyMat { dst, .. }
            | Ins::Texto { dst, .. }
            | Ins::CharLit { dst, .. }
            | Ins::Largo { dst, .. }
            | Ins::ByteAt { dst, .. }
            | Ins::CharOf { dst, .. }
            | Ins::Codigo { dst, .. } => Some(dst),
            Ins::Call { dst, .. } => dst,
            Ins::Assert { .. } => None,
            Ins::Print { .. } => None,
            Ins::SetIndex { .. } => None,
        }
    }

    /// Temporales usados.
    pub fn uses(&self) -> Vec<Tmp> {
        use Ins::*;
        match self {
            SetIndex { src, row, col, val } => vec![*src, *row, *col, *val],
            CopyMat { src, .. } => vec![*src],
            Const { .. } | IntConst { .. } | BoolConst { .. } | DimParam { .. } | FLit { .. } | StrLit { .. } | CharLit { .. } | LeerCsv { .. } => vec![],
            Add { lhs, rhs, .. }
            | Sub { lhs, rhs, .. }
            | Mul { lhs, rhs, .. }
            | Hadamard { lhs, rhs, .. }
            | DivMode { lhs, rhs, .. }
            | Mod { lhs, rhs, .. }
            | FDiv { lhs, rhs, .. }
            | Cmp { lhs, rhs, .. } => vec![*lhs, *rhs],
            // M43: intervalos de primera clase
            IvNew { lo, hi, .. } => vec![*lo, *hi],
            IvBin { lhs, rhs, .. } | IvDiv { lhs, rhs, .. } | IvIn { lhs, rhs, .. } => vec![*lhs, *rhs],
            IvNeg { src, .. } | IvProj { src, .. } | IvWidth { src, .. } => vec![*src],
            // M50: el texto exacto se mide — largo/codigo leen UN lado,
            // byte lee cadena + índice.
            Largo { src, .. } | CharOf { src, .. } | Codigo { src, .. } => vec![*src],
            ByteAt { src, idx, .. } => vec![*src, *idx],
            Print { args } => args.clone(),
            Texto { args, .. } => args.clone(),
            Neg { src, .. }
            | Pow { base: src, .. }
            | Widen { src, .. }
            | RoundMode { src, .. }
            | SqrtMode { src, .. }
            | NrootMode { src, .. }
            | ToInt { src, .. }
            | ToF { src, .. }
            | ToExact { src, .. }
            | Assert { cond: src }
            | Abs { src, .. }
            | Checked { src, .. }
            | Saturate { src, .. }
            | Propagate { src, .. }
            | Transpose { src, .. }
            | Sum { src, .. }
            | SumAxis { src, .. }
            | MathFn { src, .. }
            | RowsOf { src, .. }
            | ColsOf { src, .. }
            | FuenteVal { src, .. } => vec![*src],
            MathFn2 { a, b, .. } => vec![*a, *b],
            Index { src, row, col, .. } => vec![*src, *row, *col],
            Call { args, .. } => args.clone(),
            MatLit { elems, .. } => elems.clone(),
        }
    }
}

/// φ de SSA: el valor depende del bloque predecesor.
#[derive(Clone, Debug)]
pub struct Phi {
    pub dst: Tmp,
    /// `(bloque predecesor, temporal)`.
    pub inputs: Vec<(BlockId, Tmp)>,
}

#[derive(Clone, Debug)]
pub enum Term {
    Ret(Option<Tmp>),
    Br { cond: Tmp, t: BlockId, f: BlockId },
    Jmp(BlockId),
}

#[derive(Clone, Debug, Default)]
pub struct Block {
    pub phis: Vec<Phi>,
    pub ins: Vec<Ins>,
    pub term: Option<Term>,
}

/// Forma de un parámetro (para el harness y la tabla de dims).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Scalar,
    Mat,
    /// `Fuente<T>`: escalar en runtime, pero la entrada se envuelve.
    Fuente,
    /// Escalar flotante (universo Approx).
    F64,
    F32,
    /// Matriz flotante (ABI: `const double *` + dims).
    MatF64,
    /// M47: un intervalo Exact — dos fronteras aba_i128 (lo, hi) por valor;
    /// la escala viaja en runtime (el typedef aba_iv ya la porta).
    Iv,
    /// M49: una cadena de frontera — `const char *` en el ABI; el contenido
    /// es RUNTIME EXACTO (entra verificado, sale verificado; sin operaciones
    /// de contenido: solo passthrough y composición con `texto`).
    Str,
    /// M50: UN byte exacto de la frontera — `unsigned char` en el ABI
    /// (0..255, indivisible; `codigo`/`char` son el puente explícito).
    Char,
}

/// Forma del retorno.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RetKind {
    ScalarDec,
    ScalarBool,
    Mat,
    ResScalar,
    /// M16: `Result<Matrix<…>>` — el ABI C retorna `aba_res` (ok/err) y
    /// entrega la matriz por `out` (canal Err real cruzando la frontera).
    ResMat,
    ScalarF64,
    ScalarF32,
    /// Cadena de frontera (M12, O-5): `const char *` en el ABI.
    ScalarStr,
    /// M50: UN byte exacto de la frontera — `unsigned char` en el ABI.
    ScalarChar,
    /// M43: intervalo de primera clase — el ABI C retorna `aba_iv`.
    ScalarIv,
}

/// De dónde sale el valor de un genérico de dimensión en la entrada:
/// el dato real de un argumento matricial (`one check at the border`).
#[derive(Clone, Debug)]
pub struct DimSource {
    pub name: String,
    pub param: u32,
    pub side: Side,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Rows,
    Cols,
}

#[derive(Clone, Debug)]
pub struct IrFn {
    pub name: String,
    pub export: bool,
    /// Tipos kind/escala por temporal (params primero, luego cada dst en orden).
    pub kinds: Vec<Kind>,
    pub scales: Vec<u8>,
    pub params: Vec<(String, Shape)>,
    pub ret: RetKind,
    pub ret_scale: u8,
    pub blocks: Vec<Block>,
    pub dim_sources: Vec<DimSource>,
    /// Nombres de los genéricos de dimensión, en orden declarado (para los
    /// genéricos explícitos de las llamadas).
    pub generic_names: Vec<String>,
    /// Dims declaradas del retorno matricial (para dimensionar buffers en C).
    pub ret_rows: Option<abaco_domain::dims::DimExpr>,
    pub ret_cols: Option<abaco_domain::dims::DimExpr>,
    /// Dims simbólicas de cada temporal matriz (presupuesto de memoria, ABI).
    pub mat_dims: BTreeMap<Tmp, (abaco_domain::dims::DimExpr, abaco_domain::dims::DimExpr)>,
    /// Cotas declaradas de los genéricos (`N : Dim in 1..1024`) — guardas de
    /// frontera y presupuesto de memoria.
    pub generic_bounds: Vec<(String, Option<(i64, i64)>)>,
    pub ntmps: u32,
}

#[derive(Clone, Debug)]
pub struct IrModule {
    pub module: String,
    pub consts: Vec<(String, DVal)>,
    pub fns: Vec<IrFn>,
}

impl IrModule {
    pub fn find(&self, name: &str) -> Option<&IrFn> {
        self.fns.iter().find(|f| f.name == name)
    }
}

impl IrFn {
    pub fn kind_of(&self, t: Tmp) -> Kind {
        self.kinds[t as usize]
    }
    pub fn scale_of(&self, t: Tmp) -> u8 {
        self.scales[t as usize]
    }
    pub fn param_index(&self, name: &str) -> Option<u32> {
        self.params.iter().position(|(n, _)| n == name).map(|i| i as u32)
    }
}

/// Valida el módulo IR: unicidad SSA de definiciones, terminadores presentes,
/// usos definidos antes (orden lineal de bloques — suficiente para las
/// formas que produce `lower`: entrada → cabeceras → cuerpos → salidas).
pub fn validate(m: &IrModule) -> Result<(), String> {
    for f in &m.fns {
        // Paso 1: recorre en orden, registra defs y valida usos lineales.
        // Los φ se registran pero sus usos se validan en el paso 2 (las
        // aristas traseras del bucle definen después en orden lineal).
        let mut defined: Vec<bool> = vec![false; f.ntmps as usize];
        let mut all_defined: Vec<bool> = vec![false; f.ntmps as usize];
        for t in 0..f.params.len() as u32 {
            defined[t as usize] = true;
            all_defined[t as usize] = true;
        }
        for (bi, b) in f.blocks.iter().enumerate() {
            let bi = bi as u32;
            for phi in &b.phis {
                if defined[phi.dst as usize] {
                    return Err(format!("{}: v{} definido más de una vez (φ)", f.name, phi.dst));
                }
                defined[phi.dst as usize] = true;
                all_defined[phi.dst as usize] = true;
            }
            for ins in &b.ins {
                for u in ins.uses() {
                    if !defined[u as usize] {
                        return Err(format!("{}: v{} usado antes de definirse en bb{}", f.name, u, bi));
                    }
                }
                if let Some(d) = ins.def_dst() {
                    if defined[d as usize] {
                        return Err(format!("{}: v{} definido más de una vez", f.name, d));
                    }
                    defined[d as usize] = true;
                    all_defined[d as usize] = true;
                }
            }
            if b.term.is_none() {
                return Err(format!("{}: bb{} sin terminador", f.name, bi));
            }
        }
        // Paso 2: usos de φ contra el conjunto global (existencia).
        for b in &f.blocks {
            for phi in &b.phis {
                for u in phi.inputs.iter().map(|(_, t)| *t) {
                    if !all_defined[u as usize] {
                        return Err(format!("{}: φ v{} usa v{} indefinido", f.name, phi.dst, u));
                    }
                }
            }
        }
        if f.blocks.is_empty() {
            return Err(format!("{}: sin bloques", f.name));
        }
    }
    Ok(())
}

/// Listado SSA legible (`--emit-ir`).
pub fn listing(m: &IrModule) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    for f in &m.fns {
        let params = f
            .params
            .iter()
            .map(|(n, s)| match s {
                Shape::Scalar => format!("{}: esc", n),
                Shape::Mat => format!("{}: mat", n),
                Shape::Fuente => format!("{}: fuente", n),
                Shape::F64 => format!("{}: f64", n),
                Shape::F32 => format!("{}: f32", n),
                Shape::MatF64 => format!("{}: fmat", n),
                Shape::Iv => format!("{}: iv", n),
                Shape::Str => format!("{}: str", n),
                Shape::Char => format!("{}: char", n),
            })
            .collect::<Vec<_>>()
            .join(", ");
        let ret = match f.ret {
            RetKind::ScalarDec => format!("esc(s={})", f.ret_scale),
            RetKind::ScalarBool => "bool".to_string(),
            RetKind::Mat => format!("mat(s={})", f.ret_scale),
            RetKind::ResScalar => format!("res(s={})", f.ret_scale),
            RetKind::ResMat => format!("resmat(s={})", f.ret_scale),
            RetKind::ScalarF64 => "f64".to_string(),
            RetKind::ScalarF32 => "f32".to_string(),
            RetKind::ScalarStr => "cstr".to_string(),
            RetKind::ScalarChar => "char".to_string(),
            RetKind::ScalarIv => format!("iv(s={})", f.ret_scale),
        };
        let _ = writeln!(out, "fn {}({}) -> {} [{}]", f.name, params, ret, if f.export { "export" } else { "privada" });
        if !f.dim_sources.is_empty() {
            let ds = f
                .dim_sources
                .iter()
                .map(|d| format!("{} ← {}({})", d.name, f.params[d.param as usize].0, if d.side == Side::Rows { "filas" } else { "cols" }))
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(out, "  dims: {}", ds);
        }
        for (bi, b) in f.blocks.iter().enumerate() {
            for phi in &b.phis {
                let ins = phi
                    .inputs
                    .iter()
                    .map(|(p, t)| format!("bb{}: v{}", p, t))
                    .collect::<Vec<_>>()
                    .join(", ");
                let _ = writeln!(out, "bb{}: v{} = φ [{}]", bi, phi.dst, ins);
            }
            for i in &b.ins {
                let _ = writeln!(out, "bb{}:   {}", bi, fmt_ins(f, i));
            }
            let term = match &b.term {
                Some(Term::Ret(None)) => "ret vacío".to_string(),
                Some(Term::Ret(Some(t))) => format!("ret v{}", t),
                Some(Term::Br { cond, t, f }) => format!("br v{} → bb{}, bb{}", cond, t, f),
                Some(Term::Jmp(b)) => format!("jump bb{}", b),
                None => "??".to_string(),
            };
            let _ = writeln!(out, "bb{}:   {}", bi, term);
        }
        writeln!(out).unwrap();
    }
    out
}

fn v(f: &IrFn, t: Tmp) -> String {
    let k = f.kind_of(t);
    if k == Kind::Dec && f.scale_of(t) != 0 {
        format!("v{}.{}", t, f.scale_of(t))
    } else {
        format!("v{}", t)
    }
}

pub(crate) fn fmt_ins(f: &IrFn, i: &Ins) -> String {
    use Ins::*;
    match i {
        Const { dst, m, s } => format!("v{} = const {} (s={})", dst, kernel::fmt_dec(*m, *s), s),
        IntConst { dst, v } => format!("v{} = int {}", dst, v),
        BoolConst { dst, v } => format!("v{} = {}", dst, v),
        CharLit { dst, byte } => format!("v{} = #{}", dst, kernel::fmt_dec(*byte as i128, 0)),
        Largo { dst, src } => format!("v{} = largo({})", dst, v(f, *src)),
        ByteAt { dst, src, idx } => format!("v{} = byte({}, {})", dst, v(f, *src), v(f, *idx)),
        CharOf { dst, src } => format!("v{} = char({})", dst, v(f, *src)),
        Codigo { dst, src } => format!("v{} = codigo({})", dst, v(f, *src)),
        Add { dst, lhs, rhs } => format!("v{} = {} + {}", dst, v(f, *lhs), v(f, *rhs)),
        Sub { dst, lhs, rhs } => format!("v{} = {} − {}", dst, v(f, *lhs), v(f, *rhs)),
        Mul { dst, lhs, rhs } => format!("v{} = {} × {}", dst, v(f, *lhs), v(f, *rhs)),
        Hadamard { dst, lhs, rhs } => format!("v{} = {} .* {}", dst, v(f, *lhs), v(f, *rhs)),
        Neg { dst, src } => format!("v{} = −{}", dst, v(f, *src)),
        Pow { dst, base, exp } => format!("v{} = {} ^{}", dst, v(f, *base), exp),
        DivMode { dst, lhs, rhs, f: ff, mode } => {
            format!("v{} = {}'div({}, {}, {})", dst, v(f, *lhs), v(f, *rhs), ff, mode_str(*mode))
        }
        Mod { dst, lhs, rhs } => {
            format!("v{} = {}'mod({})", dst, v(f, *lhs), v(f, *rhs))
        }
        RoundMode { dst, src, f: ff, mode } => {
            format!("v{} = {}'round({}, {})", dst, v(f, *src), ff, mode_str(*mode))
        }
        SqrtMode { dst, src, f: ff, mode } => {
            format!("v{} = {}'sqrt({}, {})", dst, v(f, *src), ff, mode_str(*mode))
        }
        NrootMode { dst, src, n, f: ff, mode } => {
            format!("v{} = {}'nroot({}, {}, {})", dst, v(f, *src), n, ff, mode_str(*mode))
        }
        ToInt { dst, src } => format!("v{} = int {}", dst, v(f, *src)),
        Widen { dst, src, to } => format!("v{} = widen {} → s={}", dst, v(f, *src), to),
        FLit { dst, bits, width } => format!(
            "v{} = flit {} (f{})",
            dst,
            format!(
                "{}",
                if *width == 32 {
                    f32::from_bits(*bits as u32) as f64
                } else {
                    f64::from_bits(*bits)
                }
            ),
            width
        ),
        ToF { dst, src, width } => format!("v{} = approx {} (f{})", dst, v(f, *src), width),
        ToExact { dst, src, p, f: ff } => format!("v{} = exact_checked<{}, {}>({})", dst, p, ff, v(f, *src)),
        Assert { cond } => format!("assert v{}", cond),
        Print { args } => format!(
            "print {}",
            args.iter().map(|a| format!("v{}", a)).collect::<Vec<_>>().join(", ")
        ),
        Texto { dst, args } => format!(
            "v{} = texto {}",
            dst,
            args.iter().map(|a| format!("v{}", a)).collect::<Vec<_>>().join(", ")
        ),
        FDiv { dst, lhs, rhs } => format!("v{} = {} / {}", dst, v(f, *lhs), v(f, *rhs)),
        Abs { dst, src } => format!("v{} = {}'abs", dst, v(f, *src)),
        Cmp { dst, op, lhs, rhs } => format!("v{} = {} {} {}", dst, v(f, *lhs), op_str(*op), v(f, *rhs)),
        Checked { dst, src, lo, hi, s_t } => format!(
            "v{} = checked {} ∈ [{}, {}] s={}",
            dst, v(f, *src), kernel::fmt_dec(*lo, *s_t), kernel::fmt_dec(*hi, *s_t), s_t
        ),
        Saturate { dst, src, lo, hi, s_t } => format!(
            "v{} = saturate {} → [{}, {}] s={}",
            dst, v(f, *src), kernel::fmt_dec(*lo, *s_t), kernel::fmt_dec(*hi, *s_t), s_t
        ),
        // M43: intervalos de primera clase
        IvNew { dst, lo, hi, s } => format!("v{} = intervalo v{}..v{} (s={})", dst, lo, hi, s),
        IvBin { dst, op, lhs, rhs } => format!(
            "v{} = {} {} {}",
            dst,
            v(f, *lhs),
            match op {
                IvOp::Add => "+",
                IvOp::Sub => "−",
                IvOp::Mul => "×",
            },
            v(f, *rhs)
        ),
        IvNeg { dst, src } => format!("v{} = −intervalo v{}", dst, v(f, *src)),
        IvDiv { dst, lhs, rhs, f: ff } => format!("v{} = {}'div({}, {})", dst, v(f, *lhs), v(f, *rhs), ff),
        IvProj { dst, src, hi_bound } => format!(
            "v{} = v{}'{}",
            dst,
            v(f, *src),
            if *hi_bound { "hi" } else { "lo" }
        ),
        IvWidth { dst, src } => format!("v{} = v{}'width", dst, v(f, *src)),
        IvIn { dst, lhs, rhs } => format!("v{} = {} in {}", dst, v(f, *lhs), v(f, *rhs)),
        Propagate { dst, src } => format!("v{} = {}?", dst, v(f, *src)),
        MatLit { dst, rows, cols, .. } => format!("v{} = matlit {}×{}", dst, rows, cols),
        Transpose { dst, src } => format!("v{} = {}'transpose", dst, v(f, *src)),
        Sum { dst, src } => format!("v{} = sum({})", dst, v(f, *src)),
        SumAxis { dst, src, axis } => {
            format!("v{} = sum_axis({}, {})", dst, v(f, *src), axis)
        }
        LeerCsv { dst, path, rows, cols, digits, scale } => {
            format!(
                "v{} = leer_csv<{}, {}>(\"{}\", {}, {})",
                dst, digits, scale, path, rows, cols
            )
        }
        MathFn { dst, src, which } => {
            format!("v{} = {}({})", dst, math_name(*which), v(f, *src))
        }
        MathFn2 { dst, a, b, which } => {
            format!("v{} = {}({}, {})", dst, math_name(*which), v(f, *a), v(f, *b))
        }
        CopyMat { dst, src } => format!("v{} := copia v{}", dst, src),
        SetIndex { src, row, col, val } => {
            format!("{}[{}, {}] := {}", v(f, *src), v(f, *row), v(f, *col), v(f, *val))
        }
        Index { dst, src, row, col } => format!("v{} = {}[v{}, v{}]", dst, v(f, *src), row, col),
        DimParam { dst, name } => format!("v{} = dim {}", dst, name),
        RowsOf { dst, src } => format!("v{} = rows({})", dst, v(f, *src)),
        StrLit { dst, text } => format!("v{} = \"{}\"", dst, text),
        ColsOf { dst, src } => format!("v{} = cols({})", dst, v(f, *src)),
        FuenteVal { dst, src } => format!("v{} = {}.valor()", dst, v(f, *src)),
        Call { dst, func, args, generics } => {
            let g = if generics.is_empty() {
                String::new()
            } else {
                format!("<{}>", generics.iter().map(|g| g.to_string()).collect::<Vec<_>>().join(", "))
            };
            let a = args.iter().map(|t| v(f, *t)).collect::<Vec<_>>().join(", ");
            match dst {
                Some(d) => format!("v{} = {}{}({})", d, func, g, a),
                None => format!("{}{}({})", func, g, a),
            }
        }
    }
}

/// Nombre de la función matemática Approx para el listing (M14).
fn math_name(which: u8) -> &'static str {
    match which {
        0 => "sqrt",
        1 => "exp",
        2 => "ln",
        3 => "sin",
        4 => "cos",
        5 => "abs",
        6 => "tan",
        7 => "asin",
        8 => "acos",
        9 => "atan2",
        10 => "pow",
        _ => "hypot",
    }
}

fn mode_str(m: RMode) -> &'static str {

    match m {
        RMode::HalfEven => "half_even",
        RMode::HalfAway => "half_away",
        RMode::Floor => "floor",
        RMode::Ceiling => "ceiling",
        RMode::Truncate => "truncate",
    }
}

fn op_str(op: abaco_lang::ast::CmpOp) -> &'static str {
    use abaco_lang::ast::CmpOp::*;
    match op {
        Eq => "=",
        Ne => "≠",
        Lt => "<",
        Le => "≤",
        Gt => ">",
        Ge => "≥",
        In => "in",
    }
}
