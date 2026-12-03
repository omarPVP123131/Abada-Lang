//! Intérprete de referencia del IR SSA (M2, RFC-0002 §12): el oráculo con
//! el que se contrasta por testing diferencial el C99 emitido.
//!
//! Ejecución por bloques: entra a un bloque, resuelve sus φ con el valor del
//! predecesor, evalúa instrucciones, salta por el terminador. Presupuesto de
//! pasos y de profundidad para garantizar terminación del oráculo.

use std::collections::BTreeMap;
use crate::IvOp;
use std::rc::Rc;

use super::kernel::{self, DVal, RtErr};
use super::{Ins, IrModule, Side, Term};

/// Valor de runtime (unidades borradas: las demostró el checker).
#[derive(Clone, Debug)]
pub enum Val {
    Dec(DVal),
    Int(i64),
    Bool(bool),
    /// IEEE-754 doble (universo Approx).
    Real64(f64),
    /// IEEE-754 simple.
    Real32(f32),
    Mat { rows: i64, cols: i64, data: Rc<Vec<Val>> },
    ResOk(Rc<Val>),
    ResErr(String),
    Fuente(Rc<Val>),
    /// Cadena de frontera (M12, O-5).
    Str(Rc<str>),
    /// M50: UN byte exacto de la frontera (0..255).
    Char(u8),
    /// M43: intervalo de primera clase — extremos a la escala común `s`.
    Iv { lo: i128, hi: i128, s: u8 },
}

impl Val {
    pub fn dec(m: i128, s: u8) -> Self {
        Self::Dec(DVal { m, s })
    }

    pub fn mat(rows: i64, cols: i64, data: Vec<Val>) -> Self {
        Self::Mat { rows, cols, data: Rc::new(data) }
    }

    pub fn from_dec(d: DVal) -> Self {
        Self::Dec(d)
    }

    pub fn from_bits(bits: u64, width: u8) -> Self {
        if width == 32 {
            Self::Real32(f32::from_bits(bits as u32))
        } else {
            Self::Real64(f64::from_bits(bits))
        }
    }

    /// Formato canónico compartido con el C emitido (escalares y Result;
    /// para matrices usa `show_mat`).
    pub fn show(&self) -> String {
        match self {
            Self::Dec(d) => kernel::fmt_dec(d.m, d.s),
            Self::Real64(v) => format!("{}", v),
            Self::Real32(v) => format!("{}", v),
            Self::Int(v) => v.to_string(),
            Self::Bool(b) => if *b { "true".into() } else { "false".into() },
            Self::Mat { .. } => self.show_mat(),
            Self::ResOk(v) => format!("Ok({})", v.show()),
            Self::ResErr(c) => format!("Err({})", c),
            Self::Fuente(v) => format!("Fuente({})", v.show()),
            Self::Str(s) => s.to_string(),
            Self::Char(b) => char::from(*b).to_string(),
            Self::Iv { lo, hi, s } => {
                format!("{}..{}", kernel::fmt_dec(*lo, *s), kernel::fmt_dec(*hi, *s))
            }
        }
    }

    /// Matriz como `[a, b; c, d]` (filas con `; `, columnas con `, `).
    pub fn show_mat(&self) -> String {
        match self {
            Self::Mat { rows, cols, data } => {
                let mut rows_s: Vec<String> = Vec::new();
                for r in 0..*rows {
                    let cols_s: Vec<String> =
                        (0..*cols).map(|c| data[(r * cols + c) as usize].show()).collect();
                    rows_s.push(cols_s.join(", "));
                }
                format!("[{}]", rows_s.join("; "))
            }
            other => other.show(),
        }
    }

    fn as_dec(&self, at: &str) -> Result<DVal, RtErr> {
        match self {
            Self::Dec(d) => Ok(*d),
            _ => Err(RtErr::new("E9990", format!("se esperaba un escalar en {}", at))),
        }
    }

    /// Valor flotante con ancho (para operaciones mixtas f32/f64 → E0701).
    pub fn as_real(&self, at: &str) -> Result<(f64, u8), RtErr> {
        match self {
            Self::Real64(v) => Ok((*v, 64)),
            Self::Real32(v) => Ok((*v as f64, 32)),
            _ => Err(RtErr::new("E9990", format!("se esperaba un flotante en {}", at))),
        }
    }

    fn as_int(&self, at: &str) -> Result<i64, RtErr> {
        match self {
            Self::Int(v) => Ok(*v),
            _ => Err(RtErr::new("E9990", format!("se esperaba un entero en {}", at))),
        }
    }

    fn as_bool(&self, at: &str) -> Result<bool, RtErr> {
        match self {
            Self::Bool(b) => Ok(*b),
            _ => Err(RtErr::new("E9990", format!("se esperaba un booleano en {}", at))),
        }
    }

    /// M50: la cadena de frontera cruda (el contenido ES el valor).
    fn as_str(&self, at: &str) -> Result<Rc<str>, RtErr> {
        match self {
            Self::Str(s) => Ok(s.clone()),
            _ => Err(RtErr::new("E9990", format!("se esperaba una cadena de frontera en {}", at))),
        }
    }

    fn as_mat(&self, at: &str) -> Result<(i64, i64, Rc<Vec<Val>>), RtErr> {
        match self {
            Self::Mat { rows, cols, data } => Ok((*rows, *cols, data.clone())),
            _ => Err(RtErr::new("E0401", format!("se esperaba una matriz en {}", at))),
        }
    }
}

const STEP_BUDGET: u64 = 10_000_000;
const DEPTH_LIMIT: u32 = 64;

pub struct Interp {
    steps: u64,
    depth: u32,
    /// M16: divisor-cero dentro de `checked(x'div(…))` — el E0601 se
    /// convierte en `Err("E0601")` (singular → Err) en el `Checked`
    /// inmediato, en lugar de abortar.
    pending_div_err: Option<String>,
}

impl Default for Interp {
    fn default() -> Self {
        Self::new()
    }
}

impl Interp {
    pub fn new() -> Self {
        Self { steps: 0, depth: 0,
            pending_div_err: None,
        }
    }

    /// Punto de entrada: ejecuta `name` del módulo con argumentos concretos.
    pub fn run_entry(module: &IrModule, name: &str, args: &[Val]) -> Result<Val, RtErr> {
        Interp::new().call(module, name, args, &[])
    }

    fn call(&mut self, module: &IrModule, name: &str, args: &[Val], generics: &[i64]) -> Result<Val, RtErr> {
        if self.depth >= DEPTH_LIMIT {
            return Err(RtErr::new("E9990", "profundidad de llamada excedida (¿recursión?)"));
        }
        let f = module
            .find(name)
            .ok_or_else(|| RtErr::new("E9990", format!("función ausente en el IR: {}", name)))?;
        if args.len() != f.params.len() {
            return Err(RtErr::new(
                "E9990",
                format!("{} espera {} argumentos, recibe {}", name, f.params.len(), args.len()),
            ));
        }
        // ONE CHECK AT THE BORDER (entrada, M16): los argumentos se ALINEAN a
        // la escala declarada del parámetro — el harness `--exec` pasa
        // literales a escala 0; el ABI C documenta la escala por argumento.
            let mut aligned_args: Vec<Val> = Vec::with_capacity(args.len());
        for (i, a) in args.iter().enumerate() {
            let want = f.scales[i];
            aligned_args.push(match a {
                // M18 — frontera de FLOTANTES: un argumento Exact (el
                // harness --exec pasa literales decimales) entra a un
                // parámetro Approx como su f64/f32 MÁS CERCANO — el mismo
                // redondeo que approx() (ToF: texto decimal → parse f64).
                Val::Dec(d) if f.kinds[i] == super::Kind::F64 => {
                    let text = kernel::fmt_dec(d.m, d.s);
                    let v: f64 = text
                        .parse()
                        .map_err(|_| RtErr::new("E9990", "entrada flotante no parseable"))?;
                    Val::Real64(v)
                }
                Val::Dec(d) if f.kinds[i] == super::Kind::F32 => {
                    let text = kernel::fmt_dec(d.m, d.s);
                    let v: f64 = text
                        .parse()
                        .map_err(|_| RtErr::new("E9990", "entrada flotante no parseable"))?;
                    Val::Real32(v as f32)
                }
                Val::Dec(d) if d.s < want => Val::from_dec(kernel::align(*d, want)?),
                // M47: frontera de intervalos — el harness pasa literales a
                // escala 0; el parámetro Iv NO alinea (la escala es del valor).
                Val::Iv { .. } if f.params[i].1 == super::Shape::Iv => a.clone(),
                // M49: la cadena de frontera pasa CRUDA (el contenido es
                // runtime — el intérprete no alinea ni transforma).
                Val::Str(..) if f.params[i].1 == super::Shape::Str => a.clone(),
                // M50: el byte de frontera pasa CRUDO (0..255 exacto).
                Val::Char(_) if f.params[i].1 == super::Shape::Char => a.clone(),
                Val::Mat { rows, cols, data } if f.kinds[i] == super::Kind::Mat => {
                    let mut out = Vec::with_capacity(data.len());
                    let mut bad = false;
                    for c in data.iter() {
                        match c {
                            Val::Dec(d) if d.s < want => match kernel::align(*d, want) {
                                Ok(x) => out.push(Val::from_dec(x)),
                                Err(_) => {
                                    bad = true;
                                    break;
                                }
                            },
                            o => out.push(o.clone()),
                        }
                    }
                    if bad {
                        return Err(RtErr::new("E9990", "alineación de entrada matricial excedió i128"));
                    }
                    Val::mat(*rows, *cols, out)
                }
                o => o.clone(),
            });
        }
        let args: &Vec<Val> = &aligned_args;
        self.depth += 1;
        let r = self.exec_fn(module, f, args, generics);
        self.depth -= 1;
        r
    }

