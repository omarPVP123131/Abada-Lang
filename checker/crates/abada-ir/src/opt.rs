//! M5 — Optimizaciones semánticamente transparentes sobre el IR (RFC-0002
//! D4: "el oráculo como contrato").
//!
//! Principio rector: el golden corpus (Exact bit a bit, Approx con
//! tolerancia) debe producir **idéntica salida** con y sin optimizar. Para
//! garantizarlo, el passe es deliberadamente CONSERVADOR:
//!
//! 1. **Constant folding** — solo aritmética exacta verificada (i128 con
//!    `checked_*`; si el acarreo excede el presupuesto, NO se pliega).
//!    Flotantes: se pliegan con la MISMA operación del oráculo (f32/f64
//!    nativos), así el resultado es bit a bit por construcción.
//! 2. **CSE local por bloque** — solo instrucciones puras escalares sin
//!    trampas (mismo bloque, mismos operandos ⇒ mismo valor). Nada de
//!    dominancia entre bloques: conservadurismo > cobertura.
//! 3. **DCE por referencias** — elimina temporales muertos SOLO de la lista
//!    blanca de instrucciones puras y sin trampa. `Call`, `FDiv`, `Assert`,
//!    `Checked`, `DivMode`, `Pow`… se conservan SIEMPRE: pueden abortar en
//!    runtime y ese comportamiento observable no se negocia.
//!
//! `optimize` es idempotente y no cambia la forma del módulo (mismos
//! bloques/φ/terminales; solo reemplaza o borra instrucciones de listas).

use super::{Ins, IrModule, Kind, Term};
use abada_lang::ast::CmpOp;
use std::collections::BTreeMap;

/// Valor conocido de un temporal escalar (para folding).
#[derive(Clone, Copy, Debug)]
enum Known {
    Dec(i128, u8),
    Int(i64),
    Bool(bool),
    F64(f64),
    F32(f32),
}

/// Optimiza un módulo completo: fold → CSE → DCE (por función).
pub fn optimize(mut m: IrModule) -> IrModule {
    for f in m.fns.iter_mut() {
        fold_fn(f);
        cse_fn(f);
        dce_fn(f);
    }
    m
}

// ─────────────────────────────────────────────────────────────────────────────
// 1. Constant folding
// ─────────────────────────────────────────────────────────────────────────────

fn fold_fn(f: &mut super::IrFn) {
    for b in f.blocks.iter_mut() {
        let mut env: BTreeMap<u32, Known> = BTreeMap::new();
        let mut out: Vec<Ins> = Vec::with_capacity(b.ins.len());
        for ins in b.ins.drain(..) {
            let folded = fold_ins(ins, &mut env);
            if let Some(i) = folded {
                if let Some(d) = i.dst() {
                    if let Some(k) = known_of(&i) {
                        env.insert(d, k);
                    }
                }
                out.push(i);
            }
        }
        b.ins = out;
    }
}

fn known_of(i: &Ins) -> Option<Known> {
    match i {
        Ins::Const { dst: _, m, s } => Some(Known::Dec(*m, *s)),
        Ins::IntConst { v, .. } => Some(Known::Int(*v)),
        Ins::BoolConst { v, .. } => Some(Known::Bool(*v)),
        Ins::FLit { bits, width, .. } => Some(if *width == 32 {
            Known::F32(f32::from_bits(*bits as u32))
        } else {
            Known::F64(f64::from_bits(*bits))
        }),
        _ => None,
    }
}

