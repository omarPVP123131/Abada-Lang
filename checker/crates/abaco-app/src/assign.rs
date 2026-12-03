//! Regla de asignación §3.7 (RFC-0002) y aserciones de anotación (R10).
//!
//! Orden normativo de verificación de una asignación/retorno/argumento:
//! 1. Unidades idénticas (o literal sin sufijo que adopta — P3) → E0301.
//! 2. Mismo universo (M0: solo `Exact`) → E0701 (reservado).
//! 3. Escala: `F_e ≤ F_t`; si `F_e > F_t` se exige `'round` → E0203;
//!    si el estrechamiento ya está dentro de `checked` en orden inverso → E0204.
//! 4. Rango: intervalo inferido ⊆ rango del destino; si no → E0501, salvo
//!    que `checked`/`saturate`/`assume` lo envuelva (entonces es `Result`).

use abaco_domain::diag::{DiagCode, Diagnostic};
use abaco_domain::dims::DimExpr;
use abaco_domain::interval::Interval;

use std::collections::BTreeMap;

use super::env::ResolvedType;
use super::infer::{fmt_val, unify_dim, FSig, ValSig};

/// Resultado de una asignación verificada.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AssignOutcome {
    /// Entra directo (puede registrar widening exacto en el manifiesto).
    Direct,
    /// El estrechamiento de rango queda convertido en `Result` por `checked`.
    NarrowedChecked,
    /// Había `checked` pero el intervalo ya cabía: se auto-descarga (§4.4).
    AutoDescargada,
    /// `saturate`: el runtime recorta al rango del destino — cabe por
    /// construcción; queda registrado en el manifiesto como advertencia.
    Saturated,
}

/// Estrategia que envuelve a la expresión asignada (RFC-0002 §3.7/R7):
/// determina cómo se trata el estrechamiento de rango.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Wrap {
    /// Sin estrategia: el intervalo debe caber demostrado (E0501 si no).
    None,
    /// `checked(...)`: el fallo se convierte en `Result`.
    Checked,
    /// `saturate(...)`: el runtime recorta; el checker lo acepta con advertencia.
    Saturate,
    /// `assume(...)`: obligación de PRUEBA declarada por el programador (R7);
    /// el compilador acepta y el manifiesto registra la obligación.
    Assume,
}

/// M12 (O-5): un literal de cadena solo se asigna a `CStr`.
pub fn assignable_str(t: &ResolvedType) -> Result<(), Diagnostic> {
    match t {
        ResolvedType::CStr => Ok(()),
        other => Err(Diagnostic::new(
            DiagCode::E0301,
            format!(
                "el literal de cadena solo asigna a CStr; el destino es {}",
                other.show()
            ),
        )),
    }
}