    fn exec_fn(
        &mut self,
        module: &IrModule,
        f: &super::IrFn,
        args: &[Val],
        generics: &[i64],
    ) -> Result<Val, RtErr> {
        // Tabla de dims: dims reales de los argumentos + genéricos explícitos.
        // ONE CHECK AT THE BORDER (RFC-0001 §frontera): toda dim genérica debe
        // ligarse a valores consistentes; una discrepancia es un llamador que
        // miente sobre las dimensiones (E0401 en frontera).
        let mut dims: BTreeMap<String, i64> = BTreeMap::new();
        for (k, g) in generics.iter().enumerate() {
            if let Some(gn) = f.generic_names.get(k) {
                dims.insert(gn.clone(), *g);
            }
        }
        for ds in &f.dim_sources {
            let a = &args[ds.param as usize];
            let (rows, cols, _) = a.as_mat(&f.params[ds.param as usize].0)?;
            let v = if ds.side == Side::Rows { rows } else { cols };
            match dims.get(&ds.name) {
                Some(prev) if *prev != v => {
                    return Err(RtErr::new(
                        "E0401",
                        format!(
                            "frontera: la dim {} está ligada a valores distintos ({} ≠ {}): el llamador miente",
                            ds.name, prev, v
                        ),
                    ));
                }
                _ => {
                    dims.insert(ds.name.clone(), v);
                }
            }
        }
        // Cotas declaradas (`N : Dim in lo..hi`): el valor real debe cumplirlas.
        for (name, b) in &f.generic_bounds {
            if let Some((lo, hi)) = b {
                if let Some(v) = dims.get(name) {
                    if *v < *lo || *v > *hi {
                        return Err(RtErr::new(
                            "E0401",
                            format!(
                                "frontera: dim {} = {} fuera de la cota declarada {}..{}",
                                name, v, lo, hi
                            ),
                        ));
                    }
                }
            }
        }

        self.pending_div_err = None;
        let mut regs: Vec<Option<Val>> = vec![None; f.ntmps as usize];
        for (i, a) in args.iter().enumerate() {
            // `Fuente<T>` param: la entrada llega como escalar y se envuelve
            // (procedencia demostrada en la frontera por el checker).
            regs[i] = Some(match (&f.params[i].1, a) {
                (super::Shape::Fuente, Val::Dec(d)) => Val::Fuente(Rc::new(Val::Dec(*d))),
                _ => a.clone(),
            });
        }

        let mut cur: u32 = 0;
        let mut prev: Option<u32> = None;
        loop {
            self.steps += 1;
            if self.steps > STEP_BUDGET {
                return Err(RtErr::new("E9990", "presupuesto de pasos del oráculo excedido"));
            }
            let b = &f.blocks[cur as usize];
            for phi in &b.phis {
                let p = prev.ok_or_else(|| RtErr::new("E9990", "bloque con φ alcanzado sin predecesor"))?;
                let (_, t) = phi
                    .inputs
                    .iter()
                    .find(|(bid, _)| *bid == p)
                    .ok_or_else(|| RtErr::new("E9990", format!("φ v{} sin arista desde bb{}", phi.dst, p)))?;
                let v = regs[*t as usize]
                    .clone()
                    .ok_or_else(|| RtErr::new("E9990", format!("φ lee v{} indefinido", t)))?;
                regs[phi.dst as usize] = Some(v);
            }
            for i_idx in 0..b.ins.len() {
                // Préstamo disjunto: ins vive en f; regs es &mut propio.
                let ins = &b.ins[i_idx];
                if let Some(v) = self.eval(module, f, ins, &dims, &mut regs)? {
                    return Ok(v); // propagación de Err vía `?`
                }
            }
            match &b.term {
                Some(Term::Ret(v)) => match v {
                    Some(t) => {
                        let got = regs[*t as usize]
                            .clone()
                            .ok_or_else(|| RtErr::new("E9990", "retorna v indefinido"))?;
                        // Contrato Result: un valor directo devuelto ya demostró
                        // su rango en compila → se reporta como Ok (igual que
                        // el wrap del backend C).
                        return Ok(match (f.ret, got) {
                            (super::RetKind::ResScalar, Val::Dec(d)) => {
                                Val::ResOk(Rc::new(Val::Dec(d)))
                            }
                            // M16: un payload de MATRIZ devuelto directo (por
                            // `?` o demostrado) se reporta como Ok — igual
                            // que el wrap del backend C.
                            (super::RetKind::ResMat, other @ Val::Mat { .. }) => {
                                Val::ResOk(Rc::new(other))
                            }
                            (_, other) => other,
                        });
                    }
                    None => return Err(RtErr::new("E9990", "return vacío en función con retorno")),
                },
                Some(Term::Jmp(t)) => {
                    prev = Some(cur);
                    cur = *t;
                }
                Some(Term::Br { cond, t, f: fb }) => {
                    let c = regs[*cond as usize]
                        .clone()
                        .ok_or_else(|| RtErr::new("E9990", "condición indefinida"))?
                        .as_bool("br")?;
                    prev = Some(cur);
                    cur = if c { *t } else { *fb };
                }
                None => return Err(RtErr::new("E9990", "bloque sin terminador")),
            }
        }
    }

