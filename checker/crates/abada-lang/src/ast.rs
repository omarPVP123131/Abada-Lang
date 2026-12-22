//! AST de Ábada v0.3 (RFC-0003): `Decimal`, `var`, atributos Ada, `export`,
//! sufijo de unidad en literales, indexación base 1.
//!
//! M1: `Expr` y `Stmt` llevan `Span` (línea:columna del primer token). El
//! corpus M0 construye nodos con `Span::synthetic()`; el parser de M1 produce
//! spans reales que los diagnósticos heredan (`with_span_if_none`).

use abada_domain::diag::Span;
use abada_domain::dims::DimExpr;

/// Literal decimal exacto: mantisa + escala (`0.16` → m=16, s=2).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct LitNum {
    pub m: i128,
    pub s: u8,
}

impl LitNum {
    pub fn new(m: i128, s: u8) -> Self {
        Self { m, s }
    }
}

/// RFC-0006 fase A — un binder de cuantificador: `k in lo..hi`
/// (dominios INCLUSIVOS, la convención del `for` del lenguaje).
#[derive(Clone, Debug)]
pub struct QuantBinder {
    pub name: String,
    pub lo: Bound,
    pub hi: Bound,
}

/// La cota de un dominio de cuantificador: un literal ENTERO (escala 0)
/// o un binder ANTERIOR con desplazamiento (`k`, `p - 1`).
#[derive(Clone, Debug)]
pub enum Bound {
    Lit(i128),
    Var { name: String, off: i128 },
}

/// Términos de una unidad simbólica: `kg·m·s^-2` → `[("kg",1),("m",1),("s",-2)]`.
pub type UnitTerms = Vec<(String, i32)>;

/// Declaración `unit` (base sin definición, derivada con ella).
#[derive(Debug)]
pub struct UnitDecl {
    /// M48: span de la declaración (el keyword `unit`) — trivia del lexer
    /// y símbolos de documento del LSP.
    pub span: Span,
    pub name: String,
    pub def: Option<UnitTerms>,
}

/// Expresión de tipo.
#[derive(Debug)]
pub enum TypeExpr {
    /// `Decimal<D, F>[U] where lo .. hi`
    Decimal { digits: u8, scale: u8, unit: Option<UnitTerms>, range: Option<(LitNum, LitNum)> },
    /// `Matrix<R, C, T>` — cotas lineales en forma canónica.
    Matrix { rows: DimExpr, cols: DimExpr, elem: Box<TypeExpr> },
    /// `Result<T>`
    Result(Box<TypeExpr>),
    /// `Fuente<T>` — procedencia obligatoria de tasas (RFC-0002 §5.2).
    Fuente(Box<TypeExpr>),
    /// `Boolean`
    Boolean,
    /// `Approx64[u]` / `Approx32[u]` — IEEE-754 con unidades (RFC-0002 §2.6).
    Approx { width: u8, unit: Option<UnitTerms> },
    /// M47: el builtin `intervalo` con unidad opcional — `intervalo[u]`
    /// declara la unidad como CONTRATO (los extremos y las operaciones la
    /// respetan); el `intervalo` desnudo es unit-opaco (M43 kind-only).
    Iv { unit: Option<UnitTerms> },
    /// `CStr` — cadena de frontera (M12, O-5): solo literales inmutables;
    /// ABI C `const char *`.
    CStr,
    /// M50: `Char` — UN byte exacto de la frontera (0..255, universo Exact);
    /// ABI C `unsigned char`. No es numérico: `codigo()` es el puente.
    Char,
    /// Referencia a un tipo nombrado.
    Named(String),
}

#[derive(Debug)]
pub struct TypeDecl {
    /// M48: span de la declaración (el keyword `type`).
    pub span: Span,
    pub name: String,
    pub ty: TypeExpr,
}

#[derive(Debug)]
pub struct ConstDecl {
    /// M48: span de la declaración (el keyword `const`).
    pub span: Span,
    pub name: String,
    pub ty: String,
    pub value: LitNum,
}

/// M34 — `property NAME(params) : comparación;` (el destilado de los
/// `theorem` de Lean: el nombre bautiza la propiedad y el SOLVER de
/// intervalos es la táctica que la descarga — sin sesión interactiva).
/// El cuerpo es UNA comparación lineal (E0208 si no): decidible.
#[derive(Debug)]
pub struct PropertyDecl {
    pub span: Span,
    pub name: String,
    pub params: Vec<(String, TypeExpr)>,
    pub body: Expr,
}