/// Verifica que `v` es asignable al destino `t` bajo la regla §3.7.
/// `wrap` indica la estrategia que envuelve a la expresión.
pub fn assignable_val(v: &ValSig, t: &ResolvedType, wrap: Wrap) -> Result<AssignOutcome, Diagnostic> {
    match t {
        // M43/M47: un ESCALAR no se asigna a `intervalo` — el intervalo es
        // un valor de primera clase (literal a..b o resultado intervalo); el
        // contrato de unidades de la anotación se verifica en la rama
        // Sig::Iv del llamador (check_call_arg / retorno / let anotado).
        ResolvedType::Iv { .. } => Err(Diagnostic::new(
            DiagCode::E9990,
            "un escalar no se asigna a `intervalo`: usa un literal a..b o un valor de tipo intervalo",
        )),
        ResolvedType::CStr => Err(Diagnostic::new(
            DiagCode::E0301,
            "un valor exacto no se asigna a CStr: la cadena de frontera solo recibe literales \"...\"",
        )),
        // M50: el byte es indivisible — un numérico no se asigna a Char
        // (la conversión es el puente EXPLÍCITO `char(n)`).
        ResolvedType::Char => Err(Diagnostic::new(
            DiagCode::E0301,
            "un valor numérico no se asigna a Char: usa `char(n)` para convertir un código 0..255 al byte",
        )),
        ResolvedType::Dec(info) => {
            // 1. Unidades (E0301). Los literales sin sufijo adoptan (flex).
            if !v.flex_unit && v.num.unit != info.ty.unit {
                return Err(Diagnostic::new(
                    DiagCode::E0301,
                    format!(
                        "los vectores de unidades no coinciden: {} ≠ {}",
                        v.num.unit, info.ty.unit
                    ),
                )
                .note(format!("inferido: [{}]", v.num.unit))
                .note(format!("destino:  [{}]", info.ty.unit))
                .help("corrige la unidad del tipo o del sufijo del literal"));
            }
            // 3. Escala (E0203 / E0204 — orden normativo: 'round ANTES de checked).
            if v.num.scale > info.ty.scale {
                return Err(if matches!(wrap, Wrap::Checked | Wrap::Saturate) {
                    Diagnostic::new(
                        DiagCode::E0204,
                        format!(
                            "checked aplicado sobre escala {} > {}: el redondeo debe ir ANTES",
                            v.num.scale, info.ty.scale
                        ),
                    )
                    .help(format!("escribe checked(x'round({}, modo))", info.ty.scale))
                } else {
                    Diagnostic::new(
                        DiagCode::E0203,
                        format!(
                            "escala inferida {} > escala destino {}: estrechamiento implícito prohibido",
                            v.num.scale, info.ty.scale
                        ),
                    )
                    .note(format!(
                        "inferido: Decimal<{}, {}> — destino: Decimal<{}, {}>",
                        v.num.digits, v.num.scale, info.ty.digits, info.ty.scale
                    ))
                    .help(format!("envuelve con (expr)'round({}, modo)", info.ty.scale))
                });
            }
            // 4. Rango (E0501).
            let rng = info
                .range
                .unwrap_or_else(|| abaco_domain::decimal::Num::representable_of(info.ty.digits, info.ty.scale));
            if !rng.contains(v.num.interval) {
                match wrap {
                    Wrap::Checked => return Ok(AssignOutcome::NarrowedChecked),
                    Wrap::Saturate => return Ok(AssignOutcome::Saturated),
                    Wrap::Assume => return Ok(AssignOutcome::Direct),
                    Wrap::None => {}
                }
                return Err(Diagnostic::new(
                    DiagCode::E0501,
                    "el intervalo inferido no cabe en el rango del destino",
                )
                .note(format!(
                    "inferido: [{} .. {}] (Decimal<{}, {}>)",
                    fmt_val(v.num.interval.lo, v.num.scale),
                    fmt_val(v.num.interval.hi, v.num.scale),
                    v.num.digits,
                    v.num.scale
                ))
                .note(format!(
                    "rango destino: [{} .. {}] (Decimal<{}, {}>)",
                    fmt_val(rng.lo, info.ty.scale),
                    fmt_val(rng.hi, info.ty.scale),
                    info.ty.digits,
                    info.ty.scale
                ))
                .help("aplica checked(...), saturate(...) o assume(...) de forma explícita (R2)"));
            }
            if matches!(wrap, Wrap::Checked | Wrap::Saturate | Wrap::Assume) && rng.contains(v.num.interval) {
                // La estrategia estaba pero no hacía falta: auto-descarga (§4.4).
                Ok(AssignOutcome::AutoDescargada)
            } else {
                Ok(AssignOutcome::Direct)
            }
        }
        ResolvedType::FReal { width, unit } => {
            // Universo Approx (§2.6): unidades verificadas; SIN intervalos ni
            // escala (la pérdida es inherente y explícita por el universo).
            if !v.flex_unit && v.num.unit != *unit {
                return Err(Diagnostic::new(
                    DiagCode::E0301,
                    format!("los vectores de unidades no coinciden: {} ≠ {}", v.num.unit, unit),
                )
                .with_context("asignación Approx"));
            }
            let _ = width;
            Ok(AssignOutcome::Direct)
        }
        ResolvedType::Mat { rows, cols, elem } => {
            let (vr, vc) = v
                .dims
                .clone()
                .ok_or_else(|| Diagnostic::new(DiagCode::E0401, "se esperaba una matriz"))?;
            if vr != *rows || vc != *cols {
                return Err(Diagnostic::new(
                    DiagCode::E0401,
                    format!("dimensiones {} ≠ {}", vr, rows),
                )
                .note(format!("inferido: Matrix<{}, _>", vr))
                .note(format!("destino: Matrix<{}, _>", rows))
                .help("revisa el orden de los operandos en la multiplicación"));
            }
            let ev = ValSig { dims: None, num: v.num.clone(), flex_unit: v.flex_unit };
            assignable_val(&ev, elem, wrap)
        }
        ResolvedType::Res(_) => Err(Diagnostic::new(
            DiagCode::E9990,
            "Result se maneja en return/case, no como destino directo",
        )),
        ResolvedType::Fuente(_) | ResolvedType::Boolean => Err(Diagnostic::new(
            DiagCode::E9990,
            "destino no soportado en la regla de asignación M0",
        )),
    }
}