    /// Evalúa una instrucción; `Ok(Some(v))` = retorno anticipado (propagación).
    fn eval(
        &mut self,
        module: &IrModule,
        _f: &super::IrFn,
        ins: &Ins,
        dims: &BTreeMap<String, i64>,
        regs: &mut Vec<Option<Val>>,
    ) -> Result<Option<Val>, RtErr> {
        let get = |t: u32| -> Result<Val, RtErr> {
            regs[t as usize]
                .clone()
                .ok_or_else(|| RtErr::new("E9990", format!("lee v{} indefinido", t)))
        };
        // M16: un `pending` que no consume el Checked inmediato se descarta.
        if self.pending_div_err.is_some()
            && !matches!(ins, Ins::DivMode { .. } | Ins::Checked { .. })
        {
            self.pending_div_err = None;
        }
        match ins {
            Ins::Const { dst, m, s } => {
                regs[*dst as usize] = Some(Val::dec(*m, *s));
            }
            Ins::IntConst { dst, v } => {
                regs[*dst as usize] = Some(Val::Int(*v));
            }
            Ins::StrLit { dst, text } => {
                regs[*dst as usize] = Some(Val::Str(std::rc::Rc::from(text.as_str())));
            }
            Ins::CharLit { dst, byte } => {
                regs[*dst as usize] = Some(Val::Char(*byte));
            }
            Ins::Largo { dst, src } => {
                // M50: el espejo de strlen — los BYTES de la cadena (sin NUL
                // ⇒ exacto; UTF-8 son bytes, la honestidad del texto).
                let s = get(*src)?.as_str("largo")?;
                regs[*dst as usize] = Some(Val::dec(s.len() as i128, 0));
            }
            Ins::ByteAt { dst, src, idx } => {
                let s = get(*src)?.as_str("byte")?;
                let i = match get(*idx)? {
                    Val::Int(v) => v,
                    Val::Dec(d) if d.s == 0 => i64::try_from(d.m)
                        .map_err(|_| RtErr::new("E0102", "índice de byte excede i64"))?,
                    _ => return Err(RtErr::new("E9990", "se esperaba un entero en índice de byte")),
                };
                let len = s.len() as i64;
                if i < 1 || i > len {
                    return Err(RtErr::new(
                        "E0403",
                        format!("índice de byte {} fuera de 1..{} (base 1, como las matrices)", i, len),
                    ));
                }
                regs[*dst as usize] = Some(Val::Char(s.as_bytes()[(i - 1) as usize]));
            }
            Ins::CharOf { dst, src } => {
                let a = get(*src)?.as_dec("char")?;
                if a.s != 0 || a.m < 0 || a.m > 255 {
                    return Err(RtErr::new("E0903", "char(…): el byte exacto es 0..255"));
                }
                regs[*dst as usize] = Some(Val::Char(a.m as u8));
            }
            Ins::Codigo { dst, src } => {
                let v = get(*src)?;
                match v {
                    Val::Char(b) => regs[*dst as usize] = Some(Val::dec(b as i128, 0)),
                    _ => return Err(RtErr::new("E9990", "codigo exige un Char")),
                }
            }
            Ins::BoolConst { dst, v } => {
                regs[*dst as usize] = Some(Val::Bool(*v));
            }
            Ins::Add { dst, lhs, rhs } => bin(regs, *dst, *lhs, *rhs, arith_add)?,
            Ins::Sub { dst, lhs, rhs } => bin(regs, *dst, *lhs, *rhs, arith_sub)?,
            Ins::Mul { dst, lhs, rhs } => bin(regs, *dst, *lhs, *rhs, arith_mul)?,
            Ins::Hadamard { dst, lhs, rhs } => bin(regs, *dst, *lhs, *rhs, arith_hadamard)?,
            Ins::Neg { dst, src } => {
                // Universo Exact y Approx (M4/M5): negación por valor.
                let v = get(*src)?;
                regs[*dst as usize] = Some(match v {
                    Val::Real64(x) => Val::Real64(-x),
                    Val::Real32(x) => Val::Real32(-x),
                    _ => {
                        let a = v.as_dec("neg")?;
                        Val::from_dec(kernel::neg(a)?)
                    }
                });
            }
            Ins::Pow { dst, base, exp } => {
                let a = get(*base)?.as_dec("potencia")?;
                regs[*dst as usize] = Some(Val::from_dec(kernel::pow(a, *exp)?));
            }
            Ins::DivMode { dst, lhs, rhs, f: fout, mode } => {
                let a = get(*lhs)?;
                let y = get(*rhs)?;
                regs[*dst as usize] = Some(match (&a, &y) {
                    // M22: mezcla Int↔Dec — el entero se promueve a Decimal<0, 0>.
                    (Val::Dec(_) | Val::Int(_), Val::Dec(_) | Val::Int(_)) => {
                        let xv = dec_of(&a)
                            .ok_or_else(|| RtErr::new("E9990", "'div: dividendo no escalar"))?;
                        let yv = dec_of(&y)
                            .ok_or_else(|| RtErr::new("E9990", "'div: divisor no escalar"))?;
                        // M16: divisor-cero dentro de checked → veneno que el
                        // Checked inmediato convierte en ResErr("E0601").
                        match kernel::div_to(xv, yv, *fout, *mode) {
                            Ok(d) => Val::from_dec(d),
                            Err(e) if e.code == "E0601" => {
                                self.pending_div_err = Some("E0601".into());
                                Val::from_dec(kernel::DVal { m: 0, s: *fout })
                            }
                            Err(e) => return Err(e),
                        }
                    }
                    (Val::Mat { .. }, Val::Dec(yv)) => {
                        map_mat(&a, "'div", |d| kernel::div_to(d, *yv, *fout, *mode))?
                    }
                    _ => return Err(RtErr::new("E9990", "'div: operandos no soportados en M2")),
                });
            }
            // ─── M43: intervalos de primera clase ───
            Ins::IvNew { dst, lo, hi, s } => {
                let a = dec_of(&get(*lo)?)
                    .ok_or_else(|| RtErr::new("E9990", "extremo izquierdo del intervalo no escalar"))?;
                let b = dec_of(&get(*hi)?)
                    .ok_or_else(|| RtErr::new("E9990", "extremo derecho del intervalo no escalar"))?;
                let s0 = (*s).max(a.s).max(b.s);
                let iv = abaco_domain::interval::Interval { lo: a.m, hi: a.m }
                    .align(a.s, s0)
                    .ok_or_else(|| RtErr::new("E0102", "overflow alineando el extremo izquierdo"))?;
                let jv = abaco_domain::interval::Interval { lo: b.m, hi: b.m }
                    .align(b.s, s0)
                    .ok_or_else(|| RtErr::new("E0102", "overflow alineando el extremo derecho"))?;
                if iv.lo > jv.hi {
                    return Err(RtErr::new(
                        "E0803",
                        "intervalo imposible: el extremo izquierdo excede al derecho",
                    ));
                }
                regs[*dst as usize] = Some(Val::Iv { lo: iv.lo, hi: jv.hi, s: s0 });
            }
            Ins::IvBin { dst, op, lhs, rhs } => {
                use abaco_domain::interval as aiv;
                let (ia, sa) = iv_of(&get(*lhs)?)?;
                let (ib, sb) = iv_of(&get(*rhs)?)?;
                let (iv, s0) = match op {
                    IvOp::Add => aiv::iv_add(ia, sa, ib, sb),
                    IvOp::Sub => aiv::iv_sub(ia, sa, ib, sb),
                    IvOp::Mul => aiv::iv_mul(ia, sa, ib, sb),
                }
                .ok_or_else(|| RtErr::new("E0102", "presupuesto excedido en aritmética de intervalos"))?;
                regs[*dst as usize] = Some(Val::Iv { lo: iv.lo, hi: iv.hi, s: s0 });
            }
            Ins::IvNeg { dst, src } => {
                use abaco_domain::interval as aiv;
                let (ia, sa) = iv_of(&get(*src)?)?;
                let (iv, s0) = aiv::iv_neg(ia, sa)
                    .ok_or_else(|| RtErr::new("E0102", "overflow en la negación del intervalo"))?;
                regs[*dst as usize] = Some(Val::Iv { lo: iv.lo, hi: iv.hi, s: s0 });
            }
            Ins::IvDiv { dst, lhs, rhs, f } => {
                use abaco_domain::interval as aiv;
                let (ia, sa) = iv_of(&get(*lhs)?)?;
                let (ib, sb) = iv_of(&get(*rhs)?)?;
                match aiv::iv_div_out(ia, sa, ib, sb, *f) {
                    Some(iv) => regs[*dst as usize] = Some(Val::Iv { lo: iv.lo, hi: iv.hi, s: *f }),
                    None => {
                        return Err(RtErr::new(
                            "E0804",
                            "el denominador del intervalo contiene al cero",
                        ))
                    }
                }
            }
            Ins::IvProj { dst, src, hi_bound } => {
                let (iv, s) = iv_of(&get(*src)?)?;
                let m = if *hi_bound { iv.hi } else { iv.lo };
                regs[*dst as usize] = Some(Val::from_dec(kernel::DVal { m, s }));
            }
            Ins::IvWidth { dst, src } => {
                use abaco_domain::interval as aiv;
                let (iv, s) = iv_of(&get(*src)?)?;
                let w = aiv::iv_width(iv, s)
                    .ok_or_else(|| RtErr::new("E0102", "overflow en el ancho del intervalo"))?;
                regs[*dst as usize] = Some(Val::from_dec(kernel::DVal { m: w, s }));
            }
            Ins::IvIn { dst, lhs, rhs } => {
                use abaco_domain::interval as aiv;
                let a = get(*lhs)?;
                let b = get(*rhs)?;
                let (ib, sb) = iv_of(&b)?;
                let r = match dec_of(&a) {
                    Some(d) => aiv::iv_contains_point(d.m, d.s, ib, sb),
                    None => {
                        let (ia, sa) = iv_of(&a)?;
                        aiv::iv_subset(ia, sa, ib, sb)
                    }
                }
                .ok_or_else(|| RtErr::new("E0102", "overflow alineando en la membresía"))?;
                regs[*dst as usize] = Some(Val::Bool(r));
            }
            Ins::Mod { dst, lhs, rhs } => {
                // M22: mezcla Int↔Dec — el entero se promueve a Decimal<0, 0>.
                let a = dec_of(&get(*lhs)?)
                    .ok_or_else(|| RtErr::new("E9990", "se esperaba un escalar en 'mod"))?;
                let y = dec_of(&get(*rhs)?)
                    .ok_or_else(|| RtErr::new("E9990", "se esperaba un escalar en 'mod divisor"))?;
                regs[*dst as usize] = Some(Val::from_dec(kernel::mod_to(a, y)?));
            }
            Ins::Widen { dst, src, to } => {
                let a = get(*src)?.as_dec("widen")?;
                regs[*dst as usize] = Some(Val::from_dec(kernel::align(a, *to)?));
            }
            Ins::FLit { dst, bits, width } => {
                regs[*dst as usize] = Some(Val::from_bits(*bits, *width));
            }
            Ins::ToF { dst, src, width } => {
                let d = get(*src)?.as_dec("approx")?;
                let text = kernel::fmt_dec(d.m, d.s);
                let v: f64 = text.parse().map_err(|_| RtErr::new("E9990", "approx: decimal no parseable"))?;
                regs[*dst as usize] = Some(if *width == 32 { Val::Real32(v as f32) } else { Val::Real64(v) });
            }
            Ins::ToExact { dst, src, p, f } => {
                let (v, _) = get(*src)?.as_real("exact_checked")?;
                regs[*dst as usize] = Some(exact_checked(v, *p, *f)?);
            }
            Ins::Assert { cond } => {
                let ok = get(*cond)?.as_bool("assume")?;
                if !ok {
                    return Err(RtErr::new(
                        "E0710",
                        "obligación assume incumplida en runtime (perfil dev, RFC-0002 §4.4)",
                    ));
                }
            }
            Ins::Print { args } => {
                // M44: salida de texto — render EXACTO espejo del C emitido
                // (aba_print_dec/mat/res/iv + fputs). Concatena y cierra con
                // \n: una sentencia print = una línea.
                let mut line = String::new();
                for a in args {
                    line.push_str(&get(*a)?.show());
                }
                println!("{}", line);
            }
            Ins::Texto { dst, args } => {
                // M48: composición de texto EXACTA — el MISMO render de M44
                // (Val::show por argumento), concatenado; el resultado es
                // una cadena de frontera (Val::Str).
                let mut s = String::new();
                for a in args {
                    s.push_str(&get(*a)?.show());
                }
                regs[*dst as usize] = Some(Val::Str(std::rc::Rc::from(s.as_str())));
            }
            Ins::FDiv { dst, lhs, rhs } => {
                let (a, wa) = get(*lhs)?.as_real("'/'")?;
                let (b, wb) = get(*rhs)?.as_real("'/'")?;
                if wa != wb {
                    return Err(RtErr::new("E0701", "división flotante entre anchos distintos"));
                }
                if b == 0.0 {
                    return Err(RtErr::new("E0601", "división flotante por cero"));
                }
                regs[*dst as usize] = Some(if wa == 32 { Val::Real32((a as f32) / (b as f32)) } else { Val::Real64(a / b) });
            }
            Ins::RoundMode { dst, src, f: fout, mode } => {
                let a = get(*src)?;
                regs[*dst as usize] = Some(match a {
                    Val::Dec(d) => Val::from_dec(kernel::round_to(d, *fout, *mode)?),
                    m @ Val::Mat { .. } => map_mat(&m, "'round", |d| kernel::round_to(d, *fout, *mode))?,
                    _ => return Err(RtErr::new("E9990", "'round sobre no-numérico")),
                });
            }
            Ins::ToInt { dst, src } => {
                let a = get(*src)?;
                regs[*dst as usize] = Some(match a {
                    Val::Dec(d) if d.s == 0 => Val::Int(
                        i64::try_from(d.m).map_err(|_| RtErr::new("E0102", "índice excede i64"))?,
                    ),
                    _ => return Err(RtErr::new("E9990", "ToInt sobre no-entero")),
                });
            }
            Ins::SqrtMode { dst, src, f: fout, mode } => {
                let a = get(*src)?;
                regs[*dst as usize] = Some(match a {
                    Val::Dec(d) => Val::from_dec(kernel::sqrt_to(d, *fout, *mode)?),
                    m @ Val::Mat { .. } => map_mat(&m, "'sqrt", |d| kernel::sqrt_to(d, *fout, *mode))?,
                    _ => return Err(RtErr::new("E9990", "'sqrt sobre no-numérico")),
                });
            }
            Ins::NrootMode { dst, src, n, f: fout, mode } => {
                let a = get(*src)?;
                regs[*dst as usize] = Some(match a {
                    Val::Dec(d) => Val::from_dec(kernel::nroot_to(d, *n, *fout, *mode)?),
                    m @ Val::Mat { .. } => map_mat(&m, "'nroot", |d| kernel::nroot_to(d, *n, *fout, *mode))?,
                    _ => return Err(RtErr::new("E9990", "'nroot sobre no-numérico")),
                });
            }
            Ins::Abs { dst, src } => {
                let a = get(*src)?;
                regs[*dst as usize] = Some(match a {
                    Val::Dec(d) => Val::from_dec(kernel::abs(d)?),
                    m @ Val::Mat { .. } => map_mat(&m, "'abs", kernel::abs)?,
                    _ => return Err(RtErr::new("E9990", "'abs sobre no-numérico")),
                });
            }
            Ins::Cmp { dst, op, lhs, rhs } => {
                let a = get(*lhs)?;
                let b = get(*rhs)?;
                let r = match (&a, &b) {
                    (Val::Real64(x), Val::Real64(y)) => x.partial_cmp(y).map(|o| apply_cmp(*op, o)).unwrap_or(false),
                    (Val::Real32(x), Val::Real32(y)) => x.partial_cmp(y).map(|o| apply_cmp(*op, o)).unwrap_or(false),
                    (Val::Int(x), Val::Int(y)) => apply_cmp(*op, x.cmp(y)),
                    (Val::Bool(x), Val::Bool(y)) => match op {
                        abaco_lang::ast::CmpOp::Eq => x == y,
                        abaco_lang::ast::CmpOp::Ne => x != y,
                        _ => return Err(RtErr::new("E9990", "orden sobre booleanos no definido")),
                    },
                    // M22: comparación MIXTA Int↔Dec — la var de loop es
                    // Val::Int y el literal puede lower como Val::Dec; el
                    // Int se promueve a Decimal<0, 0> (el entero es el
                    // subconjunto) y kernel::cmp alinea escalas.
                    (Val::Int(x), Val::Dec(y)) => {
                        let xd = DVal { m: *x as i128, s: 0 };
                        let o = kernel::cmp(xd, *y)
                            .ok_or_else(|| RtErr::new("E0102", "overflow al alinear comparación"))?;
                        apply_cmp(*op, o)
                    }
                    (Val::Dec(x), Val::Int(y)) => {
                        let yd = DVal { m: *y as i128, s: 0 };
                        let o = kernel::cmp(*x, yd)
                            .ok_or_else(|| RtErr::new("E0102", "overflow al alinear comparación"))?;
                        apply_cmp(*op, o)
                    }
                    // M50: la frontera se compara EXACTA — bytes por su
                    // código, cadenas byte-lexicográfico (Rust str Ord ES el
                    // orden de bytes = strcmp sin NUL).
                    (Val::Char(x), Val::Char(y)) => apply_cmp(*op, x.cmp(y)),
                    (Val::Str(x), Val::Str(y)) => apply_cmp(*op, x.cmp(y)),
                    _ => {
                        let x = a.as_dec("comparación")?;
                        let y = b.as_dec("comparación")?;
                        apply_cmp(
                            *op,
                            kernel::cmp(x, y)
                                .ok_or_else(|| RtErr::new("E0102", "overflow al alinear comparación"))?,
                        )
                    }
                };
                regs[*dst as usize] = Some(Val::Bool(r));
            }
            Ins::Checked { dst, src, lo, hi, s_t } => {
                if let Some(code) = self.pending_div_err.take() {
                    regs[*dst as usize] = Some(Val::ResErr(code));
                    return Ok(None);
                }
                let a = get(*src)?;
                // M16: un checked sobre un Result ya fallado propaga el Err
                // (el asignado a `var` sin `?` quedó envenenado; el siguiente
                // checked del return lo convierte en la salida de la fn).
                if let Val::ResErr(c) = &a {
                    regs[*dst as usize] = Some(Val::ResErr(c.clone()));
                    return Ok(None);
                }
                match a {
                    Val::Dec(d) => {
                        let aligned = if d.s <= *s_t { kernel::align(d, *s_t)? } else {
                            return Err(RtErr::new(
                                "E0204",
                                "checked sobre escala mayor que el destino (el orden normativo lo prohíbe)",
                            ));
                        };
                        regs[*dst as usize] = Some(if aligned.m >= *lo && aligned.m <= *hi {
                            Val::ResOk(Rc::new(Val::dec(aligned.m, *s_t)))
                        } else {
                            Val::ResErr("E0501".into())
                        });
                    }
                    Val::Mat { rows, cols, data } => {
                        // checked sobre matriz: celda a celda; desde M16 una
                        // celda fuera de rango es ResErr("E0501") — el canal
                        // Err cruza la frontera de la función en lugar de abortar.
                        let mut out = Vec::with_capacity(data.len());
                        let mut bad = false;
                        for cell in data.iter() {
                            let d = cell.as_dec("checked")?;
                            let aligned = if d.s <= *s_t { kernel::align(d, *s_t)? } else {
                                return Err(RtErr::new("E0204", "checked sobre escala mayor"));
                            };
                            if aligned.m >= *lo && aligned.m <= *hi {
                                out.push(Val::dec(aligned.m, *s_t));
                            } else {
                                bad = true;
                                break;
                            }
                        }
                        regs[*dst as usize] = Some(if bad {
                            Val::ResErr("E0501".into())
                        } else {
                            Val::ResOk(Rc::new(Val::mat(rows, cols, out)))
                        });
                    }
                    _ => return Err(RtErr::new("E9990", "checked sobre tipo no numérico")),
                }
            }
            Ins::Saturate { dst, src, lo, hi, s_t } => {
                let d = get(*src)?.as_dec("saturate")?;
                let aligned = kernel::align(d, *s_t)?;
                let m = aligned.m.clamp(*lo, *hi);
                regs[*dst as usize] = Some(Val::dec(m, *s_t));
            }
            Ins::Propagate { dst, src } => {
                let a = get(*src)?;
                match a {
                    Val::ResOk(v) => regs[*dst as usize] = Some((*v).clone()),
                    Val::ResErr(c) => return Ok(Some(Val::ResErr(c))),
                    _ => return Err(RtErr::new("E9990", "? exige un Result")),
                }
            }
            Ins::MatLit { dst, rows, cols, elems } => {
                let mut data = Vec::with_capacity(elems.len());
                for e in elems {
                    data.push(get(*e)?);
                }
                regs[*dst as usize] = Some(Val::mat(*rows as i64, *cols as i64, data));
            }
            Ins::Transpose { dst, src } => {
                let (r, c, data) = get(*src)?.as_mat("'transpose")?;
                let mut out = vec![Val::dec(0, 0); (r * c) as usize];
                for i in 0..r {
                    for j in 0..c {
                        out[(j * r + i) as usize] = data[(i * c + j) as usize].clone();
                    }
                }
                regs[*dst as usize] = Some(Val::mat(c, r, out));
            }
            Ins::Sum { dst, src } => {
                let (_, _, data) = get(*src)?.as_mat("sum")?;
                if matches!(data.first(), Some(Val::Real64(_))) {
                    // Orden de reducción documentado: ascendente (§2.6).
                    let mut acc = 0.0f64;
                    for cell in data.iter() {
                        match cell {
                            Val::Real64(v) => acc += v,
                            _ => return Err(RtErr::new("E9990", "sum flotante con celda no flotante")),
                        }
                    }
                    regs[*dst as usize] = Some(Val::Real64(acc));
                } else {
                    let mut acc: Option<DVal> = None;
                    for cell in data.iter() {
                        let d = cell.as_dec("sum")?;
                        acc = Some(match acc {
                            None => d,
                            Some(x) => kernel::add(x, d)?,
                        });
                    }
                    regs[*dst as usize] = Some(Val::from_dec(acc.ok_or_else(|| {
                        RtErr::new("E9990", "sum sobre matriz vacía")
                    })?));
                }
            }
            // M30 — I/O de datos estructurada: el archivo se lee EN RUNTIME
            // (los datos externos no son constantes del programa).
            Ins::LeerCsv { dst, path, rows, cols, digits, scale } => {
                let v = leer_csv(path, *rows, *cols, *digits, *scale)?;
                regs[*dst as usize] = Some(v);
            }
            Ins::SumAxis { dst, src, axis } => {
                let (r, c, data) = get(*src)?.as_mat("sum_axis")?;
                let (nr, nc) = if *axis == 0 { (1i64, c) } else { (r, 1i64) };
                let mut out: Vec<Val> = Vec::with_capacity((nr * nc) as usize);
                match data.first() {
                    Some(Val::Real64(_)) | Some(Val::Real32(_)) => {
                        // Orden documentado: ascendente (§2.6) sobre el eje.
                        for j in 0..(nr * nc) as usize {
                            let mut acc = 0.0f64;
                            for k in 0..(if *axis == 0 { r } else { c }) as usize {
                                let idx = if *axis == 0 { k * c as usize + j } else { j * c as usize + k };
                                if let Val::Real64(x) = data[idx] { acc += x; }
                                else if let Val::Real32(x) = data[idx] { acc += x as f64; }
                            }
                            out.push(Val::Real64(acc));
                        }
                    }
                    _ => {
                        let s0 = match data.first() { Some(Val::Dec(d)) => d.s, _ => 0 };
                        for j in 0..(nr * nc) as usize {
                            let mut acc: i128 = 0;
                            for k in 0..(if *axis == 0 { r } else { c }) as usize {
                                let idx = if *axis == 0 { k * c as usize + j } else { j * c as usize + k };
                                acc += data[idx].as_dec("sum_axis")?.m;
                            }
                            out.push(Val::Dec(kernel::DVal { m: acc, s: s0 }));
                        }
                    }
                }
                regs[*dst as usize] = Some(Val::Mat { rows: nr, cols: nc, data: std::rc::Rc::new(out) });
            }
            Ins::MathFn { dst, src, which } => {
                let (x, w) = get(*src)?.as_real("math")?;
                let y = x as f64;
                let r = match *which {
                    0 => y.sqrt(),
                    1 => y.exp(),
                    2 => y.ln(),
                    3 => y.sin(),
                    4 => y.cos(),
                    5 => y.abs(),
                    6 => y.tan(),
                    7 => y.asin(),
                    8 => y.acos(),
                    _ => y.abs(),
                };
                regs[*dst as usize] = Some(if w == 32 { Val::Real32(r as f32) } else { Val::Real64(r) });
            }
            Ins::MathFn2 { dst, a, b, which } => {
                let (xa, wa) = get(*a)?.as_real("math")?;
                let (xb, wb) = get(*b)?.as_real("math")?;
                let r = match *which {
                    9 => xa.atan2(xb),
                    10 => xa.powf(xb),
                    _ => xa.hypot(xb),
                };
                let w = wa.max(wb);
                regs[*dst as usize] = Some(if w == 32 { Val::Real32(r as f32) } else { Val::Real64(r) });
            }
            Ins::SetIndex { src, row, col, val } => {
                // M15: escritura en sitio — la variable ES la celda (P6).
                let ri = get(*row)?.as_int("índice fila")?;
                let ci = get(*col)?.as_int("índice columna")?;
                let nuevo = get(*val)?.clone();
                let slot = regs[*src as usize]
                    .as_mut()
                    .ok_or_else(|| RtErr::new("E9990", "escritura sobre registro vacío"))?;
                match slot {
                    Val::Mat { rows, cols, data } => {
                        if ri < 1 || ri > *rows || ci < 1 || ci > *cols {
                            return Err(RtErr::new(
                                "E0403",
                                format!("índice [{}, {}] fuera del rango real de la matriz {}×{}", ri, ci, rows, cols),
                            ));
                        }
                        std::rc::Rc::make_mut(data)[((ri - 1) * *cols + (ci - 1)) as usize] = nuevo;
                    }
                    _ => return Err(RtErr::new("E9990", "escritura a elemento sobre no-matriz")),
                }
            }
            Ins::CopyMat { dst, src } => {
                // M16: semántica de valor — el Rc se COMPARTE aquí a propósito:
                // la primera escritura (Rc::make_mut) clona y aísla (COW).
                let v = get(*src)?;
                regs[*dst as usize] = Some(v.clone());
            }
            Ins::Index { dst, src, row, col } => {
                let (r, c, data) = get(*src)?.as_mat("índice")?;
                let ri = get(*row)?.as_int("índice de fila")?;
                let ci = get(*col)?.as_int("índice de columna")?;
                if ri < 1 || ri > r || ci < 1 || ci > c {
                    return Err(RtErr::new(
                        "E0403",
                        format!("índice [{}, {}] fuera del rango real de la matriz {}×{}", ri, ci, r, c),
                    ));
                }
                regs[*dst as usize] = Some(data[((ri - 1) * c + (ci - 1)) as usize].clone());
            }
            Ins::DimParam { dst, name } => {
                let v = dims
                    .get(name)
                    .copied()
                    .ok_or_else(|| RtErr::new("E0402", format!("dim {} sin valor en esta instanciación", name)))?;
                regs[*dst as usize] = Some(Val::Int(v));
            }
            // M11: el único productor baja Kind::Dec escala 0 — la dim
            // materializada es un Decimal exacto (el checker la demostró
            // ≥ 1 con la cota de la dim).
            Ins::RowsOf { dst, src } => {
                let (r, _, _) = get(*src)?.as_mat("rows")?;
                regs[*dst as usize] = Some(Val::dec(r as i128, 0));
            }
            Ins::ColsOf { dst, src } => {
                let (_, c, _) = get(*src)?.as_mat("cols")?;
                regs[*dst as usize] = Some(Val::dec(c as i128, 0));
            }
            Ins::FuenteVal { dst, src } => {
                let a = get(*src)?;
                match a {
                    Val::Fuente(v) => regs[*dst as usize] = Some((*v).clone()),
                    _ => return Err(RtErr::new("E0303", "valor() sobre algo que no es Fuente")),
                }
            }
            Ins::Call { dst, func, args, generics } => {
                let mut vals = Vec::with_capacity(args.len());
                for a in args {
                    vals.push(get(*a)?);
                }
                let v = self.call(module, func, &vals, generics)?;
                if let Some(d) = dst {
                    regs[*d as usize] = Some(v);
                }
            }
        }
        Ok(None)
    }
}