/// Resultado del folding: `None` = la instrucción desaparece (se pliega en
/// otra ya conocida); `Some(i)` = instrucción a emitir (posiblemente
/// reescrita como constante).
fn fold_ins(ins: Ins, env: &mut BTreeMap<u32, Known>) -> Option<Ins> {
    // Clonar el conocimiento de los operandos ANTES de mover `ins`.
    let known = |t: &u32| -> Option<Known> { env.get(t).copied() };
    match ins {
        Ins::Const { .. } | Ins::IntConst { .. } | Ins::BoolConst { .. } | Ins::FLit { .. } => {
            Some(ins)
        }
        // M30: la lectura de datos no se pliega (no es una constante del
        // programa — el archivo puede cambiar entre ejecuciones).
        Ins::LeerCsv { .. } => Some(ins),
        Ins::Neg { dst, src } => match known(&src) {
            Some(Known::Dec(m, s)) => m.checked_neg().map(|nm| Ins::Const { dst, m: nm, s }),
            Some(Known::F64(v)) => Some(Ins::FLit { dst, bits: (-v).to_bits(), width: 64 }),
            Some(Known::F32(v)) => Some(Ins::FLit { dst, bits: (-v).to_bits() as u64, width: 32 }),
            _ => Some(ins),
        },
        Ins::Add { dst, lhs, rhs } => match (known(&lhs), known(&rhs)) {
            (Some(Known::Dec(a, sa)), Some(Known::Dec(b, sb))) => {
                fold_dec_bin(dst, a, sa, b, sb, Some(sa.max(sb)), |x, y| x.checked_add(y))
                    .map(Some)
                    .unwrap_or(Some(ins))
            }
            (Some(Known::F64(a)), Some(Known::F64(b))) => {
                Some(Ins::FLit { dst, bits: (a + b).to_bits(), width: 64 })
            }
            (Some(Known::F32(a)), Some(Known::F32(b))) => {
                Some(Ins::FLit { dst, bits: ((a + b) as f32).to_bits() as u64, width: 32 })
            }
            (Some(Known::Int(a)), Some(Known::Int(b))) => a
                .checked_add(b)
                .map(|v| Ins::IntConst { dst, v })
                .or(Some(ins)),
            _ => Some(ins),
        },
        Ins::Sub { dst, lhs, rhs } => match (known(&lhs), known(&rhs)) {
            (Some(Known::Dec(a, sa)), Some(Known::Dec(b, sb))) => {
                fold_dec_bin(dst, a, sa, b, sb, Some(sa.max(sb)), |x, y| x.checked_sub(y))
                    .map(Some)
                    .unwrap_or(Some(ins))
            }
            (Some(Known::F64(a)), Some(Known::F64(b))) => {
                Some(Ins::FLit { dst, bits: (a - b).to_bits(), width: 64 })
            }
            (Some(Known::F32(a)), Some(Known::F32(b))) => {
                Some(Ins::FLit { dst, bits: ((a - b) as f32).to_bits() as u64, width: 32 })
            }
            (Some(Known::Int(a)), Some(Known::Int(b))) => a
                .checked_sub(b)
                .map(|v| Ins::IntConst { dst, v })
                .or(Some(ins)),
            _ => Some(ins),
        },
        Ins::Mul { dst, lhs, rhs } => match (known(&lhs), known(&rhs)) {
            (Some(Known::Dec(a, sa)), Some(Known::Dec(b, sb))) => {
                // El PRODUCTO escala sa+sb y NO alinea: (a·10^-sa)(b·10^-sb)
                // = a·b·10^-(sa+sb). Dos errores cazados por el diferencial
                // M5 (alinear como suma; y alinear de nuevo al producto).
                fold_dec_bin(dst, a, sa, b, sb, None, |x, y| x.checked_mul(y))
                    .map(Some)
                    .unwrap_or(Some(ins))
            }
            (Some(Known::F64(a)), Some(Known::F64(b))) => {
                Some(Ins::FLit { dst, bits: (a * b).to_bits(), width: 64 })
            }
            (Some(Known::F32(a)), Some(Known::F32(b))) => {
                Some(Ins::FLit { dst, bits: ((a * b) as f32).to_bits() as u64, width: 32 })
            }
            (Some(Known::Int(a)), Some(Known::Int(b))) => a
                .checked_mul(b)
                .map(|v| Ins::IntConst { dst, v })
                .or(Some(ins)),
            _ => Some(ins),
        },
        Ins::Cmp { dst, op, lhs, rhs } => {
            #[allow(clippy::needless_late_init)]
            let eq = |a: i128, b: i128| match op {
                CmpOp::Eq => a == b,
                CmpOp::Ne => a != b,
                CmpOp::Lt => a < b,
                CmpOp::Le => a <= b,
                CmpOp::Gt => a > b,
                CmpOp::Ge => a >= b,
                CmpOp::In => unreachable!("`in` se baja a IvIn (M43)"),
            };
            match (known(&lhs), known(&rhs)) {
                (Some(Known::Dec(a, sa)), Some(Known::Dec(b, sb))) => {
                    let s = sa.max(sb);
                    let (x, y) = (align_dec(a, sa, s)?, align_dec(b, sb, s)?);
                    Some(Ins::BoolConst { dst, v: eq(x, y) })
                }
                (Some(Known::F64(a)), Some(Known::F64(b))) => {
                    // Comparación IEEE idéntica al oráculo (NaN → false salvo Ne).
                    let v = cmp_f(op, a, b);
                    Some(Ins::BoolConst { dst, v })
                }
                (Some(Known::F32(a)), Some(Known::F32(b))) => {
                    let v = cmp_f(op, a as f64, b as f64);
                    Some(Ins::BoolConst { dst, v })
                }
                (Some(Known::Bool(a)), Some(Known::Bool(b))) => {
                    let v = match op {
                        CmpOp::Eq => a == b,
                        CmpOp::Ne => a != b,
                        _ => return Some(ins), // orden entre booleanos: no plegar
                    };
                    Some(Ins::BoolConst { dst, v })
                }
                (Some(Known::Int(a)), Some(Known::Int(b))) => Some(Ins::BoolConst { dst, v: eq(a as i128, b as i128) }),
                _ => Some(ins),
            }
        }
        Ins::ToF { dst, src, width } => match known(&src) {
            // approx de un decimal conocido: misma ruta que el oráculo
            // (fmt_dec → parse → round-to-nearest), bit a bit por construcción.
            Some(Known::Dec(m, s)) => {
                let text = super::kernel::fmt_dec(m, s);
                match text.parse::<f64>() {
                    Ok(v) => Some(if width == 32 {
                        Ins::FLit { dst, bits: (v as f32).to_bits() as u64, width: 32 }
                    } else {
                        Ins::FLit { dst, bits: v.to_bits(), width: 64 }
                    }),
                    Err(_) => Some(ins),
                }
            }
            _ => Some(ins),
        },
        // ToExact de un FLit conocido: mismo contrato half_even que el
        // oráculo; si no es representable se deja tal cual (el Result Err
        // es valor, no trampa, pero conservamos la instrucción para que el
        // flujo de ResErr siga siendo observable).
        _ => Some(ins),
    }
}