/// M34 — cláusula `ensures NAME(args);` en el encabezado de una función:
/// instancia la propiedad con expresiones sobre los parámetros de ESA
/// función; el checker la descarga en la firma (intervalos declarados)
/// y en CADA call site (intervalos reales de los argumentos).
#[derive(Clone, Debug)]
pub struct EnsuresClause {
    pub span: Span,
    pub prop: String,
    pub args: Vec<Expr>,
}

impl EnsuresClause {
    /// M49: ¿la cláusula (o el cuerpo de la propiedad) refiere `resultado`?
    /// El identificador RESERVADO liga al valor de retorno dentro de la
    /// descarga — postcondición del destilado de Lean.
    pub fn usa_resultado(&self, body: &Expr) -> bool {
        let mut v = false;
        busca_resultado(body, &mut v);
        for a in &self.args {
            busca_resultado(a, &mut v);
        }
        v
    }
}

/// Walk: ¿hay algún `Ident("resultado")` en la expresión?
fn busca_resultado(e: &Expr, v: &mut bool) {
    if *v {
        return;
    }
    if let ExprKind::Ident(n) = &e.kind {
        if n == "resultado" {
            *v = true;
            return;
        }
    }
    match &e.kind {
        ExprKind::Literal(_, _)
        | ExprKind::FLit { .. }
        | ExprKind::StrLit(_)
        | ExprKind::CharLit(_)
        | ExprKind::Ident(_)
        | ExprKind::True
        | ExprKind::False => {}
        ExprKind::All { body, .. } | ExprKind::Exists { body, .. } => busca_resultado(body, v),
        ExprKind::Neg(a) | ExprKind::Not(a) | ExprKind::Checked(a) | ExprKind::Saturate(a)
        | ExprKind::Assume(a) | ExprKind::Propagate(a) => busca_resultado(a, v),
        ExprKind::And(a, b) | ExprKind::Or(a, b) => {
            busca_resultado(a, v);
            busca_resultado(b, v);
        }
        ExprKind::Bin { lhs, rhs, .. } | ExprKind::Cmp { lhs, rhs, .. } => {
            busca_resultado(lhs, v);
            busca_resultado(rhs, v);
        }
        ExprKind::Pow { base, .. } => busca_resultado(base, v),
        ExprKind::Call { args, .. } => {
            for a in args {
                busca_resultado(a, v);
            }
        }
        ExprKind::Method { recv, args, .. } => {
            busca_resultado(recv, v);
            for a in args {
                busca_resultado(a, v);
            }
        }
        ExprKind::Index { recv, row, col } => {
            busca_resultado(recv, v);
            busca_resultado(row, v);
            busca_resultado(col, v);
        }
        ExprKind::Attr { recv, args, .. } => {
            busca_resultado(recv, v);
            for a in args {
                busca_resultado(a, v);
            }
        }
        ExprKind::MatrixLit(rows) => {
            for r in rows {
                for a in r {
                    busca_resultado(a, v);
                }
            }
        }
        ExprKind::Iv { lo, hi } => {
            busca_resultado(lo, v);
            busca_resultado(hi, v);
        }
    }
}

#[derive(Clone, Debug)]
pub struct GenericParam {
    pub name: String,
    pub bound: Option<(i64, i64)>,
}

#[derive(Debug)]
pub struct FunctionDecl {
    pub span: Span,
    pub export: bool,
    pub name: String,
    pub generics: Vec<GenericParam>,
    pub params: Vec<(String, TypeExpr)>,
    pub ret: TypeExpr,
    /// M34: cláusulas `ensures P(args);` (contratos del destilado Lean).
    pub ensures: Vec<EnsuresClause>,
    pub body: Vec<Stmt>,
}

#[derive(Debug)]
pub enum ForBound {
    Num(i64),
    Param(String),
}

/// Alternativa de `case … is when Ok(x) => … when Err(e) => … end case`.
#[derive(Debug)]
pub struct CaseAlt {
    pub is_ok: bool,
    pub binding: String,
    pub body: Vec<Stmt>,
}