/// Parser mínimo de entradas para `--exec`: lista JSON-ish de valores,
/// `[v1, v2, …]`; cada valor es un decimal (`-12.75`), `true/false` o una
/// matriz `[fila; fila]` (una sola fila sin `;` = 1×N).
pub fn parse_inputs(s: &str) -> Result<Vec<Val>, String> {
    let cs: Vec<char> = s.chars().collect();
    let mut p = 0usize;
    skip_ws(&cs, &mut p);
    let mut out: Vec<Val> = Vec::new();
    if p >= cs.len() {
        return Ok(out);
    }
    if cs[p] == '[' {
        p += 1; // consume el envoltorio raíz de argumentos
        loop {
            skip_ws(&cs, &mut p);
            match cs.get(p) {
                Some(']') => {
                    p += 1;
                    break;
                }
                Some(',') => {
                    p += 1;
                }
                Some(_) => out.push(parse_value(&cs, &mut p)?),
                None => return Err("']' faltante en la raíz de entradas".into()),
            }
        }
    } else {
        out.push(parse_value(&cs, &mut p)?);
    }
    skip_ws(&cs, &mut p);
    if p < cs.len() {
        return Err(format!("entrada sobrante en la posición {}", p));
    }
    Ok(out)
}

fn skip_ws(cs: &[char], p: &mut usize) {
    while *p < cs.len() && cs[*p].is_whitespace() {
        *p += 1;
    }
}