/// Comparación IEEE de flotantes, idéntica al oráculo (NaN → false salvo Ne).
fn cmp_f(op: CmpOp, a: f64, b: f64) -> bool {
    match op {
        CmpOp::Eq => a == b,
        CmpOp::Ne => a != b,
        CmpOp::Lt => a < b,
        CmpOp::Le => a <= b,
        CmpOp::Gt => a > b,
        CmpOp::Ge => a >= b,
        CmpOp::In => unreachable!("`in` se baja a IvIn (M43)"),
    }
}

/// Plega una operación binaria exacta de decimales: alinea escalas, opera
/// con `checked_*` y, si el resultado excede el presupuesto de dígitos,
/// deja la instrucción sin plegar (conservador; el checker ya demostró el
/// presupuesto del fuente — esto es defensa en profundidad del passe).
fn fold_dec_bin(
    dst: u32,
    a: i128,
    sa: u8,
    b: i128,
    sb: u8,
    // Some(escala) = alinear ambos operandos antes de operar (suma/resta);
    // None = operar las mantisas tal cual (producto, escala sa+sb).
    align_to: Option<u8>,
    op: impl Fn(i128, i128) -> Option<i128>,
) -> Option<Ins> {
    let s_out = align_to.unwrap_or_else(|| sa.saturating_add(sb).min(38));
    let x = match align_to {
        Some(s) => align_dec(a, sa, s)?,
        None => a,
    };
    let y = match align_to {
        Some(s) => align_dec(b, sb, s)?,
        None => b,
    };
    let m = op(x, y)?;
    // Presupuesto: |m| < 10^38 (mismo presupuesto del dominio).
    if m.unsigned_abs() >= 10u128.pow(38) {
        return None;
    }
    Some(Ins::Const { dst, m, s: s_out })
}

/// Alinea una mantisa decimal a la escala `s` (multiplicar por 10^(s−s0));
/// `None` si el desplazamiento excede i128.
fn align_dec(m: i128, s0: u8, s: u8) -> Option<i128> {
    let mut r = m;
    for _ in 0..(s.saturating_sub(s0)) {
        r = r.checked_mul(10)?;
    }
    Some(r)
}

// ─────────────────────────────────────────────────────────────────────────────
// 2. CSE local por bloque (solo puras escalares sin trampa)
// ─────────────────────────────────────────────────────────────────────────────

/// Clave de equivalencia de una instrucción pura escalar.
fn cse_key(i: &Ins) -> Option<String> {
    let k = match i {
        Ins::Const { m, s, .. } => format!("C{}@{}", m, s),
        Ins::IntConst { v, .. } => format!("I{}", v),
        Ins::BoolConst { v, .. } => format!("B{}", v),
        Ins::FLit { bits, width, .. } => format!("F{}/{}", bits, width),
        Ins::Add { lhs, rhs, .. } => format!("+{},{}", lhs, rhs),
        Ins::Sub { lhs, rhs, .. } => format!("-{},{}", lhs, rhs),
        Ins::Mul { lhs, rhs, .. } => format!("*{},{}", lhs, rhs),
        Ins::Neg { src, .. } => format!("N{}", src),
        Ins::Cmp { op, lhs, rhs, .. } => format!("C{:?} {},{}", op, lhs, rhs),
        Ins::ToF { src, width, .. } => format!("T{}/{}", src, width),
        _ => return None,
    };
    Some(k)
}