/// R10: la anotación de `let` es una **aserción verificada** contra la
/// inferencia. Cualquier divergencia (dígitos, escala, unidad, rango) es E0205.
pub fn assert_annotation(v: &ValSig, t: &ResolvedType) -> Result<(), Diagnostic> {
    match t {
        ResolvedType::Dec(info) => {
            if v.flex_unit {
                // Literal sin sufijo con anotación: se verifica ajuste exacto.
                assignable_val(v, t, Wrap::None)
                    .map(|_| ())
                    .map_err(|d| {
                        Diagnostic::new(DiagCode::E0205, format!("el literal no ajusta a la anotación: {}", d.detail))
                            .with_context(d.context.clone())
                    })
            } else {
                let rng = info.range.unwrap_or_else(|| {
                    abaco_domain::decimal::Num::representable_of(info.ty.digits, info.ty.scale)
                });
                let ok = v.num.scale == info.ty.scale
                    && v.num.digits == info.ty.digits
                    && v.num.unit == info.ty.unit
                    && rng.contains(v.num.interval);
                if ok {
                    Ok(())
                } else {
                    Err(Diagnostic::new(
                        DiagCode::E0205,
                        "la anotación difiere de la inferencia (R10: lo que el compilador sabe no se reescribe)",
                    )
                    .note(format!(
                        "inferido:  Decimal<{}, {}>[{}]",
                        v.num.digits, v.num.scale, v.num.unit
                    ))
                    .note(format!(
                        "anotado:   Decimal<{}, {}>[{}]",
                        info.ty.digits, info.ty.scale, info.ty.unit
                    ))
                    .help("borra la anotación (inferencia) o corrígela a lo que la operación produce exactamente"))
                }
            }
        }
        ResolvedType::Mat { rows, cols, elem } => {
            let (vr, vc) = v
                .dims
                .clone()
                .ok_or_else(|| Diagnostic::new(DiagCode::E0205, "la anotación espera matriz pero la inferencia no"))?;
            if vr != *rows || vc != *cols {
                return Err(Diagnostic::new(
                    DiagCode::E0205,
                    format!("anotación de dims {} ≠ inferidas {}", vr, rows),
                ));
            }
            let ev = ValSig { dims: None, num: v.num.clone(), flex_unit: v.flex_unit };
            assert_annotation(&ev, elem)
        }
        // M12 (O-5): un valor calculado JAMÁS se vuelve CStr — el literal
        // de cadena es la única fuente (los Sig::Str no llegan aquí: el
        // brazo del literal los atiende antes con assignable_str).
        ResolvedType::CStr => Err(Diagnostic::new(
            DiagCode::E0301,
            "un valor calculado no puede volverse CStr: el literal de cadena es la única fuente",
        )),
        _ => Err(Diagnostic::new(
            DiagCode::E9990,
            "aserción de anotación sobre tipo no soportado en M0",
        )),
    }
}