/// Un valor: escalar decimal, booleano o matriz `[f1, f2; g1, g2]`.
fn parse_value(cs: &[char], p: &mut usize) -> Result<Val, String> {
    skip_ws(cs, p);
    match cs.get(*p) {
        Some('[') => {
            *p += 1;
            let mut rows: Vec<Vec<Val>> = vec![Vec::new()];
            loop {
                skip_ws(cs, p);
                match cs.get(*p) {
                    Some(']') => {
                        *p += 1;
                        break;
                    }
                    Some(',') => {
                        *p += 1;
                    }
                    Some(';') => {
                        *p += 1;
                        rows.push(Vec::new());
                    }
                    Some(_) => rows.last_mut().unwrap().push(parse_value(cs, p)?),
                    None => return Err("']' faltante en matriz".into()),
                }
            }
            while rows.len() > 1 && rows.last().unwrap().is_empty() {
                rows.pop();
            }
            let ncols = rows[0].len();
            if ncols == 0 {
                return Err("matriz de entrada vacía".into());
            }
            if rows.iter().any(|r| r.len() != ncols) {
                return Err("filas de longitud desigual en la entrada".into());
            }
            let r = rows.len() as i64;
            let flat: Vec<Val> = rows.into_iter().flatten().collect();
            if flat
                .iter()
                .any(|v| !matches!(v, Val::Dec(_) | Val::Real64(_) | Val::Real32(_)))
            {
                return Err("matriz anidada profunda no soportada en las entradas".into());
            }
            Ok(Val::mat(r, ncols as i64, flat))
        }
        Some('t') => keyword(cs, p, "true").map(|_| Val::Bool(true)),
        Some('f') => keyword(cs, p, "false").map(|_| Val::Bool(false)),
        Some(_) => {
            let start = *p;
            if cs[*p] == '-' {
                *p += 1;
            }
            while *p < cs.len() && (cs[*p].is_ascii_digit() || cs[*p] == '.') {
                *p += 1;
            }
            // Exponente opcional + sufijo flotante f32/f64 (M4): `1.5e2f64`.
            let mut width: Option<u8> = None;
            if cs.get(*p) == Some(&'e') || cs.get(*p) == Some(&'E') {
                let mut q = *p + 1;
                if cs.get(q) == Some(&'+') || cs.get(q) == Some(&'-') {
                    q += 1;
                }
                if cs.get(q).map(|c| c.is_ascii_digit()).unwrap_or(false) {
                    while cs.get(q).map(|c| c.is_ascii_digit()).unwrap_or(false) {
                        q += 1;
                    }
                    *p = q;
                }
            }
            for (sfx, w) in [("f64", 64u8), ("f32", 32u8)] {
                let end = (*p + sfx.len()).min(cs.len());
                let tail: String = cs[*p..end].iter().collect();
                if tail == sfx {
                    width = Some(w);
                    *p = end;
                    break;
                }
            }
            let txt: String = cs[start..*p].iter().collect();
            if txt.is_empty() || txt == "-" {
                return Err(format!("valor inválido en la posición {}", start));
            }
            if let Some(w) = width {
                // Universo Approx: el sufijo define el ancho IEEE-754.
                let num = &txt[..txt.len() - 3];
                let v: f64 = num
                    .parse()
                    .map_err(|_| format!("literal flotante inválido: {}", txt))?;
                return Ok(if w == 32 { Val::Real32(v as f32) } else { Val::Real64(v) });
            }
            let (ip, fp) = match txt.split_once('.') {
                None => (txt.as_str(), ""),
                Some((a, b)) => (a, b),
            };
            let digits = format!("{}{}", ip, fp);
            let m: i128 = digits.parse().map_err(|_| format!("mantisa excede i128: {}", txt))?;
            Ok(Val::dec(m, fp.len() as u8))
        }
        None => Err("valor faltante".into()),
    }
}