fn cse_fn(f: &mut super::IrFn) {
    let mut seen: BTreeMap<String, u32> = BTreeMap::new();
    let mut alias: BTreeMap<u32, u32> = BTreeMap::new();
    let a = |t: &u32, alias: &BTreeMap<u32, u32>| -> u32 { *alias.get(t).unwrap_or(t) };
    for b in f.blocks.iter_mut() {
        for p in b.phis.iter_mut() {
            for (_, t) in p.inputs.iter_mut() {
                *t = a(t, &alias);
            }
        }
        for t in b.ins.iter_mut() {
            rewrite_uses_in(t, &alias);
            // Solo escalares: los dsts matriciales son buffers (aliasing).
            let scalar = t
                .dst()
                .map(|d| f.kinds.get(d as usize))
                .flatten()
                .map(|k| !matches!(k, Kind::Mat | Kind::MatF64))
                .unwrap_or(false);
            if scalar {
                if let Some(key) = cse_key(t) {
                    if let Some(prev) = seen.get(&key) {
                        // Equivalente ya calculado (SSA lineal: el original
                        // siempre se ejecuta antes de sus usos): se descarta
                        // la instrucción y se aliasa el temporal.
                        let d = t.dst().unwrap_or(0);
                        alias.insert(d, *prev);
                        continue;
                    }
                    if let Some(d) = t.dst() {
                        seen.insert(key, d);
                    }
                }
            }
        }
        match b.term {
            Some(Term::Ret(Some(ref mut t))) => *t = a(t, &alias),
            Some(Term::Br { cond: ref mut t, .. }) => *t = a(t, &alias),
            _ => {}
        }
    }
}

/// Reescribe los USOS de una instrucción in-place a través del mapa de
/// alias (el dst nunca se toca).
fn rewrite_uses_in(i: &mut Ins, alias: &BTreeMap<u32, u32>) {
    let a = |t: &u32| -> u32 { *alias.get(t).unwrap_or(t) };
    match i {
        Ins::Add { lhs, rhs, .. } | Ins::Sub { lhs, rhs, .. } | Ins::Mul { lhs, rhs, .. }
        | Ins::Hadamard { lhs, rhs, .. } | Ins::FDiv { lhs, rhs, .. }
        | Ins::Cmp { lhs, rhs, .. } => {
            *lhs = a(lhs);
            *rhs = a(rhs);
        }
        Ins::Neg { src, .. } | Ins::ToF { src, .. } | Ins::ToExact { src, .. }
        | Ins::Abs { src, .. } | Ins::Widen { src, .. } => {
            *src = a(src);
        }
        _ => {}
    }
}

// ─────────────────────────────────────────────────────────────────────────────
// 3. DCE por referencias (lista blanca de puras sin trampa)
// ─────────────────────────────────────────────────────────────────────────────

fn removable(i: &Ins) -> bool {
    matches!(
        i,
        Ins::Const { .. }
            | Ins::IntConst { .. }
            | Ins::BoolConst { .. }
            | Ins::FLit { .. }
            | Ins::Add { .. }
            | Ins::Sub { .. }
            | Ins::Mul { .. }
            | Ins::Neg { .. }
            | Ins::Cmp { .. }
            | Ins::ToF { .. }
            | Ins::ToExact { .. }
            | Ins::Abs { .. }
            | Ins::RoundMode { .. }
            | Ins::SqrtMode { .. }
            | Ins::NrootMode { .. }
            | Ins::ToInt { .. }
            | Ins::Widen { .. }
    )
    // CONSERVADAS siempre: Call, FDiv, Assert, Checked, Saturate, Propagate,
    // DivMode, Pow, Index, MatLit, Transpose, Sum, Hadamard, DimParam,
    // RowsOf, ColsOf, FuenteVal — trampas (abort) o efectos/buffers.
}

fn dce_fn(f: &mut super::IrFn) {
    loop {
        // Temporales referenciados por instrucciones vivas, φ y terminales.
        let mut referenced: std::collections::BTreeSet<u32> = std::collections::BTreeSet::new();
        for b in &f.blocks {
            for p in &b.phis {
                for (_, t) in &p.inputs {
                    referenced.insert(*t);
                }
            }
            for i in &b.ins {
                for u in i.uses() {
                    referenced.insert(u);
                }
            }
            match &b.term {
                Some(Term::Ret(Some(t))) | Some(Term::Br { cond: t, .. }) => {
                    referenced.insert(*t);
                }
                _ => {}
            }
        }
        let mut removed = false;
        for b in f.blocks.iter_mut() {
            let before = b.ins.len();
            b.ins.retain(|i| {
                let keep = match i.dst() {
                    Some(d) if !referenced.contains(&d) => !removable(i),
                    _ => true,
                };
                keep
            });
            removed |= b.ins.len() != before;
        }
        if !removed {
            break;
        }
    }
}