/// Verifica que un valor del universo Approx (FSig, RFC-0002 §2.6) es
/// asignable al destino `t`: unidades y dims verificadas igual que Exact,
/// SIN intervalos ni escala (la pérdida es inherente); el ancho (f32/f64)
/// NO se mezcla (E0701) y el universo tampoco (E0701).
pub fn assignable_fval(
    v: &FSig,
    t: &ResolvedType,
    bindings: &mut BTreeMap<String, i64>,
) -> Result<AssignOutcome, Diagnostic> {
    match t {
        ResolvedType::FReal { width, unit } => {
            if !v.flex && v.unit != *unit {
                return Err(Diagnostic::new(
                    DiagCode::E0301,
                    format!(
                        "los vectores de unidades no coinciden: {} ≠ {}",
                        v.unit, unit
                    ),
                ));
            }
            if v.width != *width {
                return Err(Diagnostic::new(
                    DiagCode::E0701,
                    format!(
                        "mezcla de anchos Approx f{} ↔ f{}: los literales llevan sufijo explícito y no hay coerción",
                        v.width, width
                    ),
                ));
            }
            Ok(AssignOutcome::Direct)
        }
        ResolvedType::Mat { rows, cols, elem } => {
            let (vr, vc) = v
                .dims
                .clone()
                .ok_or_else(|| Diagnostic::new(DiagCode::E0401, "se esperaba una matriz"))?;
            // M8: dims genéricas del destino (matrices flotantes) — liga
            // los params del destino desde las dims REALES del valor y
            // compara instanciado; el paso simbólico del mismo nombre
            // sigue funcionando (igualdad estructural). Si nada cuadra,
            // el error conserva el formato histórico.
            let (mut rs, mut cs) = (rows.clone(), cols.clone());
            if vr != *rows || vc != *cols {
                let mut try_b = bindings.clone();
                if unify_dim(rows, &vr, &mut try_b).is_ok()
                    && unify_dim(cols, &vc, &mut try_b).is_ok()
                {
                    let (r2, c2) = (rows.substitute(&try_b), cols.substitute(&try_b));
                    if vr == r2 && vc == c2 {
                        rs = r2;
                        cs = c2;
                        *bindings = try_b;
                    }
                }
            }
            if vr != rs || vc != cs {
                return Err(Diagnostic::new(
                    DiagCode::E0401,
                    format!("dimensiones {} ≠ {}", vr, rows),
                ));
            }
            match &**elem {
                ResolvedType::FReal { width, unit } => {
                    if !v.flex && v.unit != *unit {
                        return Err(Diagnostic::new(
                            DiagCode::E0301,
                            format!(
                                "los vectores de unidades no coinciden: {} ≠ {}",
                                v.unit, unit
                            ),
                        ));
                    }
                    if v.width != *width {
                        return Err(Diagnostic::new(
                            DiagCode::E0701,
                            format!(
                                "mezcla de anchos Approx f{} ↔ f{}: los literales llevan sufijo explícito y no hay coerción",
                                v.width, width
                            ),
                        ));
                    }
                    Ok(AssignOutcome::Direct)
                }
                _ => Err(Diagnostic::new(
                    DiagCode::E0701,
                    "mezcla implícita de universos Exact/Approx: convierte con approx(e) o exact_checked<P,F>(e)",
                )),
            }
        }
        _ => Err(Diagnostic::new(
            DiagCode::E0701,
            "mezcla implícita de universos Exact/Approx: convierte con approx(e) o exact_checked<P,F>(e)",
        )),
    }
}

/// Igualdad canónica de dimensiones para E0401 (helper público).
pub fn dims_equal(a: &DimExpr, b: &DimExpr) -> bool {
    a == b
}

/// Formatea un intervalo para diagnósticos.
pub fn fmt_interval(iv: Interval, scale: u8) -> String {
    format!("[{} .. {}]", fmt_val(iv.lo, scale), fmt_val(iv.hi, scale))
}