fn keyword(cs: &[char], p: &mut usize, kw: &str) -> Result<(), String> {
    let end = *p + kw.len();
    let txt: String = cs[*p..end.min(cs.len())].iter().collect();
    if txt == kw {
        *p = end;
        Ok(())
    } else {
        Err(format!("se esperaba {}", kw))
    }
}

/// Aplica una operación escalar elemento a elemento sobre una matriz.
fn map_mat(a: &Val, at: &str, f: impl Fn(DVal) -> Result<DVal, RtErr>) -> Result<Val, RtErr> {
    match a {
        Val::Dec(d) => Ok(Val::from_dec(f(*d)?)),
        Val::Mat { rows, cols, data } => {
            let mut out = Vec::with_capacity(data.len());
            for c in data.iter() {
                let d = c.as_dec(at)?;
                out.push(Val::from_dec(f(d)?));
            }
            Ok(Val::mat(*rows, *cols, out))
        }
        _ => Err(RtErr::new("E9990", format!("operación no numérica en {}", at))),
    }
}

fn apply_cmp(op: abaco_lang::ast::CmpOp, o: std::cmp::Ordering) -> bool {
    use abaco_lang::ast::CmpOp::*;
    use std::cmp::Ordering::*;
    match op {
        Eq => o == Equal,
        Ne => o != Equal,
        Lt => o == Less,
        Le => o != Greater,
        Gt => o == Greater,
        Ge => o != Less,
        In => unreachable!("`in` se evalúa como IvIn (M43), nunca por orden"),
    }
}