/// Sentencia con span.
#[derive(Debug)]
pub struct Stmt {
    pub span: Span,
    pub kind: StmtKind,
}

#[derive(Debug)]
pub enum StmtKind {
    /// `let x [= expr]` — inmutable; anotación opcional = aserción verificada (R10).
    Let { name: String, ann: Option<TypeExpr>, init: Expr },
    /// `var x : T = init` — ÚNICA binding mutable; anotación obligatoria.
    Var { name: String, ty: TypeExpr, init: Expr },
    /// `x := expr` — solo sobre `var`.
    Assign { name: String, expr: Expr },
    /// `M[fila, col] := expr;` (M15): escritura EN SITIO a elemento de
    /// matriz `var` (P6 extendido a celdas).
    SetIndex { name: String, row: Expr, col: Expr, expr: Expr },
    /// `for i in a..b loop … end loop` — rango inclusivo, base 1.
    For { var: String, from: i64, to: ForBound, body: Vec<Stmt> },
    /// `while c loop … end loop` — conteo no demostrable: E9990 en M0/M1.
    While { cond: Expr, body: Vec<Stmt> },
    /// `case e is when Ok(x) => … when Err(e) => … end case` — E9990 en M0/M1.
    Case { scrutinee: Expr, alts: Vec<CaseAlt> },
    /// `return expr;`
    Return(Option<Expr>),
    /// `assume(cond);` — obligación de prueba como sentencia (SPARK-style,
    /// RFC-0002 §4.4): assert en runtime (perfil dev), manifiesto siempre.
    Assume { cond: Expr },
    /// `if c then … else … end if` (elsif se anida en el parser).
    If { cond: Expr, then_body: Vec<Stmt>, else_body: Vec<Stmt> },
    /// M44: `print(e1, e2, …);` — salida de texto: CONCATENA los renders
    /// canónicos de los argumentos (Str crudo, Dec a su escala exacta,
    /// Bool, Int, Iv lo..hi, Mat [a, b; c, d], Result Ok/Err) y cierra con
    /// `\n`. Es una SENTENCIA de efecto (sin dst): nunca alimenta un
    /// cálculo; el texto no puede mentir porque todo render es EXACTO.
    Print { args: Vec<Expr> },
}