type ArithFn = fn(&Val, &Val, &str) -> Result<Val, RtErr>;

fn bin(regs: &mut Vec<Option<Val>>, dst: u32, lhs: u32, rhs: u32, op: ArithFn) -> Result<(), RtErr> {
    let get = |t: u32| -> Result<Val, RtErr> {
        regs[t as usize]
            .clone()
            .ok_or_else(|| RtErr::new("E9990", format!("lee v{} indefinido", t)))
    };
    let a = get(lhs)?;
    let b = get(rhs)?;
    regs[dst as usize] = Some(op(&a, &b, "operación")?);
    Ok(())
}

/// M22: vista Decimal de un escalar exacto — el entero se promueve a
/// Decimal<0, 0> (subconjunto; el unificador del checker ya acepta la
/// mezcla Int↔Dec y el runtime la ejecuta en lugar de explotar).
/// M43: intervalo de un valor — el escalar se promueve a intervalo punto.
fn iv_of(v: &Val) -> Result<(abaco_domain::interval::Interval, u8), RtErr> {
    match v {
        Val::Iv { lo, hi, s } => Ok((abaco_domain::interval::Interval { lo: *lo, hi: *hi }, *s)),
        _ => dec_of(v)
            .map(|d| (abaco_domain::interval::Interval { lo: d.m, hi: d.m }, d.s))
            .ok_or_else(|| RtErr::new("E9990", "se esperaba un intervalo o escalar")),
    }
}

fn dec_of(v: &Val) -> Option<DVal> {
    match v {
        Val::Dec(d) => Some(*d),
        Val::Int(i) => Some(DVal { m: *i as i128, s: 0 }),
        _ => None,
    }
}

/// M22: par homogéneo para aritmética mixta Int↔Dec.
fn coerce_pair(a: &Val, b: &Val) -> Option<(Val, Val)> {
    match (a, b) {
        (Val::Int(x), Val::Dec(y)) => {
            Some((Val::Dec(DVal { m: *x as i128, s: 0 }), Val::Dec(*y)))
        }
        (Val::Dec(x), Val::Int(y)) => {
            Some((Val::Dec(*x), Val::Dec(DVal { m: *y as i128, s: 0 })))
        }
        _ => None,
    }
}

fn arith_add(a: &Val, b: &Val, at: &str) -> Result<Val, RtErr> {
    match (a, b) {
        (Val::Real64(x), Val::Real64(y)) => Ok(Val::Real64(x + y)),
        (Val::Real32(x), Val::Real32(y)) => Ok(Val::Real32(x + y)),
        (Val::Mat { .. }, Val::Mat { .. }) if matches!(a, Val::Mat { ref data, .. } if matches!(data.first(), Some(Val::Real64(_)))) => mat_zip(a, b, at, |x, y| match (x, y) {
            (Val::Real64(p), Val::Real64(q)) => Ok(Val::Real64(p + q)),
            (Val::Real32(p), Val::Real32(q)) => Ok(Val::Real32(p + q)),
            _ => Err(RtErr::new("E9990", "suma de matrices flotantes mixta")),
        }),
        (Val::Dec(x), Val::Dec(y)) => Ok(Val::from_dec(kernel::add(*x, *y)?)),
        (Val::Int(x), Val::Int(y)) => Ok(Val::Int(x.checked_add(*y).ok_or_else(|| RtErr::new("E0102", "overflow entero"))?)),
        (Val::Mat { .. }, Val::Mat { .. }) => mat_zip(a, b, at, |x, y| match (x, y) {
            (Val::Dec(p), Val::Dec(q)) => Ok(Val::from_dec(kernel::add(*p, *q)?)),
            _ => Err(RtErr::new("E9990", "suma de matrices no decimales")),
        }),
        (Val::Int(_), Val::Dec(_)) | (Val::Dec(_), Val::Int(_)) => {
            let (a2, b2) = coerce_pair(a, b)
                .ok_or_else(|| RtErr::new("E9990", "mezcla Int/Dec no coercible"))?;
            arith_add(&a2, &b2, at)
        }
        _ => Err(RtErr::new("E9990", format!("suma entre tipos incompatibles en {}", at))),
    }
}

fn mat_zip(a: &Val, b: &Val, at: &str, f: impl Fn(&Val, &Val) -> Result<Val, RtErr>) -> Result<Val, RtErr> {
    let (ra, ca, da) = a.as_mat(at)?;
    let (rb, cb, db) = b.as_mat(at)?;
    if ra != rb || ca != cb {
        return Err(RtErr::new("E0401", format!("dimensiones {}×{} ≠ {}×{}", ra, ca, rb, cb)));
    }
    let mut out = Vec::with_capacity(da.len());
    for i in 0..da.len() {
        out.push(f(&da[i], &db[i])?);
    }
    Ok(Val::mat(ra, ca, out))
}

fn arith_sub(a: &Val, b: &Val, at: &str) -> Result<Val, RtErr> {
    match (a, b) {
        (Val::Real64(x), Val::Real64(y)) => Ok(Val::Real64(x - y)),
        (Val::Real32(x), Val::Real32(y)) => Ok(Val::Real32(x - y)),
        (Val::Dec(x), Val::Dec(y)) => Ok(Val::from_dec(kernel::sub(*x, *y)?)),
        (Val::Int(x), Val::Int(y)) => Ok(Val::Int(x.checked_sub(*y).ok_or_else(|| RtErr::new("E0102", "overflow entero"))?)),
        (Val::Int(_), Val::Dec(_)) | (Val::Dec(_), Val::Int(_)) => {
            let (a2, b2) = coerce_pair(a, b)
                .ok_or_else(|| RtErr::new("E9990", "mezcla Int/Dec no coercible"))?;
            arith_sub(&a2, &b2, at)
        }
        _ => mat_zip(a, b, at, |x, y| match (x, y) {
            (Val::Dec(p), Val::Dec(q)) => Ok(Val::from_dec(kernel::sub(*p, *q)?)),
            _ => Err(RtErr::new("E9990", "resta de matrices no decimales")),
        }),
    }
}

fn arith_hadamard(a: &Val, b: &Val, at: &str) -> Result<Val, RtErr> {
    mat_zip(a, b, at, |x, y| match (x, y) {
        (Val::Dec(p), Val::Dec(q)) => Ok(Val::from_dec(kernel::mul(*p, *q)?)),
        (Val::Real64(p), Val::Real64(q)) => Ok(Val::Real64(p * q)),
        _ => Err(RtErr::new("E9990", "Hadamard de matrices no decimales")),
    })
}

/// `exact_checked<P,F>(e)` (RFC-0002 §2.6/M4): finito + cabe en Decimal<P,F>
/// a la escala F con UN redondeo half_even. Espejo exacto de `aba_exact_checked`.
fn exact_checked(v: f64, p: u8, f: u8) -> Result<Val, RtErr> {
    if !v.is_finite() {
        return Ok(Val::ResErr("E0702".into()));
    }
    let mut scale = 1.0f64;
    let mut k = f as i32;
    while k > 0 {
        scale *= 10.0;
        k -= 1;
    }
    let d = v * scale;
    let t = d.trunc();
    let fr = (d - t).abs();
    let mut m = t;
    if fr > 0.5 || (fr == 0.5 && t.rem_euclid(2.0).abs() != 0.0) {
        m += if d > 0.0 { 1.0 } else { -1.0 };
    }
    let max = abaco_domain::interval::pow10(p as u32).unwrap_or(i128::MAX);
    let mi: i128 = if m.abs() < max as f64 { m as i128 } else {
        return Ok(Val::ResErr("E0702".into()));
    };
    Ok(Val::ResOk(Rc::new(Val::Dec(DVal { m: mi, s: f }))))
}

fn arith_mul(a: &Val, b: &Val, at: &str) -> Result<Val, RtErr> {
    match (a, b) {
        (Val::Real64(x), Val::Real64(y)) => Ok(Val::Real64(x * y)),
        (Val::Real32(x), Val::Real32(y)) => Ok(Val::Real32(x * y)),
        (Val::Mat { rows, cols, data }, Val::Mat { .. })
            if matches!(data.first(), Some(Val::Real64(_))) =>
        {
            // matmul flotante: mismo orden de reducción ascendente que el C.
            let (rb, cb, db) = b.as_mat(at)?;
            if *cols != rb {
                return Err(RtErr::new("E0401", format!("matmul: cols(A)={} ≠ rows(B)={}", cols, rb)));
            }
            let mut out = vec![Val::Real64(0.0); (*rows * cb) as usize];
            for i in 0..*rows {
                for j in 0..cb {
                    let mut acc = 0.0f64;
                    for k in 0..*cols {
                        let x = match &data[(i * cols + k) as usize] {
                            Val::Real64(v) => *v,
                            _ => return Err(RtErr::new("E9990", "matmul flotante con celda no flotante")),
                        };
                        let y = match &db[(k * cb + j) as usize] {
                            Val::Real64(v) => *v,
                            _ => return Err(RtErr::new("E9990", "matmul flotante con celda no flotante")),
                        };
                        acc += x * y;
                    }
                    out[(i * cb + j) as usize] = Val::Real64(acc);
                }
            }
            Ok(Val::mat(*rows, cb, out))
        }
        (Val::Int(_), Val::Dec(_)) | (Val::Dec(_), Val::Int(_)) => {
            let (a2, b2) = coerce_pair(a, b)
                .ok_or_else(|| RtErr::new("E9990", "mezcla Int/Dec no coercible"))?;
            arith_mul(&a2, &b2, at)
        }
        (Val::Dec(x), Val::Dec(y)) => Ok(Val::from_dec(kernel::mul(*x, *y)?)),
        (Val::Mat { rows, cols, data }, Val::Mat { .. }) => {
            let (rb, cb, db) = b.as_mat(at)?;
            if *cols != rb {
                return Err(RtErr::new(
                    "E0401",
                    format!("matmul: cols(A)={} ≠ rows(B)={}", cols, rb),
                ));
            }
            let mut out = vec![Val::dec(0, 0); (*rows * cb) as usize];
            for i in 0..*rows {
                for j in 0..cb {
                    let mut acc: Option<DVal> = None;
                    for k in 0..*cols {
                        let x = data[(i * cols + k) as usize].as_dec("matmul")?;
                        let y = db[(k * cb + j) as usize].as_dec("matmul")?;
                        let p = kernel::mul(x, y)?;
                        acc = Some(match acc {
                            None => p,
                            Some(prev) => kernel::add(prev, p)?,
                        });
                    }
                    out[(i * cb + j) as usize] = Val::from_dec(
                        acc.ok_or_else(|| RtErr::new("E9990", "matmul con dimensión interna 0"))?,
                    );
                }
            }
            Ok(Val::mat(*rows, cb, out))
        }
        _ => Err(RtErr::new("E9990", format!("producto entre tipos incompatibles en {}", at))),
    }
}

// ─── M30 — I/O de datos estructurada ─────────────────────────────────────────

/// Parser EXACTO de una celda CSV: `[+|-] dígitos [. dígitos]` — SIN
/// exponente (el dato externo jamás viaja en flotante). Devuelve la mantisa
/// ALINEADA a la escala destino; E0802 si la celda no es un decimal o
/// excede el presupuesto Decimal<D, F>. Espejo de aba_leer_csv del backend C.
pub fn parse_celda(celda: &str, digits: u8, scale: u8) -> Result<i128, RtErr> {
    let mal = |why: String| RtErr::new("E0802", why);
    let t = celda.trim();
    if t.is_empty() {
        return Err(mal("celda vacía".into()));
    }
    let bytes: Vec<char> = t.chars().collect();
    let mut i = 0usize;
    let mut neg = false;
    if bytes[i] == '+' || bytes[i] == '-' {
        neg = bytes[i] == '-';
        i += 1;
    }
    let mut m: i128 = 0;
    let mut sc: u32 = 0;
    let mut seen_dot = false;
    let mut any = false;
    while i < bytes.len() {
        let c = bytes[i];
        if c == '.' && !seen_dot {
            seen_dot = true;
            i += 1;
            continue;
        }
        if !c.is_ascii_digit() {
            return Err(mal(format!("celda no es un decimal exacto: {:?}", celda)));
        }
        m = m * 10 + (c as u8 - b'0') as i128;
        if seen_dot {
            sc += 1;
        }
        any = true;
        i += 1;
    }
    if !any {
        return Err(mal("celda sin dígitos".into()));
    }
    if sc > scale as u32 {
        return Err(mal(format!(
            "la escala de la celda excede la declarada: {:?}",
            celda
        )));
    }
    while sc < scale as u32 {
        m *= 10;
        sc += 1;
    }
    if neg {
        m = -m;
    }
    // el presupuesto es de dígitos TOTALES: |mantisa a escala F| ≤ 10^D − 1
    // (Decimal<8, 3> → máx 99999.999 = mantisa 99999999)
    let max_m = 10i128.pow(digits as u32) - 1;
    if m > max_m || m < -max_m {
        return Err(mal(format!(
            "la celda excede el presupuesto Decimal<{}, {}>: {:?}",
            digits, scale, celda
        )));
    }
    Ok(m)
}

/// Lee un CSV (filas por `\n`, celdas por coma) y produce la matriz exacta.
/// El archivo externo NO es confiable: dims que no cuadran o celdas fuera
/// de presupuesto → E0802 (datos externos incompatibles).
pub fn leer_csv(path: &str, rows: i64, cols: i64, digits: u8, scale: u8) -> Result<Val, RtErr> {
    let mal = |why: String| RtErr::new("E0802", why);
    let text = std::fs::read_to_string(path)
        .map_err(|e| mal(format!("archivo ausente o ilegible: {} ({})", path, e)))?;
    let lines: Vec<&str> = text.split('\n').collect();
    // descartar SOLO las líneas vacías del final (el terminador \n)
    let mut n = lines.len();
    while n > 0 && lines[n - 1].trim().is_empty() {
        n -= 1;
    }
    if n as i64 != rows {
        return Err(mal(format!(
            "el archivo tiene {} filas, se declararon {}",
            n, rows
        )));
    }
    let mut data = Vec::with_capacity((rows * cols) as usize);
    for (r, line) in lines[..n].iter().enumerate() {
        let line = line.strip_suffix('\r').unwrap_or(line);
        let cells: Vec<&str> = line.split(',').collect();
        if cells.len() as i64 != cols {
            return Err(mal(format!(
                "la fila {} tiene {} celdas, se declararon {}",
                r + 1,
                cells.len(),
                cols
            )));
        }
        for cell in cells {
            let m = parse_celda(cell, digits, scale)?;
            data.push(Val::dec(m, scale));
        }
    }
    Ok(Val::mat(rows, cols, data))
}