/// Expresión con span.
#[derive(Clone, Debug)]
pub struct Expr {
    pub span: Span,
    pub kind: ExprKind,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BinOp {
    Add,
    Sub,
    Mul,
    /// `/` entre valores — parseado solo para poder rechazarlo con R3
    /// ("la división siempre va por x'div(...)"): el checker emite E9990.
    Div,
    Hadamard,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// M43: membresía/contención — `x in r` (punto) o `r1 in r2` (subconjunto).
    In,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AttrName {
    Round,
    Div,
    Abs,
    Transpose,
    Mod,
    /// M17: raíz EXACTA correctamente redondeada `x'sqrt(F, modo)`.
    Sqrt,
    /// M19: raíz N-ésima exacta — x'nroot(n, F, modo).
    Nroot,
    /// M43: extremo izquierdo del intervalo `r'lo`.
    Lo,
    /// M43: extremo derecho del intervalo `r'hi`.
    Hi,
    /// M43: ancho exacto del intervalo `r'width` = hi − lo.
    Width,
    /// M45: derivada simbólica del modelo `f'deriv(p, v1, …, vn)` — el
    /// nombre de una función local es un VALOR y su derivada se CONSTRUYE
    /// por reglas algebraicas exactas (abada-lang::deriv).
    Deriv,
}

#[derive(Clone, Debug)]
pub enum ExprKind {
    /// Literal con sufijo de unidad opcional (`100000.00[USD]`).
    Literal(LitNum, Option<UnitTerms>),
    /// RFC-0006 fase A — el cuantificador universal ACOTADO:
    /// `all k in 4..10000, j in 2..k : cuerpo` — dominios finitos
    /// (literales enteros o binders anteriores), descarga por
    /// enumeración EXACTA con presupuesto y poda por dominio.
    All { binders: Vec<QuantBinder>, body: Box<Expr> },
    /// RFC-0006 fase A — el cuantificador existencial ACOTADO: el
    /// testigo exacto ES la prueba (y su ausencia, la refutación).
    Exists { binders: Vec<QuantBinder>, body: Box<Expr> },
    /// Literal flotante con sufijo (`1.0725f64[s]`) — universo Approx.
    FLit { v: f64, width: u8, suffix: Option<UnitTerms> },
    /// Literal de cadena `"…"` (M12, O-5): valor de frontera `CStr`.
    StrLit(String),
    /// M50: literal de carácter `#c` — UN byte exacto de la frontera.
    CharLit(u8),
    Ident(String),
    Neg(Box<Expr>),
    /// `and` — parseado; verificación E9990 en M0/M1.
    And(Box<Expr>, Box<Expr>),
    /// `or` — parseado; verificación E9990 en M0/M1.
    Or(Box<Expr>, Box<Expr>),
    /// `not e` — parseado; verificación E9990 en M0/M1.
    Not(Box<Expr>),
    Bin { op: BinOp, lhs: Box<Expr>, rhs: Box<Expr> },
    /// `base^n` — potencia entera.
    Pow { base: Box<Expr>, exp: u32 },
    /// Llamada a función (`sum`, funciones del usuario); genéricos explícitos si aplica.
    Call { func: String, generics: Vec<i64>, args: Vec<Expr> },
    /// `recv.name(args…)` — `Fuente.valor()` en M0/M1.
    Method { recv: Box<Expr>, name: String, args: Vec<Expr> },
    /// `recv[fila, col]` — indexación base 1.
    Index { recv: Box<Expr>, row: Box<Expr>, col: Box<Expr> },
    /// `recv'attr(args…)` — atributos Ada: `'round`, `'div`, `'abs`, `'transpose`.
    Attr { recv: Box<Expr>, name: AttrName, args: Vec<Expr> },
    /// `checked(expr)` — convierte el estrechamiento en `Result`.
    Checked(Box<Expr>),
    /// `saturate(expr)` — registrado en manifiesto (no usar en dinero).
    Saturate(Box<Expr>),
    /// `assume(expr)` — obligación de prueba en el manifiesto.
    Assume(Box<Expr>),
    /// `expr?` — propagación de `Result`.
    Propagate(Box<Expr>),
    /// Comparación (produce `Boolean`; sin coerción — R5).
    Cmp { op: CmpOp, lhs: Box<Expr>, rhs: Box<Expr> },
    /// Literal de matriz: filas con `;`, columnas con `,`.
    MatrixLit(Vec<Vec<Expr>>),
    /// M43: intervalo de primera clase `a..b` (universo Exact, adimensional).
    Iv { lo: Box<Expr>, hi: Box<Expr> },
    True,
    False,
}

/// Módulo `.aba` completo.
#[derive(Debug)]
pub struct Module {
    /// M48: span del keyword `module` (las notas anteriores al módulo —
    /// la cabecera de banner — se emiten ANTES de la línea del módulo).
    pub span: Span,
    pub name: String,
    /// Módulos importados, camino punteado (`import std.money;` →
    /// "std.money"; `import statslib.*;` → "statslib"). Solo `std.*` es
    /// declarativo (stdlib futura); un import real con archivo hermano
    /// ausente es E0100 (M6).
    pub imports: Vec<String>,
    pub units: Vec<UnitDecl>,
    pub types: Vec<TypeDecl>,
    pub consts: Vec<ConstDecl>,
    /// M34: propiedades nombradas del módulo (`property … : comparación;`).
    pub properties: Vec<PropertyDecl>,
    pub functions: Vec<FunctionDecl>,
}

/// RFC-0006 fase A — el render de los binders para `Expr::show`.
pub(crate) fn show_binders(binders: &[QuantBinder]) -> String {
    binders
        .iter()
        .map(|b| {
            let f = |x: &Bound| match x {
                Bound::Lit(m) => m.to_string(),
                Bound::Var { name, off } => {
                    if *off == 0 {
                        name.clone()
                    } else {
                        format!("{} - {}", name, -off)
                    }
                }
            };
            format!("{} in {}..{}", b.name, f(&b.lo), f(&b.hi))
        })
        .collect::<Vec<_>>()
        .join(", ")
}

impl Expr {
    /// Representación legible para el manifiesto de compilación (obligaciones
    /// `assume`, sugerencias). Cubre el subconjunto del corpus v0.3.
    pub fn show(&self) -> String {
        match &self.kind {
            ExprKind::StrLit(s) => format!("\"{}\"", s),
            ExprKind::CharLit(b) => format!("#{}", match *b {
                b'"' => "\\\"".to_string(),
                b'\\' => "\\\\".to_string(),
                10 => "\\n".to_string(),
                9 => "\\t".to_string(),
                c => (c as char).to_string(),
            }),
            ExprKind::Literal(l, unit) => {
                let n = abada_domain::interval::fmt_val_lit(l.m, l.s);
                match unit {
                    None => n,
                    Some(_) => format!("{}[u]", n),
                }
            }
            ExprKind::FLit { v, width, suffix } => {
                let n = format!("{}f{}", v, width);
                match suffix {
                    None => n,
                    Some(_) => format!("{}[u]", n),
                }
            }
            ExprKind::Ident(n) => n.clone(),
            ExprKind::Iv { lo, hi } => format!("{}..{}", lo.show(), hi.show()),
            ExprKind::Neg(x) => format!("-{}", x.show()),
            ExprKind::Bin { op, lhs, rhs } => {
                let o = match op {
                    BinOp::Add => "+",
                    BinOp::Sub => "-",
                    BinOp::Mul => "*",
                    BinOp::Hadamard => ".*",
                    BinOp::Div => "/",
                };
                format!("{} {} {}", lhs.show(), o, rhs.show())
            }
            ExprKind::Pow { base, exp } => format!("{}^{}", base.show(), exp),
            ExprKind::Cmp { op, lhs, rhs } => {
                let o = match op {
                    CmpOp::Eq => "=",
                    CmpOp::Ne => "≠",
                    CmpOp::Lt => "<",
                    CmpOp::Le => "≤",
                    CmpOp::Gt => ">",
                    CmpOp::Ge => "≥",
                    CmpOp::In => "in",
                };
                format!("{} {} {}", lhs.show(), o, rhs.show())
            }
            ExprKind::Call { func, generics, args } => {
                let g = if generics.is_empty() {
                    String::new()
                } else {
                    format!("<{}>", generics.iter().map(|x| x.to_string()).collect::<Vec<_>>().join(", "))
                };
                format!("{}{}({})", func, g, args.iter().map(|a| a.show()).collect::<Vec<_>>().join(", "))
            }
            ExprKind::Method { recv, name, args } => format!(
                "{}.{}({})",
                recv.show(),
                name,
                args.iter().map(|a| a.show()).collect::<Vec<_>>().join(", ")
            ),
            ExprKind::Index { recv, row, col } => format!("{}[{}, {}]", recv.show(), row.show(), col.show()),
            ExprKind::Attr { recv, name, args } => {
                let n = match name {
                    AttrName::Round => "round",
                    AttrName::Div => "div",
                    AttrName::Abs => "abs",
                    AttrName::Transpose => "transpose",
                    AttrName::Mod => "mod",
                    AttrName::Sqrt => "sqrt",
                    AttrName::Nroot => "nroot",
                    AttrName::Lo => "lo",
                    AttrName::Hi => "hi",
                    AttrName::Width => "width",
                    AttrName::Deriv => "deriv",
                };
                format!("{}'{}({})", recv.show(), n, args.iter().map(|a| a.show()).collect::<Vec<_>>().join(", "))
            }
            ExprKind::Checked(x) => format!("checked({})", x.show()),
            ExprKind::Saturate(x) => format!("saturate({})", x.show()),
            ExprKind::Assume(x) => format!("assume({})", x.show()),
            ExprKind::Propagate(x) => format!("{}?", x.show()),
            ExprKind::MatrixLit(rows) => format!(
                "[{}]",
                rows.iter()
                    .map(|r| r.iter().map(|e| e.show()).collect::<Vec<_>>().join(", "))
                    .collect::<Vec<_>>()
                    .join("; ")
            ),
            ExprKind::And(a, b) => format!("{} and {}", a.show(), b.show()),
            ExprKind::Or(a, b) => format!("{} or {}", a.show(), b.show()),
            ExprKind::Not(a) => format!("not {}", a.show()),
            ExprKind::All { binders, body } => {
                format!("all {} : {}", show_binders(binders), body.show())
            }
            ExprKind::Exists { binders, body } => {
                format!("exists {} : {}", show_binders(binders), body.show())
            }
            ExprKind::True => "true".into(),
            ExprKind::False => "false".into(),
        }
    }
}
