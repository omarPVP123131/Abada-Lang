//! Inferencia de expresiones: combina las cuatro álgebras del dominio y
//! produce firmas (`Sig`) con intervalos demostrados (RFC-0002 §3–§5).
//!
//! Contrato: `infer` es total — devuelve `Ok(Sig)` o `Err(Diagnostic)` con
//! código E0xxx, contexto y sugerencia. Jamás hace `panic!`.

use std::collections::BTreeMap;

use abada_domain::decimal::{
    num_abs, num_add, num_div, num_mod, num_mul, num_nroot, num_pow, num_round, num_sqrt,
    num_square, num_sub, AlgebraErr, Num,
};
use abada_domain::diag::{DiagCode, Diagnostic};
use abada_domain::dims::DimExpr;
use abada_domain::interval::{needed_digits, Interval};
use abada_domain::units::UnitVector;
use abada_lang::ast::{AttrName, BinOp, CmpOp, Expr, ExprKind, ForBound, LitNum, UnitTerms};

use super::assign;
use super::check::{EnsuresModo, EnsuresVeredicto};
use super::env::{Env, ResolvedType};

/// M33 — `fmt_val` vive en el dominio (la usaba el lexer vía app:
/// fuga de capa expuesta por el refactor). Re-export por compatibilidad.
pub use abada_domain::decimal::fmt_val;

/// Firma numérica de un valor: dims matriciales opcionales + numérico + flexibilidad.
/// `flex_unit` marca literales sin sufijo: adoptan la unidad del contexto (P3).
#[derive(Clone, Debug)]
pub struct ValSig {
    pub dims: Option<(DimExpr, DimExpr)>,
    pub num: Num,
    pub flex_unit: bool,
}

/// Firma flotante (universo `Approx`, RFC-0002 §2.6): unidades y dims
/// verificadas igualmente; SIN intervalos (NaN/Inf posibles). `flex`
/// marca literales sin sufijo de unidad (adoptan la del contexto, P3).
#[derive(Clone, Debug)]
pub struct FSig {
    pub dims: Option<(DimExpr, DimExpr)>,
    pub width: u8,
    pub unit: UnitVector,
    pub flex: bool,
}

/// Firma completa: valor exacto, flotante, `Result` envuelto, o booleano.
/// M50: marcador de contenido RUNTIME en `Sig::Str` — el lexer prohíbe el
/// byte NUL en los literales, así que `"\u{0}"` es inequívoco (jamás es el
/// contenido de un literal). Todo lo demás ES el contenido conocido.
pub const SIG_STR_RUNTIME: &str = "\u{0000}";

#[derive(Clone, Debug)]
pub enum Sig {
    Val(ValSig),
    FVal(FSig),
    Res(Box<Sig>),
    Bool,
    /// Cadena de frontera (M12, O-5): `CStr` — literales inmutables.
    Str(String),
    /// M50: `Char` — UN byte exacto de la frontera (0..255).
    Char,
    /// M43: intervalo de primera clase — rango estático + escala común.
    Iv(IvSig),
}

/// M43: firma de un intervalo de primera clase. `iv` es la aproximación
/// estática EXTERNA del conjunto de valores posibles (sound); la escala es
/// la escala común de los extremos.
#[derive(Clone, Debug)]
pub struct IvSig {
    pub iv: Interval,
    pub scale: u8,
    pub digits: u8,
    /// M47: la unidad del intervalo — contrato en anotaciones, heredada de
    /// los extremos en literales y compuesta por la aritmética (§3.7).
    pub unit: UnitVector,
    /// M47: unidad ADOPTIVA (extremos sin sufijo, espejo del flex_unit de
    /// los decimales) — el contrato la deja adoptar la unidad anotada.
    pub flex: bool,
}

/// Entrada del scope local.
pub enum Local {
    /// Tipo declarado (params, `let` anotado, `var`) + mutable + intervalo propagado.
    Typed(ResolvedType, bool, Interval),
    /// `let` sin anotación: la firma inferida manda.
    Inferred(Sig),
    /// Variable de `for` con rango demostrado (base 1).
    LoopVar { lo: i64, hi: DimExpr },
}

/// Contexto de verificación de una función.
pub struct FnCtx<'a> {
    pub env: &'a Env,
    pub fn_name: String,
    pub ret: ResolvedType,
    pub locals: BTreeMap<String, Local>,
    pub dim_bounds: BTreeMap<String, (i64, i64)>,
    /// Pila de conteos de iteraciones de los `for` anidados (§4.3).
    pub loop_counts: Vec<i64>,
    /// `true` dentro de `checked(...)` (permite divisor con cero — R3).
    pub in_checked: bool,
    /// M15: `var` matrices con almacenamiento LOCAL (inicializadas con
    /// literal de matriz). La escritura a elemento (SetIndex) solo es
    /// segura sobre buffers locales; asignar un parámetro/otra matriz
    /// COMPARTE memoria (C: puntero) — flag a false en ese caso.
    pub local_buf: std::collections::BTreeMap<String, bool>,
    /// Manifiesto: conversiones exactas y estrechamientos registrados (P2).
    pub notes: &'a mut Vec<String>,
    /// Obligaciones de prueba `assume(...)` para el manifiesto M3.
    pub assumes: &'a mut Vec<crate::check::AssumeRec>,
    /// FIX rc.2 (grieta A): descargas de `ensures` en call site REALES —
    /// (callee, prop). El audit reconcilia contra las obligaciones de
    /// firma: obligación sin NINGÚN descargador = contrato en el aire.
    pub call_site_discharges: &'a mut Vec<(String, String)>,
    /// `--prove`: descarga las obligaciones demostrables por intervalos (M4).
    pub prove: bool,
    /// RFC-0005 fase 2: el estado relacional (octágono) del scope — `None`
    /// en la caminata real (solo el replay del cuerpo lo porta).
    pub oct: Option<crate::check::OctState>,
    /// El replay del cuerpo para la descarga en FIRMA: bindings de args
    /// que refieren locales del cuerpo + consultas del par en prove_cmp.
    pub oct_replay: Option<crate::check::OctReplay>,
    /// RFC-0005: formal de propiedad → índice en el octágono del replay
    /// (el arg de la cláusula era un `Ident` del cuerpo del callee).
    pub oct_formals: std::collections::BTreeMap<String, usize>,
    /// RFC-0006 fase A: el presupuesto de enumeración de los
    /// cuantificadores acotados (por función, por corrida — la familia
    /// honesta del presupuesto del `while`).
    pub quant_budget: i64,
    /// RFC-0006 fase A: el punto terminal del cuantificador — el
    /// CONTRAEJEMPLO (all violado) o el TESTIGO (exists demostrado).
    pub quant_pts: Option<Vec<(String, i128)>>,
}

impl<'a> FnCtx<'a> {
    pub fn ctx(&self, sub: &str) -> String {
        format!("{} > fn {} > {}", self.env.module, self.fn_name, sub)
    }

    /// Traduce un error de álgebra a diagnóstico con contexto.
    fn alg_err(&self, e: AlgebraErr, at: &str) -> Diagnostic {
        match e {
            AlgebraErr::UnitsMismatch { got, want } => Diagnostic::new(
                DiagCode::E0301,
                format!("los vectores de unidades no coinciden: {} ≠ {}", got, want),
            )
            .note(format!("inferido: [{}]", got))
            .note(format!("esperado: [{}]", want))
            .help("expresa la relación explícitamente o corrige la unidad del tipo"),
            AlgebraErr::DigitBudget { needed } => Diagnostic::new(
                DiagCode::E0102,
                format!("la subexpresión requiere {} dígitos > 38 (presupuesto i128)", needed),
            )
            .help("estrecha los intermedios con 'round o redefine los tipos"),
            AlgebraErr::DivisorMayBeZero => Diagnostic::new(
                DiagCode::E0601,
                "el intervalo del divisor contiene al cero",
            )
            .help("usa checked(x'div(y, F, modo)) o demuestra 0 ∉ intervalo(y)"),
            AlgebraErr::Overflow => Diagnostic::new(
                DiagCode::E0102,
                "overflow de mantisa i128 en una operación intermedia",
            ),
        }
        .with_context(self.ctx(at))
    }

    fn two_vals(&self, a: &Sig, b: &Sig, at: &str) -> Result<(ValSig, ValSig), Diagnostic> {
        match (a, b) {
            (Sig::Val(x), Sig::Val(y)) => Ok((x.clone(), y.clone())),
            // M50: el byte NO es aritmético — el puente al mundo numérico
            // es EXPLÍCITO (codigo()/char()), sin coerción (R5).
            (Sig::Char, _) | (_, Sig::Char) => Err(Diagnostic::new(
                DiagCode::E9990,
                "el byte (Char) no es aritmético: usa codigo(c) para leer su código o char(n) para construirlo — el puente es explícito, sin coerción",
            )
            .with_context(self.ctx(at))),
            _ => Err(Diagnostic::new(
                DiagCode::E9990,
                "operación sobre Result/Boolean: desempaqueta con case o ? primero",
            )
            .with_context(self.ctx(at))),
        }
    }

    /// M43: firma intervalar de un operando — el escalar Exact se promueve a
    /// intervalo punto (sound: el intervalo estático del escalar es su rango).
    fn as_iv_sig(&self, s: &Sig, at: &str) -> Result<IvSig, Diagnostic> {
        match s {
            Sig::Iv(x) => Ok(x.clone()),
            Sig::Val(v) => {
                if v.dims.is_some() {
                    return Err(Diagnostic::new(
                        DiagCode::E9990,
                        "el escalar promovido a intervalo debe ser escalar",
                    )
                    .with_context(self.ctx(at)));
                }
                let iv = v.num.interval;
                let scale = v.num.scale;
                let digits = abada_domain::interval::needed_digits(iv.lo, iv.hi, scale)
                    .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, at))?;
                // M47: la unidad del escalar PARTICIPA (Add/Sub la exigen
                // igual; Mul la compone).
                Ok(IvSig { iv, scale, digits, unit: v.num.unit.clone(), flex: v.flex_unit })
            }
            Sig::FVal(_) => Err(Diagnostic::new(
                DiagCode::E0701,
                "mezcla implícita de universos: los intervalos viven en Exact",
            )
            .with_context(self.ctx(at))),
            _ => Err(Diagnostic::new(
                DiagCode::E9990,
                "operación de intervalos sobre Result/Boolean: desempaqueta con case o ? primero",
            )
            .with_context(self.ctx(at))),
        }
    }

    /// M43: + − * sobre intervalos (hacia afuera); la división exige 'div.
    fn iv_bin(&mut self, op: &BinOp, a: &Sig, b: &Sig) -> Result<Sig, Diagnostic> {
        let at = "operación de intervalos";
        if *op == BinOp::Div {
            return Err(Diagnostic::new(
                DiagCode::E0805,
                "la división de intervalos exige escala explícita: usa r1'div(r2, F)",
            )
            .with_context(self.ctx(at)));
        }
        let ia = self.as_iv_sig(a, at)?;
        let ib = self.as_iv_sig(b, at)?;
        use abada_domain::interval as aiv;
        let (iv, scale) = match op {
            BinOp::Add => aiv::iv_add(ia.iv, ia.scale, ib.iv, ib.scale),
            BinOp::Sub => aiv::iv_sub(ia.iv, ia.scale, ib.iv, ib.scale),
            BinOp::Mul => aiv::iv_mul(ia.iv, ia.scale, ib.iv, ib.scale),
            _ => {
                return Err(Diagnostic::new(
                    DiagCode::E9990,
                    "operación no soportada sobre intervalos",
                )
                .with_context(self.ctx(at)))
            }
        }
        .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, at))?;
        let digits = abada_domain::interval::needed_digits(iv.lo, iv.hi, scale)
            .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, at))?;
        // M47: la unidad COMIENE — Add/Sub exigen la misma unidad (con
        // adopción flex, espejo de adopt_flex); Mul la compone (producto de
        // vectores de unidades, §2). El flex de resultado exige flex en ambos.
        let (unit, flex) = match op {
            BinOp::Add | BinOp::Sub => {
                if !ia.flex && !ib.flex && ia.unit != ib.unit {
                    return Err(Diagnostic::new(
                        DiagCode::E0301,
                        format!(
                            "las unidades de los intervalos no coinciden: {} vs {}",
                            ia.unit, ib.unit
                        ),
                    )
                    .with_context(self.ctx(at)));
                }
                if ia.flex && !ib.flex {
                    (ib.unit.clone(), ib.flex)
                } else if ib.flex && !ia.flex {
                    (ia.unit.clone(), ia.flex)
                } else {
                    (ia.unit.clone(), ia.flex && ib.flex)
                }
            }
            BinOp::Mul => {
                if ia.flex && ib.flex {
                    (UnitVector::dimensionless(), true)
                } else if ia.flex {
                    (ib.unit.clone(), ib.flex)
                } else if ib.flex {
                    (ia.unit.clone(), ia.flex)
                } else {
                    (ia.unit.mul(&ib.unit), false)
                }
            }
            // 'div se maneja por su propio camino (iv_div_attr).
            _ => (ia.unit.clone(), ia.flex),
        };
        Ok(Sig::Iv(IvSig { iv, scale, digits, unit, flex }))
    }

    /// M43: proyección 'lo / 'hi — decimal exacto a la escala del intervalo.
    fn iv_proj(&self, iv: &IvSig, hi: bool) -> Result<Sig, Diagnostic> {
        let m = if hi { iv.iv.hi } else { iv.iv.lo };
        let digits = abada_domain::interval::needed_digits(m, m, iv.scale)
            .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "'lo/'hi"))?;
        Ok(Sig::Val(ValSig {
            dims: None,
            num: Num {
                digits,
                scale: iv.scale,
                unit: iv.unit.clone(),
                interval: Interval::point(m),
            },
            flex_unit: iv.flex,
        }))
    }

    /// M43: ancho exacto 'width = hi − lo.
    fn iv_width(&self, iv: &IvSig) -> Result<Sig, Diagnostic> {
        let w = abada_domain::interval::iv_width(iv.iv, iv.scale)
            .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "'width"))?;
        let digits = abada_domain::interval::needed_digits(w, w, iv.scale)
            .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "'width"))?;
        Ok(Sig::Val(ValSig {
            dims: None,
            num: Num {
                digits,
                scale: iv.scale,
                unit: iv.unit.clone(),
                interval: Interval { lo: 0, hi: w },
            },
            flex_unit: iv.flex,
        }))
    }

    /// M43: división de intervalos con escala explícita `r1'div(r2, F)`.
    fn iv_div_attr(&mut self, a: &IvSig, args: &[Expr]) -> Result<Sig, Diagnostic> {
        if args.len() != 2 {
            return Err(Diagnostic::new(
                DiagCode::E9990,
                "r1'div(r2, F) exige 2 argumentos: el denominador y la escala",
            )
            .with_context(self.ctx("'div")));
        }
        let b = self.infer(&args[0])?;
        let ib = self.as_iv_sig(&b, "'div")?;
        let f = match &args[1].kind {
            ExprKind::Literal(lit, _) if lit.s == 0 => u8::try_from(lit.m).map_err(|_| {
                self.alg_err(AlgebraErr::Overflow, "'div: la escala F excede el presupuesto")
            })?,
            _ => {
                return Err(Diagnostic::new(
                    DiagCode::E9990,
                    "la escala F de 'div debe ser un literal entero",
                )
                .with_context(self.ctx("'div")))
            }
        };
        if ib.iv.contains_zero() {
            return Err(Diagnostic::new(
                DiagCode::E0804,
                "el denominador del intervalo contiene al cero: el cociente se dispara",
            )
            .with_context(self.ctx("'div")));
        }
        let iv = abada_domain::interval::iv_div_out(a.iv, a.scale, ib.iv, ib.scale, f)
            .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "'div"))?;
        let digits = abada_domain::interval::needed_digits(iv.lo, iv.hi, f)
            .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "'div"))?;
        // M47: el cociente de unidades (m / s → m·s⁻¹).
        let unit = a.unit.mul(&ib.unit.pow(-1));
        let flex = a.flex && ib.flex;
        Ok(Sig::Iv(IvSig { iv, scale: f, digits, unit, flex }))
    }

    /// Punto de entrada de inferencia (M1: todo diagnóstico semántico hereda
    /// el span del nodo si aún no tiene uno propio del parser).
    pub fn infer(&mut self, e: &Expr) -> Result<Sig, Diagnostic> {
        self.infer_kind(&e.kind).map_err(|d| d.with_span_if_none(e.span))
    }

    fn infer_kind(&mut self, k: &ExprKind) -> Result<Sig, Diagnostic> {
        match k {
            // RFC-0006 fase A: el cuantificador ES booleano — su tipo se
            // declara aquí; la validación estructural del cuerpo es
            // E0905 (exige_bool_shape en la descarga) y la decisión se
            // toma punto a punto con los binders ligados (aquí NO se
            // infiere el cuerpo: los binders no están en este ámbito).
            ExprKind::All { .. } | ExprKind::Exists { .. } => Ok(Sig::Bool),
            ExprKind::Literal(lit, suffix) => {
                let uv = match suffix {
                    None => UnitVector::dimensionless(),
                    Some(t) => self
                        .env
                        .expand_owned(t)
                        .map_err(|d| d.with_context(self.ctx("literal")))?,
                };
                let num = Num::from_literal(lit.m, lit.s, uv)
                    .map_err(|er| self.alg_err(er, "literal"))?;
                Ok(Sig::Val(ValSig { dims: None, num, flex_unit: suffix.is_none() }))
            }

            ExprKind::Ident(name) => match self.locals.get(name) {
                Some(Local::Typed(t, _, propagated)) => {
                    let mut sig = sig_of_type(t);
                    if let Sig::Val(v) = &mut sig {
                        v.num.interval = *propagated;
                    }
                    Ok(sig)
                }
                Some(Local::Inferred(sig)) => Ok(sig.clone()),
                Some(Local::LoopVar { lo, hi }) => {
                    // M16: la variable de bucle TAMBIÉN es un valor: Decimal
                    // exacto dimensionless de escala 0 con intervalo [lo, hi]
                    // demostrado por las cotas del `for` — permite compararla
                    // (`if i /= k`) y operar con ella. Como ÍNDICE sigue la
                    // regla de check_index (base 1, cota ≤ dim).
                    let hiv = hi.eval_bounds(&self.dim_bounds).map(|(_, b)| b as i128);
                    let (lov, hiv) = match (hiv, *lo) {
                        (Some(b), a) => (a as i128, b),
                        _ => {
                            return Err(Diagnostic::new(
                                DiagCode::E0402,
                                "cota de bucle no evaluable para usar la variable como valor",
                            )
                            .with_context(self.ctx(name)))
                        }
                    };
                    let digits = (((lov.abs()).max(hiv.abs())).to_string().len() as u8)
                        .saturating_add(1)
                        .min(38);
                    Ok(Sig::Val(ValSig {
                        dims: None,
                        num: Num {
                            digits,
                            scale: 0,
                            unit: abada_domain::units::UnitVector::dimensionless(),
                            interval: Interval { lo: lov, hi: hiv },
                        },
                        flex_unit: false,
                    }))
                }
                None => match self.env.consts.get(name) {
                    Some(t) => Ok(sig_of_type(t)),
                    None => Err(Diagnostic::new(
                        DiagCode::E9990,
                        format!("identificador desconocido: {}", name),
                    )
                    .with_context(self.ctx("expr"))),
                },
            },

            ExprKind::StrLit(s) => Ok(Sig::Str(s.clone())),
            // M50: el literal `#c` es UN byte exacto — su firma es Char.
            ExprKind::CharLit(_) => Ok(Sig::Char),

            ExprKind::FLit { v, width, suffix } => {
                let uv = match suffix {
                    None => UnitVector::dimensionless(),
                    Some(t) => self
                        .env
                        .expand_owned(t)
                        .map_err(|d| d.with_context(self.ctx("literal flotante")))?,
                };
                let _ = v;
                Ok(Sig::FVal(FSig { dims: None, width: *width, unit: uv, flex: suffix.is_none() }))
            }

            ExprKind::Neg(inner) => match self.infer(inner)? {
                Sig::Val(mut v) => {
                    v.num.interval = v
                        .num
                        .interval
                        .mul(Interval::point(-1))
                        .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "neg"))?;
                    Ok(Sig::Val(v))
                }
                Sig::FVal(mut f) => {
                    f.flex = false;
                    Ok(Sig::FVal(f))
                }
                Sig::Iv(mut iv) => {
                    iv.iv = iv
                        .iv
                        .scale_by(-1)
                        .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "neg"))?;
                    Ok(Sig::Iv(iv))
                }
                _ => Err(Diagnostic::new(DiagCode::E9990, "negación sobre no-valor")
                    .with_context(self.ctx("neg"))),
            },

            ExprKind::Iv { lo, hi } => {
                // M43: construcción de intervalo de primera clase `a..b`.
                let a = self.infer(lo)?;
                let b = self.infer(hi)?;
                let (va, vb) = match (&a, &b) {
                    (Sig::Val(x), Sig::Val(y)) => (x.clone(), y.clone()),
                    _ => {
                        return Err(Diagnostic::new(
                            DiagCode::E0701,
                            "los extremos de un intervalo son decimales exactos (no Approx/Result/Bool)",
                        )
                        .with_context(self.ctx("intervalo")))
                    }
                };
                if va.dims.is_some() || vb.dims.is_some() {
                    return Err(Diagnostic::new(
                        DiagCode::E9990,
                        "los extremos de un intervalo son escalares",
                    )
                    .with_context(self.ctx("intervalo")));
                }
                // M47: los extremos PORTAN unidades — deben compartir la
                // MISMA unidad (E0301 si divergen); el intervalo hereda esa
                // unidad común. El desnudo sigue siendo adimensional.
                if va.num.unit != vb.num.unit {
                    return Err(Diagnostic::new(
                        DiagCode::E0301,
                        format!(
                            "los extremos del intervalo no comparten unidad: {} vs {}",
                            va.num.unit, vb.num.unit
                        ),
                    )
                    .with_context(self.ctx("intervalo")));
                }
                let s = va.num.scale.max(vb.num.scale);
                let ia = va
                    .num
                    .interval
                    .align(va.num.scale, s)
                    .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "intervalo"))?;
                let ib = vb
                    .num
                    .interval
                    .align(vb.num.scale, s)
                    .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "intervalo"))?;
                // E0803 estático: si el MÍNIMO posible del extremo izquierdo
                // excede al MÁXIMO posible del derecho, ningún valor es válido
                // (los literales imposibles se cazan aquí, con span).
                if ia.lo > ib.hi {
                    return Err(Diagnostic::new(
                        DiagCode::E0803,
                        format!(
                            "intervalo imposible: el extremo izquierdo mínimo ({}) excede al derecho máximo ({})",
                            va.num.interval.lo, vb.num.interval.hi
                        ),
                    )
                    .with_context(self.ctx("intervalo")));
                }
                // Aproximación externa sound del conjunto { x..y : x ≤ y }.
                let iv = Interval { lo: ia.lo, hi: ib.hi };
                let digits = abada_domain::interval::needed_digits(iv.lo, iv.hi, s)
                    .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "intervalo"))?;
                Ok(Sig::Iv(IvSig {
                    iv,
                    scale: s,
                    digits,
                    unit: va.num.unit.clone(),
                    flex: va.flex_unit && vb.flex_unit,
                }))
            }

            ExprKind::Bin { op, lhs, rhs } => self.infer_bin(op, lhs, rhs),

            ExprKind::Pow { base, exp } => match self.infer(base)? {
                Sig::Val(v) if v.dims.is_none() => {
                    let n = num_pow(&v.num, *exp).map_err(|er| self.alg_err(er, "potencia"))?;
                    Ok(Sig::Val(ValSig { dims: None, num: n, flex_unit: false }))
                }
                _ => Err(Diagnostic::new(DiagCode::E9990, "potencia solo escalar en M0")
                    .with_context(self.ctx("potencia"))),
            },

            ExprKind::Call { func, generics, args } => self.infer_call(func, generics, args),

            ExprKind::Method { recv, name, .. } => {
                if name != "valor" {
                    return Err(Diagnostic::new(DiagCode::E9990, format!("método desconocido: {}", name))
                        .with_context(self.ctx("method")));
                }
                match &recv.kind {
                    ExprKind::Ident(id) => match self.locals.get(id) {
                        Some(Local::Typed(ResolvedType::Fuente(inner), _, _)) => Ok(sig_of_type(inner)),
                        _ => Err(Diagnostic::new(
                            DiagCode::E9990,
                            "Fuente<T>.valor() exige un identificador de tipo Fuente<T> (procedencia, E0303)",
                        )
                        .with_context(self.ctx("method"))),
                    },
                    _ => Err(Diagnostic::new(DiagCode::E9990, "recv de método debe ser Ident en M0")
                        .with_context(self.ctx("method"))),
                }
            }

            ExprKind::Index { recv, row, col } => {
                let rsig = self.infer(recv)?;
                if let Sig::FVal(f) = &rsig {
                    let (rd, cd) = match f.dims.clone() {
                        Some(d) => d,
                        None => {
                            return Err(Diagnostic::new(DiagCode::E9990, "índice sobre escalar")
                                .with_context(self.ctx("índice")))
                        }
                    };
                    self.check_index(row, &rd, "fila")?;
                    self.check_index(col, &cd, "columna")?;
                    return Ok(Sig::FVal(FSig { dims: None, ..f.clone() }));
                }
                let r = match rsig {
                    Sig::Val(v) => v,
                    _ => {
                        return Err(Diagnostic::new(DiagCode::E9990, "índice sobre no-valor")
                            .with_context(self.ctx("índice")))
                    }
                };
                let (rd, cd) = match r.dims.clone() {
                    Some(d) => d,
                    None => {
                        return Err(Diagnostic::new(DiagCode::E9990, "índice sobre escalar")
                            .with_context(self.ctx("índice")))
                    }
                };
                self.check_index(row, &rd, "fila")?;
                self.check_index(col, &cd, "columna")?;
                Ok(Sig::Val(ValSig { dims: None, num: r.num.clone(), flex_unit: false }))
            }

            ExprKind::Attr { recv, name, args } => self.infer_attr(recv, *name, args),

            ExprKind::Checked(inner) => {
                let prev = self.in_checked;
                self.in_checked = true;
                let r = self.infer(inner);
                self.in_checked = prev;
                match r? {
                    Sig::Val(v) => Ok(Sig::Res(Box::new(Sig::Val(v)))),
                    Sig::FVal(_) => Err(Diagnostic::new(
                        DiagCode::E9990,
                        "checked no aplica en Approx (sin intervalos): usa exact_checked<P,F> para volver a Exact",
                    )
                    .with_context(self.ctx("checked"))),
                    _ => Err(Diagnostic::new(DiagCode::E9990, "checked sobre no-valor")
                        .with_context(self.ctx("checked"))),
                }
            }

            ExprKind::Saturate(inner) => {
                let r = self.infer(inner)?;
                self.notes.push(format!(
                    "{} > saturate registrado en el manifiesto (advertencia: no usar en dinero)",
                    self.ctx("saturate")
                ));
                Ok(r)
            }

            ExprKind::Assume(inner) => {
                // El registro de la obligación vive en check.rs (ahí se conoce
                // el DESTINO del estrechamiento y si --prove la descarga).
                let r = self.infer(inner)?;
                self.notes.push(format!(
                    "{} > assume evaluado (la obligación se registra con su destino; M4)",
                    self.ctx("assume")
                ));
                Ok(r)
            }

            ExprKind::Propagate(inner) => match self.infer(inner)? {
                Sig::Res(x) => {
                    if !matches!(self.ret, crate::env::ResolvedType::Res(_)) {
                        return Err(Diagnostic::new(
                            DiagCode::E9990,
                            "`?` propaga `Err` pero la función no retorna `Result<…>`: cambia el retorno o maneja el error explícitamente",
                        )
                        .with_context(self.ctx("?")));
                    }
                    Ok(*x)
                }
                _ => Err(Diagnostic::new(DiagCode::E9990, "? exige un Result")
                    .with_context(self.ctx("?"))),
            },

            ExprKind::Cmp { op: CmpOp::In, lhs, rhs } => {
                // M43: membresía `x in r` o contención `r1 in r2` → Boolean.
                let a = self.infer(lhs)?;
                let b = self.infer(rhs)?;
                if !matches!(&b, Sig::Iv(_)) {
                    return Err(Diagnostic::new(
                        DiagCode::E9990,
                        "el lado derecho de `in` debe ser un intervalo (a..b)",
                    )
                    .with_context(self.ctx("in")));
                }
                match &a {
                    Sig::Iv(_) => {}
                    Sig::Val(v) => {
                        // M47: el punto PUEDE portar unidades si coinciden
                        // con las del intervalo (contrato); divergen → E0301.
                        if let Sig::Iv(ir) = &b {
                            if v.num.unit != ir.unit {
                                return Err(Diagnostic::new(
                                    DiagCode::E0301,
                                    format!(
                                        "la unidad del punto {} no satisface la del intervalo {}",
                                        v.num.unit, ir.unit
                                    ),
                                )
                                .with_context(self.ctx("in")));
                            }
                        }
                        if v.dims.is_some() {
                            return Err(Diagnostic::new(
                                DiagCode::E9990,
                                "el punto de la membresía debe ser escalar",
                            )
                            .with_context(self.ctx("in")));
                        }
                    }
                    _ => {
                        return Err(Diagnostic::new(
                            DiagCode::E0701,
                            "la membresía `in` es del universo Exact",
                        )
                        .with_context(self.ctx("in")))
                    }
                }
                Ok(Sig::Bool)
            }

            ExprKind::Cmp { lhs, rhs, .. } => {
                let a = self.infer(lhs)?;
                let b = self.infer(rhs)?;
                if matches!(&a, Sig::FVal(_)) || matches!(&b, Sig::FVal(_)) {
                    // Comparación flotante: mismas reglas de universo/unidad.
                    self.f_bin(&BinOp::Add, &a, &b).map_err(|d| d.with_context(self.ctx("comparación")))?;
                    return Ok(Sig::Bool);
                }
                // M50: comparación EXACTA de la frontera — Char con Char
                // (por su byte) y CStr con CStr (byte-lexicográfico, espejo
                // strcmp; sin NUL el orden de bytes ES el orden de strcmp).
                // Sin mezclas: codigo() es el puente explícito (R5).
                if matches!(&a, Sig::Char)
                    || matches!(&b, Sig::Char)
                    || matches!(&a, Sig::Str(_))
                    || matches!(&b, Sig::Str(_))
                {
                    let misma = matches!(
                        (&a, &b),
                        (Sig::Char, Sig::Char) | (Sig::Str(_), Sig::Str(_))
                    );
                    if !misma {
                        return Err(Diagnostic::new(
                            DiagCode::E9990,
                            "compara Char con Char y CStr con CStr (byte-lexicográfico); el byte no se mezcla con la cadena ni con el número — usa codigo() como puente explícito",
                        )
                        .with_context(self.ctx("comparación")));
                    }
                    return Ok(Sig::Bool);
                }
                let (va, vb) = self.two_vals(&a, &b, "comparación")?;
                if va.dims.is_some() || vb.dims.is_some() {
                    return Err(Diagnostic::new(DiagCode::E9990, "comparación de matrices en M0")
                        .with_context(self.ctx("comparación")));
                }
                let (na, nb) = adopt_flex(&va, &vb);
                if na.unit != nb.unit {
                    return Err(Diagnostic::new(
                        DiagCode::E0301,
                        format!("comparación entre unidades {} ≠ {}", na.unit, nb.unit),
                    )
                    .with_context(self.ctx("comparación")));
                }
                // Alineación exacta para comparar: sin pérdida, debe ser posible.
                let s = na.scale.max(nb.scale);
                na.interval
                    .align(na.scale, s)
                    .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "comparación"))?;
                nb.interval
                    .align(nb.scale, s)
                    .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "comparación"))?;
                Ok(Sig::Bool)
            }

            ExprKind::MatrixLit(rows) => self.infer_matrix_lit(rows),

            // M49: and/or/not VERIFICADOS — cada lado debe ser Boolean (sin
            // coerción); la DESCARGA por intervalos vive en prove_bool (check)
            // para los cuerpos de propiedad, y en la decisión de if/case el
            // checker sigue exigiendo su decidibilidad normal.
            ExprKind::And(a, b) => self.infer_bool_bin(a, b, "and"),
            ExprKind::Or(a, b) => self.infer_bool_bin(a, b, "or"),
            ExprKind::Not(a) => {
                let sa = self.infer(a)?;
                if matches!(sa, Sig::Bool) {
                    Ok(Sig::Bool)
                } else {
                    Err(Diagnostic::new(
                        DiagCode::E0902,
                        "el operando de `not` debe ser booleano",
                    )
                    .with_span(a.span))
                }
            }
            ExprKind::True | ExprKind::False => Ok(Sig::Bool),
        }
    }

    fn infer_bin(&mut self, op: &BinOp, lhs: &Expr, rhs: &Expr) -> Result<Sig, Diagnostic> {
        // M25 — identidad de expresiones SHALLOW: el MISMO identificador en
        // ambos operandos (x − x = 0 exacto; x·x = x² ≥ 0; dot(v, v) ≥ 0).
        // Sound: mismo nombre = misma variable en el ámbito. NO se intenta
        // igualdad estructural profunda (dos expresiones distintas con el
        // mismo valor NO se reconocen — el prototipo es conservador).
        let mismo = matches!(
            (&lhs.kind, &rhs.kind),
            (ExprKind::Ident(x), ExprKind::Ident(y)) if x == y
        );
        let a = self.infer(lhs)?;
        let b = self.infer(rhs)?;
        // M43: aritmética de intervalos (al menos un operando intervalo).
        if matches!(&a, Sig::Iv(_)) || matches!(&b, Sig::Iv(_)) {
            return self.iv_bin(op, &a, &b);
        }
        // M50: el byte NO es aritmético — el puente al mundo numérico es
        // EXPLÍCITO (codigo()/char()), sin coerción (R5).
        if matches!(&a, Sig::Char) || matches!(&b, Sig::Char) {
            return Err(Diagnostic::new(
                DiagCode::E9990,
                "el byte (Char) no es aritmético: usa codigo(c) para leer su código o char(n) para construirlo — el puente es explícito, sin coerción",
            )
            .with_context(self.ctx("operación")));
        }
        // R4/E0701: la mezcla implícita de universos está prohibida.
        match (&a, &b) {
            (Sig::Val(_), Sig::Val(_)) => {}
            (Sig::FVal(_), Sig::FVal(_)) => return self.f_bin(op, &a, &b),
            _ => {
                return Err(Diagnostic::new(
                    DiagCode::E0701,
                    "mezcla implícita de universos Exact/Approx: convierte con approx(e) o exact_checked<P,F>(e)",
                )
                .with_context(self.ctx("operación")))
            }
        }
        let (va, vb) = self.two_vals(&a, &b, "operación")?;
        match op {
            BinOp::Add | BinOp::Sub => {
                let dims = match (&va.dims, &vb.dims) {
                    (None, None) => None,
                    (Some(x), Some(y)) => {
                        if x != y {
                            return Err(dim_mismatch_diag(self, &x.0, &y.0, "suma/resta elemento a elemento"));
                        }
                        Some(x.clone())
                    }
                    _ => {
                        return Err(Diagnostic::new(
                            DiagCode::E9990,
                            "suma/resta entre matriz y escalar no implementada en M0",
                        )
                        .with_context(self.ctx("operación")))
                    }
                };
                let (na, nb) = adopt_flex(&va, &vb);
                let mut n = if *op == BinOp::Add { num_add(&na, &nb) } else { num_sub(&na, &nb) }
                    .map_err(|er| self.alg_err(er, "operación"))?;
                // RFC-0005 fase 3 — el TIPADO consulta la DBM: las celdas
                // del octágono REFINAN el producto de fronteras (sound:
                // el poliedro sobre-aproxima los estados — la intersección
                // solo estrecha). AQUÍ MUERE EL PARCHE M25: `x − x = 0` es
                // la DIAGONAL de la matriz (teorema del dominio), no un
                // caso especial de la inferencia.
                if dims.is_none() {
                    if let Some((lo2, hi2)) = self.oct_par_interval(op, lhs, rhs, n.scale) {
                        let nlo = lo2.map_or(n.interval.lo, |v| n.interval.lo.max(v));
                        let nhi = hi2.map_or(n.interval.hi, |v| n.interval.hi.min(v));
                        if nlo <= nhi {
                            n.interval.lo = nlo;
                            n.interval.hi = nhi;
                        }
                    }
                }
                Ok(Sig::Val(ValSig { dims, num: n, flex_unit: false }))
            }
            BinOp::Mul => match (&va.dims, &vb.dims) {
                (Some((ra, ca)), Some((rb, cb))) => {
                    // matmul verificado: cols(A) == rows(B) (E0401)
                    if ca != rb {
                        return Err(dim_mismatch_diag(self, ca, rb, "matmul: se exigía cols(A) == rows(B)"));
                    }
                    let n = num_mul(&va.num, &vb.num).map_err(|er| self.alg_err(er, "matmul"))?;
                    Ok(Sig::Val(ValSig { dims: Some((ra.clone(), cb.clone())), num: n, flex_unit: false }))
                }
                (None, None) => {
                    // M19 (regresión del cliente): en Mul/Div el literal es
                    // un COEFICIENTE adimensional (RFC-0002 §3.4: "la unidad
                    // resultante se combina algebraicamente") — NO adopta la
                    // unidad del otro lado: 2.0 · x[m] = 2·x con unidad [m],
                    // NO [m²]. (En Add/Sub y comparaciones sí adopta — P3.)
                    // M25: x·x = x² ≥ 0 por identidad (imagen de t²).
                    let n = if mismo {
                        num_square(&va.num)
                    } else {
                        num_mul(&va.num, &vb.num)
                    }
                    .map_err(|er| self.alg_err(er, "producto"))?;
                    Ok(Sig::Val(ValSig { dims: None, num: n, flex_unit: false }))
                }
                _ => Err(Diagnostic::new(
                    DiagCode::E9990,
                    "producto escalar-matriz no implementado en M0",
                )
                .with_context(self.ctx("matmul"))),
            },
            BinOp::Div => Err(Diagnostic::new(
                DiagCode::E9990,
                "la división `/` entre EXACTOS está prohibida (R3): usa x'div(y, F, modo); en Approx sí está permitida",
            )
            .help("ejemplo: total'div(2.00, 2, half_even)")),
            BinOp::Hadamard => {
                let dims = match (&va.dims, &vb.dims) {
                    (Some(x), Some(y)) => {
                        if x != y {
                            return Err(dim_mismatch_diag(self, &x.0, &y.0, "Hadamard: dimensiones idénticas exigidas"));
                        }
                        Some(x.clone())
                    }
                    _ => {
                        return Err(Diagnostic::new(DiagCode::E9990, "Hadamard solo sobre matrices en M0")
                            .with_context(self.ctx("hadamard")))
                    }
                };
                // M25: v ∘ v es el cuadrado ELEMENTO a elemento ≥ 0.
                let n = if mismo {
                    num_square(&va.num)
                } else {
                    num_mul(&va.num, &vb.num)
                }
                .map_err(|er| self.alg_err(er, "hadamard"))?;
                Ok(Sig::Val(ValSig { dims, num: n, flex_unit: false }))
            }
        }
    }

    /// Aritmética del universo Approx: unidades y dims verificadas igual que
    /// Exact (E0301/E0401); SIN intervalos. Anchos mixtos → E0701.
    fn f_bin(&mut self, op: &BinOp, a: &Sig, b: &Sig) -> Result<Sig, Diagnostic> {
        let (mut fa, mut fb) = match (a, b) {
            (Sig::FVal(x), Sig::FVal(y)) => (x.clone(), y.clone()),
            _ => {
                return Err(Diagnostic::new(
                    DiagCode::E0701,
                    "mezcla implícita de universos Exact/Approx (R4)",
                )
                .with_context(self.ctx("operación flotante")))
            }
        };
        if fa.width != fb.width {
            return Err(Diagnostic::new(
                DiagCode::E0701,
                format!("anchos Approx distintos: f{} vs f{} — convierte explícitamente", fa.width, fb.width),
            )
            .with_context(self.ctx("operación flotante")));
        }
        // Flex: el literal sin sufijo adopta la unidad del contexto (P3).
        // En Add/Sub/Hadamard el contexto ES el otro operando; en Mul/Div el
        // literal es un escalar adimensional (8.0f64 divide, no convierte):
        // la unidad resultante se combina algebraicamente.
        let unit = match op {
            BinOp::Mul => fa.unit.mul(&fb.unit),
            BinOp::Div => fa.unit.div(&fb.unit),
            _ => {
                if fa.flex && !fb.flex {
                    fa.unit = fb.unit.clone();
                } else if fb.flex && !fa.flex {
                    fb.unit = fa.unit.clone();
                }
                if fa.unit != fb.unit {
                    return Err(Diagnostic::new(
                        DiagCode::E0301,
                        format!("los vectores de unidades no coinciden: {} ≠ {}", fa.unit, fb.unit),
                    )
                    .with_context(self.ctx("operación flotante")));
                }
                fa.unit.clone()
            }
        };
        let dims = match (&fa.dims, &fb.dims) {
            (None, None) => None,
            (Some(x), Some(y)) => match op {
                BinOp::Add | BinOp::Sub | BinOp::Hadamard => {
                    if x != y {
                        return Err(dim_mismatch_diag(self, &x.0, &y.0, "operación elementwise: dimensiones idénticas exigidas"));
                    }
                    Some(x.clone())
                }
                BinOp::Mul => {
                    if x.1 != y.0 {
                        return Err(dim_mismatch_diag(self, &x.1, &y.0, "matmul: se exigía cols(A) == rows(B)"));
                    }
                    Some((x.0.clone(), y.1.clone()))
                }
                BinOp::Div => Some((x.0.clone(), y.1.clone())),
            },
            _ => {
                return Err(Diagnostic::new(
                    DiagCode::E9990,
                    "operación entre matriz y escalar flotante no implementada en M4",
                )
                .with_context(self.ctx("operación flotante")))
            }
        };
        Ok(Sig::FVal(FSig { dims, width: fa.width, unit, flex: false }))
    }

    /// Verifica aridad 1 para las estrategias de la stdlib.
    fn one_arg(&mut self, func: &str, args: &[Expr]) -> Result<Expr, Diagnostic> {
        if args.len() != 1 {
            return Err(Diagnostic::new(
                DiagCode::E9990,
                format!("{} exige exactamente 1 argumento", func),
            )
            .with_context(self.ctx(func)));
        }
        Ok(args[0].clone())
    }

    fn infer_sum(&mut self, args: &[Expr]) -> Result<Sig, Diagnostic> {
        if args.len() != 1 {
            return Err(Diagnostic::new(DiagCode::E9990, "sum exige exactamente 1 argumento")
                .with_context(self.ctx("sum")));
        }
        // Approx: sin intervalos — la suma flotante usa el orden documentado
        // (ascendente, §2.6); dims y unidades se verifican igual.
        if let Sig::FVal(f) = self.infer(&args[0])? {
            let (r, c) = f
                .dims
                .clone()
                .ok_or_else(|| Diagnostic::new(DiagCode::E9990, "sum exige una matriz").with_context(self.ctx("sum")))?;
            let (_, rhi) = r
                .eval_bounds(&self.dim_bounds)
                .ok_or_else(|| Diagnostic::new(DiagCode::E0402, "sum necesita una cota demostrable").with_context(self.ctx("sum")))?;
            let (_, chi) = c
                .eval_bounds(&self.dim_bounds)
                .ok_or_else(|| Diagnostic::new(DiagCode::E0402, "sum necesita cota").with_context(self.ctx("sum")))?;
            let _ = (rhi, chi);
            return Ok(Sig::FVal(FSig { dims: None, width: f.width, unit: f.unit, flex: false }));
        }
        let a = match self.infer(&args[0])? {
            Sig::Val(v) => v,
            _ => return Err(Diagnostic::new(DiagCode::E9990, "sum sobre no-valor").with_context(self.ctx("sum"))),
        };
        let (r, c) = a.dims.clone().ok_or_else(|| {
            Diagnostic::new(DiagCode::E9990, "sum exige una matriz").with_context(self.ctx("sum"))
        })?;
        // §4.3: el conteo proviene de las cotas genéricas demostradas.
        let (_, rhi) = r.eval_bounds(&self.dim_bounds).ok_or_else(|| {
            Diagnostic::new(
                DiagCode::E0402,
                format!("sum necesita una cota demostrable para {}; declara `Dim in lo..hi`", r),
            )
            .with_context(self.ctx("sum"))
        })?;
        let (_, chi) = c.eval_bounds(&self.dim_bounds).ok_or_else(|| {
            Diagnostic::new(DiagCode::E0402, format!("sum necesita cota para {}", c))
                .with_context(self.ctx("sum"))
        })?;
        let count = (rhi as i128).checked_mul(chi as i128).ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "sum"))?;
        let iv = a.num.interval.scale_by(count).ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "sum"))?;
        let needed = needed_digits(iv.lo, iv.hi, a.num.scale)
            .ok_or_else(|| self.alg_err(AlgebraErr::DigitBudget { needed: 39 }, "sum"))?;
        let digits = needed.max(a.num.digits);
        Ok(Sig::Val(ValSig {
            dims: None,
            num: Num { digits, scale: a.num.scale, unit: a.num.unit.clone(), interval: iv },
            flex_unit: false,
        }))
    }

    /// M14 — `dot(a, b)`: producto punto = suma del Hadamard elemento a
    /// elemento. Mismas dims exigidas (E0401); unidades multiplican
    /// ([m]·[m]→[m²]); exacto (D = Da+Db, conteo por cotas) o flotante.
    fn infer_dot(&mut self, args: &[Expr]) -> Result<Sig, Diagnostic> {
        if args.len() != 2 {
            return Err(Diagnostic::new(DiagCode::E9990, "dot exige exactamente 2 argumentos")
                .with_context(self.ctx("dot")));
        }
        if let (Sig::FVal(fa), Sig::FVal(fb)) = (self.infer(&args[0])?, self.infer(&args[1])?) {
            if fa.width != fb.width {
                return Err(Diagnostic::new(DiagCode::E0701, "dot mezcla anchos f32/f64 (universos se mezclan por explícito)")
                    .with_context(self.ctx("dot")));
            }
            let (ra, ca) = fa.dims.clone().ok_or_else(|| {
                Diagnostic::new(DiagCode::E9990, "dot exige matrices").with_context(self.ctx("dot"))
            })?;
            let (rb, cb) = fb.dims.clone().ok_or_else(|| {
                Diagnostic::new(DiagCode::E9990, "dot exige matrices").with_context(self.ctx("dot"))
            })?;
            if ra != rb || ca != cb {
                return Err(Diagnostic::new(
                    DiagCode::E0401,
                    format!("dot: dimensiones {}×{} ≠ {}×{} — elemento a elemento exigido", ra, ca, rb, cb),
                )
                .with_context(self.ctx("dot")));
            }
            let unit = fa.unit.mul(&fb.unit);
            return Ok(Sig::FVal(FSig { dims: None, width: fa.width, unit, flex: false }));
        }
        let a = match self.infer(&args[0])? {
            Sig::Val(v) => v,
            _ => return Err(Diagnostic::new(DiagCode::E9990, "dot sobre no-valor").with_context(self.ctx("dot"))),
        };
        let b = match self.infer(&args[1])? {
            Sig::Val(v) => v,
            _ => return Err(Diagnostic::new(DiagCode::E9990, "dot sobre no-valor").with_context(self.ctx("dot"))),
        };
        let (ra, ca) = a.dims.clone().ok_or_else(|| {
            Diagnostic::new(DiagCode::E9990, "dot exige matrices").with_context(self.ctx("dot"))
        })?;
        let (rb, cb) = b.dims.clone().ok_or_else(|| {
            Diagnostic::new(DiagCode::E9990, "dot exige matrices").with_context(self.ctx("dot"))
        })?;
        if ra != rb || ca != cb {
            return Err(Diagnostic::new(
                DiagCode::E0401,
                format!("dot: dimensiones {}×{} ≠ {}×{} — elemento a elemento exigido", ra, ca, rb, cb),
            )
            .with_context(self.ctx("dot")));
        }
        // M25: dot(v, v) = Σv² ≥ 0 por identidad — la reducción de un
        // cuadrado elementwise conserva lo ≥ 0 (el conteo escala positivo).
        let prod = if mismo_ident(&args[0], &args[1]) {
            num_square(&a.num)
        } else {
            num_mul(&a.num, &b.num)
        }
        .map_err(|er| self.alg_err(er, "dot"))?;
        // Reducción: el conteo proviene de las cotas demostradas (§4.3).
        let (_, rhi) = ra.eval_bounds(&self.dim_bounds).ok_or_else(|| {
            Diagnostic::new(DiagCode::E0402, "dot necesita una cota demostrable para el conteo").with_context(self.ctx("dot"))
        })?;
        let (_, chi) = ca.eval_bounds(&self.dim_bounds).ok_or_else(|| {
            Diagnostic::new(DiagCode::E0402, "dot necesita cota para el conteo").with_context(self.ctx("dot"))
        })?;
        let count = (rhi as i128).checked_mul(chi as i128).ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "dot"))?;
        let iv = prod.interval.scale_by(count).ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "dot"))?;
        let needed = needed_digits(iv.lo, iv.hi, prod.scale)
            .ok_or_else(|| self.alg_err(AlgebraErr::DigitBudget { needed: 39 }, "dot"))?;
        Ok(Sig::Val(ValSig {
            dims: None,
            num: Num { digits: needed.max(prod.digits), scale: prod.scale, unit: prod.unit, interval: iv },
            flex_unit: false,
        }))
    }

    /// M14 — `sum_axis(m, eje)`: reducción por eje. eje 0 suma FILAS y
    /// produce el vector fila 1×C; eje 1 suma COLUMNAS y produce el
    /// vector columna R×1. El conteo de cada salida es la cota del dim
    /// que se colapsa (demostrable — E0402 si no).
    /// M30 — I/O de datos estructurada: `leer_csv<D, F>("ruta", R, C)` →
    /// `Matrix<R, C, Decimal<D, F>>`. La ruta y las dims son CONSTANTES de
    /// compilación (solo literales: el IR las lleva como payload). El
    /// INTERVALO del resultado es el rango COMPLETO del elemento — los
    /// datos del archivo no son confiables; cualquier contrato estrecho
    /// exige checked/saturate/assume (los E0501 del corpus lo demuestran).
    fn infer_leer_csv(&mut self, generics: &[i64], args: &[Expr]) -> Result<Sig, Diagnostic> {
        if generics.len() != 2 {
            return Err(Diagnostic::new(
                DiagCode::E9990,
                "leer_csv exige los genéricos <D, F> del elemento",
            )
            .with_context(self.ctx("leer_csv")));
        }
        let (d, f) = (generics[0], generics[1]);
        if !(1..=38).contains(&d) || f < 1 || f > d {
            return Err(Diagnostic::new(
                DiagCode::E0101,
                format!("Decimal<{}, {}> imposible (F > D o D > 38)", d, f),
            )
            .with_context(self.ctx("leer_csv")));
        }
        if args.len() != 3 {
            return Err(Diagnostic::new(
                DiagCode::E9990,
                "leer_csv exige (ruta, filas, columnas)",
            )
            .with_context(self.ctx("leer_csv")));
        }
        let path_ok = matches!(&args[0].kind, ExprKind::StrLit(_));
        if !path_ok {
            return Err(Diagnostic::new(
                DiagCode::E9990,
                "la ruta debe ser un literal de cadena (constante de compilación)",
            )
            .with_context(self.ctx("leer_csv")));
        }
        let dims_ok = args[1..].iter().all(|e| {
            matches!(
                &e.kind,
                ExprKind::Literal(l, None) if l.s == 0 && l.m >= 1 && l.m <= 4096
            )
        });
        if !dims_ok {
            return Err(Diagnostic::new(
                DiagCode::E9990,
                "las dimensiones deben ser literales enteros (1..4096)",
            )
            .with_context(self.ctx("leer_csv")));
        }
        let (r, c) = match (&args[1].kind, &args[2].kind) {
            (ExprKind::Literal(a, None), ExprKind::Literal(b, None)) => (a.m as i64, b.m as i64),
            _ => unreachable!("dims_ok ya las validó"),
        };
        // intervalo COMPLETO del elemento: el presupuesto es de dígitos
        // TOTALES — ±(10^D − 1) mantisa a escala F (Decimal<8,3> → ±99999.999)
        let max_m = 10i128.pow(d as u32) - 1;
        Ok(Sig::Val(ValSig {
            dims: Some((DimExpr::konst(r), DimExpr::konst(c))),
            num: Num {
                digits: d as u8,
                scale: f as u8,
                unit: UnitVector::dimensionless(),
                interval: Interval { lo: -max_m, hi: max_m },
            },
            flex_unit: false,
        }))
    }

    fn infer_sum_axis(&mut self, args: &[Expr]) -> Result<Sig, Diagnostic> {
        if args.len() != 2 {
            return Err(Diagnostic::new(DiagCode::E9990, "sum_axis(m, eje) exige 2 argumentos (eje ∈ {0, 1})")
                .with_context(self.ctx("sum_axis")));
        }
        let axis: u8 = match &args[1].kind {
            ExprKind::Literal(l, _) if l.s == 0 && (l.m == 0 || l.m == 1) => {
                if l.m == 0 { 0 } else { 1 }
            }
            _ => {
                return Err(Diagnostic::new(DiagCode::E9990, "el eje de sum_axis debe ser el literal 0 (filas→fila) o 1 (cols→columna)")
                    .with_context(self.ctx("sum_axis")))
            }
        };
        if let Sig::FVal(f) = self.infer(&args[0])? {
            let (r, c) = f.dims.clone().ok_or_else(|| {
                Diagnostic::new(DiagCode::E9990, "sum_axis exige una matriz").with_context(self.ctx("sum_axis"))
            })?;
            let (nr, nc) = if axis == 0 {
                (abada_domain::dims::DimExpr::konst(1), c)
            } else {
                (r, abada_domain::dims::DimExpr::konst(1))
            };
            return Ok(Sig::FVal(FSig { dims: Some((nr, nc)), width: f.width, unit: f.unit, flex: false }));
        }
        let a = match self.infer(&args[0])? {
            Sig::Val(v) => v,
            _ => return Err(Diagnostic::new(DiagCode::E9990, "sum_axis sobre no-valor").with_context(self.ctx("sum_axis"))),
        };
        let (r, c) = a.dims.clone().ok_or_else(|| {
            Diagnostic::new(DiagCode::E9990, "sum_axis exige una matriz").with_context(self.ctx("sum_axis"))
        })?;
        let collapsed = if axis == 0 { &r } else { &c };
        let (_, khi) = collapsed.eval_bounds(&self.dim_bounds).ok_or_else(|| {
            Diagnostic::new(
                DiagCode::E0402,
                format!("sum_axis necesita una cota demostrable para {}; declara `Dim in lo..hi`", collapsed),
            )
            .with_context(self.ctx("sum_axis"))
        })?;
        let count = khi as i128;
        let iv = a.num.interval.scale_by(count).ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "sum_axis"))?;
        let needed = needed_digits(iv.lo, iv.hi, a.num.scale)
            .ok_or_else(|| self.alg_err(AlgebraErr::DigitBudget { needed: 39 }, "sum_axis"))?;
        let (nr, nc) = if axis == 0 {
            (abada_domain::dims::DimExpr::konst(1), c)
        } else {
            (r, abada_domain::dims::DimExpr::konst(1))
        };
        Ok(Sig::Val(ValSig {
            dims: Some((nr, nc)),
            num: Num { digits: needed.max(a.num.digits), scale: a.num.scale, unit: a.num.unit, interval: iv },
            flex_unit: false,
        }))
    }

    /// M14 — matemática Approx: sqrt/exp/ln/sin/cos sobre FVal escalar.
    fn infer_math(&mut self, which: &str, args: &[Expr]) -> Result<Sig, Diagnostic> {
        if args.len() != 1 {
            return Err(Diagnostic::new(DiagCode::E9990, format!("{} exige exactamente 1 argumento", which))
                .with_context(self.ctx(which)));
        }
        let f = match self.infer(&args[0])? {
            Sig::FVal(f) => f,
            Sig::Val(_) => {
                return Err(Diagnostic::new(
                    DiagCode::E9990,
                    format!("{} solo aplica en el universo Approx (v0.4): el Exact no tiene transcendentes", which),
                )
                .help("los transcendentes son inexactos por naturaleza: atraviesa approx() explícito (R4)")
                .with_context(self.ctx(which)))
            }
            _ => return Err(Diagnostic::new(DiagCode::E9990, "argumento no-valor").with_context(self.ctx(which))),
        };
        if f.dims.is_some() {
            return Err(Diagnostic::new(DiagCode::E9990, format!("{} sobre matrices no soportado en M14 (solo escalares)", which))
                .with_context(self.ctx(which)));
        }
        let unit = if which == "sqrt" {
            let terms = f.unit.terms();
            if terms.iter().any(|(_, e)| e % 2 != 0) {
                return Err(Diagnostic::new(
                    DiagCode::E0402,
                    format!("sqrt exige exponentes PARES en la unidad (p. ej. [m^2]→[m]); {} tendría exponentes fraccionarios", f.unit),
                )
                .with_context(self.ctx("sqrt")));
            }
            let halves: Vec<(&str, i32)> = terms.iter().map(|(n, e)| (n.as_str(), e / 2)).collect();
            abada_domain::units::UnitVector::build(&halves)
        } else if !f.unit.is_dimensionless() {
            return Err(Diagnostic::new(
                DiagCode::E0301,
                format!("{} exige argumento dimensionless (las unidades no atraviesan la transcedental); recibí {}", which, f.unit),
            )
            .with_context(self.ctx(which)));
        } else {
            f.unit
        };
        Ok(Sig::FVal(FSig { dims: None, width: f.width, unit, flex: false }))
    }

    /// M18 — matemática Approx de DOS argumentos (atan2/pow/hypot).
    /// Ambos escalares flotantes; atan2/pow dimensionless → dimensionless;
    /// hypot exige unidades IGUALES y las conserva. El ancho resultante es
    /// el MÁXIMO de los argumentos (mezcla f32/f64 promociona a f64).
    fn infer_math2(&mut self, which: &str, args: &[Expr]) -> Result<Sig, Diagnostic> {
        if args.len() != 2 {
            return Err(Diagnostic::new(
                DiagCode::E9990,
                format!("{} exige exactamente 2 argumentos", which),
            )
            .with_context(self.ctx(which)));
        }
        let mut fa: Option<FSig> = None;
        let mut fb: Option<FSig> = None;
        for (i, a) in args.iter().enumerate() {
            match self.infer(a)? {
                Sig::FVal(f) => {
                    if i == 0 {
                        fa = Some(f)
                    } else {
                        fb = Some(f)
                    }
                }
                Sig::Val(_) => {
                    return Err(Diagnostic::new(
                        DiagCode::E9990,
                        format!("{} solo aplica en el universo Approx (v0.4): el Exact no tiene transcendentes", which),
                    )
                    .help("los transcendentes son inexactos por naturaleza: atraviesa approx() explícito (R4)")
                    .with_context(self.ctx(which)))
                }
                _ => {
                    return Err(Diagnostic::new(DiagCode::E9990, "argumento no-valor")
                        .with_context(self.ctx(which)))
                }
            }
        }
        let (fa, fb) = (fa.expect("arg 0"), fb.expect("arg 1"));
        if fa.dims.is_some() || fb.dims.is_some() {
            return Err(Diagnostic::new(
                DiagCode::E9990,
                format!("{} sobre matrices no soportado (solo escalares)", which),
            )
            .with_context(self.ctx(which)));
        }
        let unit = if which == "hypot" {
            if fa.unit != fb.unit {
                return Err(Diagnostic::new(
                    DiagCode::E0301,
                    format!(
                        "hypot exige unidades IGUALES (homogéneas: comparte la unidad de los catetos); recibí {} y {}",
                        fa.unit, fb.unit
                    ),
                )
                .with_context(self.ctx("hypot")));
            }
            fa.unit
        } else if !fa.unit.is_dimensionless() || !fb.unit.is_dimensionless() {
            return Err(Diagnostic::new(
                DiagCode::E0301,
                format!(
                    "{} exige argumentos dimensionless (las unidades no atraviesan la transcedental); recibí {} y {}",
                    which, fa.unit, fb.unit
                ),
            )
            .with_context(self.ctx(which)));
        } else {
            fa.unit
        };
        let width = fa.width.max(fb.width);
        Ok(Sig::FVal(FSig { dims: None, width, unit, flex: false }))
    }


    /// FIX rc.2 (grieta B) — el intervalo REAL del retorno del callee EN
    /// ESTA llamada: la expresión de retorno única (`modelo_de`: un solo
    /// `return e;`) re-inferida en un contexto FRESCO del callee con los
    /// params enlazados a los intervalos ACTUALES de los argumentos.
    ///
    /// SOUND por monotonía: los intervalos actuales son ⊆ los declarados
    /// (check_call_arg ya lo probó contra el where) y la propagación de
    /// intervalos es monótona, así que el retorno re-inferido es ⊆ el
    /// retorno del cuerpo bajo wheres declarados, que E0501 ya probó ⊆ el
    /// tipo declarado. Si el cuerpo NO es puro (llamadas — la recursión
    /// queda imposible—, matrices, texto, genéricos) → None y el call site
    /// cae a la cota declarada (el comportamiento conservador previo).
    fn propagate_return_interval(
        env: &crate::env::Env,
        info: &crate::env::FnInfo,
        params: &[(String, crate::env::ResolvedType)],
        arg_sigs: &[Sig],
    ) -> Option<(Interval, u8)> {
        use abada_lang::ast::ExprKind as E;
        if !info.generics.is_empty() {
            return None;
        }
        let body = info.body.as_ref()?;
        // Puro: literales exactos, idents (params/consts), negación,
        // aritmética binaria y potencia entera. NADA que llame, indexe,
        // lea CSV/ROM o produzca texto/matrices.
        fn puro(e: &Expr) -> bool {
            match &e.kind {
                E::Literal(..) | E::Ident(_) | E::Neg(_) => true,
                E::Bin { lhs, rhs, .. } => puro(lhs) && puro(rhs),
                E::Pow { base, .. } => puro(base),
                _ => false,
            }
        }
        if !puro(body) {
            return None;
        }
        let mut scratch_notes = Vec::new();
        let mut scratch_assumes = Vec::new();
        let mut scratch_discharges = Vec::new();
        let mut ctx = FnCtx {
            env,
            fn_name: info.name.clone(),
            ret: info.ret.clone(),
            locals: BTreeMap::new(),
            dim_bounds: BTreeMap::new(),
            loop_counts: Vec::new(),
            in_checked: false,
            local_buf: BTreeMap::new(),
            notes: &mut scratch_notes,
            assumes: &mut scratch_assumes,
            call_site_discharges: &mut scratch_discharges,
            prove: false,
            oct: None,
            oct_replay: None,
            oct_formals: std::collections::BTreeMap::new(),
            quant_budget: crate::check::QUANT_BUDGET,
            quant_pts: None,
        };
        let mut oct_live = crate::check::OctState::new();
        for (i, (pn, pt)) in params.iter().enumerate() {
            let iv = match &arg_sigs[i] {
                Sig::Val(v) => v.num.interval.clone(),
                _ => return None,
            };
            ctx.locals
                .insert(pn.clone(), Local::Typed(pt.clone(), false, iv));
            // RFC-0005 fase 3: el estado vivo enlaza los params a los
            // intervalos ACTUALES de los argumentos — el refinement del
            // tipado (x − x = 0 por la diagonal) también vive en la
            // propagación fina del retorno.
            if let crate::env::ResolvedType::Dec(di) = pt {
                oct_live.ensure_var(pn, iv.lo, iv.hi, di.ty.scale);
            }
        }
        ctx.oct = Some(oct_live);
        let sig = ctx.infer(body).ok()?;
        match sig {
            Sig::Val(v) => Some((v.num.interval, v.num.scale)),
            _ => None,
        }
    }

    fn infer_call(&mut self, func: &str, generics: &[i64], args: &[Expr]) -> Result<Sig, Diagnostic> {
        match func {
            "sum" => return self.infer_sum(args),
            "dot" => return self.infer_dot(args),
            "sum_axis" => return self.infer_sum_axis(args),
            // M30 — I/O de datos estructurada (ver infer_leer_csv).
            "leer_csv" => return self.infer_leer_csv(generics, args),
            // M14 — matemática del universo Approx: sqrt exige exponentes
            // PARES en la unidad ([m^2]→[m]); exp/ln/sin/cos exigen el
            // argumento dimensionless (las unidades no atraviesan la
            // transcedental). El Exact no tiene transcendentes en v0.4.
            "sqrt" | "exp" | "ln" | "sin" | "cos" | "tan" | "asin" | "acos" => {
                return self.infer_math(func, args)
            }
            // M48: composición de texto EXACTA → CStr compuesta.
            "texto" => return self.infer_texto(args),
            // M50 — el TEXTO EXACTO se puede medir: largo (strlen espejo),
            // byte (índice base 1), char y codigo (puente byte↔código).
            "largo" => return self.infer_largo(args),
            "byte" => return self.infer_byte(args),
            "char" => return self.infer_char(args),
            "codigo" => return self.infer_codigo(args),
            // M18 — matemática de DOS argumentos: atan2/pow exigen los
            // argumentos dimensionless (las unidades no atraviesan la
            // transcedental); hypot exige unidades IGUALES — la hipotenusa
            // comparte la unidad de los catetos ([m]·hypot(3[m],4[m])=[m]).
            "atan2" | "pow" | "hypot" => return self.infer_math2(func, args),
            // M11 — Dim→valor: `rows(e)`/`cols(e)` materializan la
            // dimensión REAL como Decimal exacto dimensionless con
            // intervalo [1, hi] demostrado por la cota de la dim (la
            // base 1 del lenguaje garantiza lo ≥ 1; el hi viene de
            // `Dim in lo..hi` o de la dim literal). Es la demostración
            // que 'div consume para dividir sin checked.
            "rows" | "cols" => {
                if args.len() != 1 {
                    return Err(Diagnostic::new(
                        DiagCode::E9990,
                        format!("{} exige exactamente 1 argumento", func),
                    )
                    .with_context(self.ctx(func)));
                }
                let dims = match self.infer(&args[0])? {
                    Sig::Val(v) => v.dims,
                    Sig::FVal(f) => f.dims,
                    _ => {
                        return Err(Diagnostic::new(
                            DiagCode::E9990,
                            format!("{} exige una matriz", func),
                        )
                        .with_context(self.ctx(func)))
                    }
                };
                let dim = match (func, dims) {
                    ("rows", Some((r, _))) => r,
                    ("cols", Some((_, c))) => c,
                    (_, None) => {
                        return Err(Diagnostic::new(
                            DiagCode::E9990,
                            format!("{} exige una matriz", func),
                        )
                        .with_context(self.ctx(func)))
                    }
                    _ => unreachable!(),
                };
                let (elo, ehi) = dim
                    .eval_bounds(&self.dim_bounds)
                    .ok_or_else(|| {
                        Diagnostic::new(
                            DiagCode::E0402,
                            format!("{} necesita una cota demostrable para {}; declara `Dim in lo..hi`", func, dim),
                        )
                        .with_context(self.ctx(func))
                    })?;
                let lo = (elo.max(1)) as i128;
                let digits = needed_digits(lo, ehi as i128, 0)
                    .ok_or_else(|| self.alg_err(AlgebraErr::DigitBudget { needed: 39 }, func))?;
                return Ok(Sig::Val(ValSig {
                    dims: None,
                    num: Num {
                        digits,
                        scale: 0,
                        unit: UnitVector::dimensionless(),
                        interval: Interval { lo, hi: ehi as i128 },
                    },
                    flex_unit: false,
                }));
            }
            // Estrategias de la stdlib: el parser las ve como llamadas; aquí
            // se enruta a su semántica (atributo transforma el valor; la
            // estrategia transforma el contrato — RFC-0003 v0.3).
            "checked" => {
                let e = self.one_arg(func, args)?;
                return self.infer_kind(&ExprKind::Checked(Box::new(e)));
            }
            "saturate" => {
                let e = self.one_arg(func, args)?;
                return self.infer_kind(&ExprKind::Saturate(Box::new(e)));
            }
            "assume" => {
                let e = self.one_arg(func, args)?;
                return self.infer_kind(&ExprKind::Assume(Box::new(e)));
            }
            "approx" => {
                if args.len() != 1 {
                    return Err(Diagnostic::new(DiagCode::E9990, "approx exige exactamente 1 argumento")
                        .with_context(self.ctx("approx")));
                }
                return match self.infer(&args[0])? {
                    Sig::Val(v) => Ok(Sig::FVal(FSig {
                        dims: v.dims,
                        width: 64,
                        unit: v.num.unit,
                        flex: false,
                    })),
                    Sig::FVal(_) => Err(Diagnostic::new(DiagCode::E9990, "approx sobre Approx: ya está en Approx")
                        .with_context(self.ctx("approx"))),
                    other => Err(Diagnostic::new(
                        DiagCode::E9990,
                        format!("approx sobre {:?} no soportado", matches!(other, Sig::Bool)),
                    )
                    .with_context(self.ctx("approx"))),
                }
            }
            "exact_checked" => {
                if args.len() != 1 || generics.len() != 2 {
                    return Err(Diagnostic::new(
                        DiagCode::E9990,
                        "exact_checked<P, F>(e) exige 2 genéricos (dígitos, escala) y 1 argumento",
                    )
                    .with_context(self.ctx("exact_checked")));
                }
                let (p, f) = (generics[0] as u8, generics[1] as u8);
                if !(f <= p && p <= 38) {
                    return Err(Diagnostic::new(
                        DiagCode::E0101,
                        format!("exact_checked<{}, {}>: exige F ≤ D ≤ 38", p, f),
                    )
                    .with_context(self.ctx("exact_checked")));
                }
                return match self.infer(&args[0])? {
                    Sig::FVal(fx) => {
                        // El Result falla en runtime si el flotante es no finito
                        // o no cabe en Decimal<P,F> (E0702). Intervalo del
                        // payload: el rango representable del destino.
                        Ok(Sig::Res(Box::new(Sig::Val(ValSig {
                            dims: fx.dims,
                            num: Num {
                                digits: p,
                                scale: f,
                                unit: fx.unit,
                                interval: Num::representable_of(p, f),
                            },
                            flex_unit: false,
                        }))))
                    }
                    Sig::Val(_) => Err(Diagnostic::new(
                        DiagCode::E9990,
                        "exact_checked sobre Exact: ya es exacto (solo convierte Approx→Exact)",
                    )
                    .with_context(self.ctx("exact_checked"))),
                    _ => Err(Diagnostic::new(DiagCode::E9990, "exact_checked sobre no-valor")
                        .with_context(self.ctx("exact_checked"))),
                }
            }
            // M14: dot/sum_axis/math están ARRIBA. `map` exige funciones de
            // primera clase (postergado con nota); `transpose_fn` no existe:
            // la transposición es el atributo 'transpose.
            "map" | "transpose_fn" => {
                return Err(Diagnostic::new(
                    DiagCode::E9990,
                    format!("{} no implementado en v0.4 (map exige funciones de primera clase, postergado)", func),
                )
                .with_context(self.ctx(func)))
            }
            _ => {}
        }
        let info = self.env.fns.get(func).ok_or_else(|| {
            match self.env.hidden.get(func) {
                Some(m) => Diagnostic::new(
                    DiagCode::E9990,
                    format!(
                    "función desconocida: {} (existe en el módulo importado {} pero NO es accesible: es privada — declárala `export`)",
                    func, m
                ),
                )
                .with_context(self.ctx(func)),
                None => Diagnostic::new(DiagCode::E9990, format!("función desconocida: {}", func))
                    .with_context(self.ctx(func)),
            }
        })?;
        let params = info.params.clone();
        let ret_tpl = info.ret_tpl.clone();
        let gnames: Vec<String> = info.generics.iter().map(|g| g.name.clone()).collect();
        // Los genéricos pueden venir explícitos (`f<8>(…)`) o inferirse por
        // unificación con las dims de los argumentos; los no inferidos quedan
        // simbólicos (polimorfismo de paso, p. ej. C de cobro_total → subtotal).
        if !generics.is_empty() && generics.len() != gnames.len() {
            return Err(Diagnostic::new(
                DiagCode::E9990,
                format!(
                    "{}<…> recibió {} genérico(s) pero declara {}",
                    func,
                    generics.len(),
                    gnames.len()
                ),
            )
            .with_context(self.ctx(func)));
        }
        if args.len() != params.len() {
            return Err(Diagnostic::new(DiagCode::E9990, format!("aridad incorrecta para {}", func))
                .with_context(self.ctx(func)));
        }
        let mut bindings: BTreeMap<String, i64> = BTreeMap::new();
        if !generics.is_empty() {
            for (i, g) in gnames.iter().enumerate() {
                bindings.insert(g.clone(), generics[i]);
            }
        }
        // M10: si la firma lleva comodines de unidad `[*]`, la unidad
        // CONCRETA del primer argumento aplicable liga `*` para toda la
        // firma (params + retorno) — el parámetro es transparente a
        // unidades; el retorno hereda la ligadura (y sus potencias).
        let arg_sigs: Vec<Sig> =
            args.iter().map(|a| self.infer(a)).collect::<Result<Vec<_>, _>>()?;
        let mut params = params;
        let mut ret_tpl = ret_tpl;
        let needs_wild =
            params.iter().any(|(_, pt)| type_has_wild(pt)) || matches!(&ret_tpl, Sig::FVal(f) if f.unit.wild_pow().is_some());
        if needs_wild {
            let mut bound: Option<UnitVector> = None;
            for (i, (_, pt)) in params.iter().enumerate() {
                if type_has_wild(pt) {
                    if let Sig::FVal(fx) = &arg_sigs[i] {
                        if fx.unit.wild_pow().is_none() && fx.unit != UnitVector::dimensionless() {
                            bound = Some(fx.unit.clone());
                            break;
                        }
                    }
                }
            }
            if let Some(b) = bound {
                params = params
                    .into_iter()
                    .map(|(n, t)| (n, subst_type_wild(&t, &b)))
                    .collect();
                ret_tpl = subst_sig_wild(&ret_tpl, &b);
            }
        }
        for (i, (pname, ptype)) in params.iter().enumerate() {
            self.check_call_arg(pname, ptype, arg_sigs[i].clone(), &mut bindings, func)?;
        }
        // M8 (soundness): las cotas del callee SE CONTRASTAN con la
        // ligadura de la llamada — concreto fuera de [lo,hi] es E0402 y
        // el paso simbólico exige que la cota del llamador la SUBSUMA
        // (la prueba del cuerpo del callee solo vale dentro de su cota).
        for g in &info.generics {
            if let Some((lo, hi)) = g.bound {
                match bindings.get(&g.name) {
                    Some(v) => {
                        if *v < lo || *v > hi {
                            return Err(Diagnostic::new(
                                DiagCode::E0402,
                                format!(
                                    "la ligadura {}={} viola la cota declarada {}..{} de {}",
                                    g.name, v, lo, hi, func
                                ),
                            )
                            .with_context(self.ctx(func)));
                        }
                    }
                    None => match self.dim_bounds.get(&g.name) {
                        Some((clo, chi)) if lo <= *clo && *chi <= hi => {}
                        _ => {
                            return Err(Diagnostic::new(
                                DiagCode::E0402,
                                format!(
                                    "no se puede demostrar que la ligadura de {} cae en la cota {}..{} de {} (acótala en el llamador)",
                                    g.name, lo, hi, func
                                ),
                            )
                            .with_context(self.ctx(func)));
                        }
                    },
                }
            }
        }
        // M34 — descarga en el CALL SITE: los intervalos REALES de los
        // argumentos (más finos que el `where` de la firma) deciden cada
        // cláusula `ensures` del callee — POSICIONALMENTE (los args de la
        // cláusula viven en el espacio del callee, no del llamador);
        // violarla es E0209 con contraejemplo y span de la llamada.
        if !info.ensures.is_empty() {
            let mut ivs = Vec::new();
            let mut exacto = true;
            for s in &arg_sigs {
                match s {
                    Sig::Val(v) => ivs.push((v.num.interval.clone(), v.num.scale)),
                    _ => {
                        exacto = false;
                        break;
                    }
                }
            }
            if exacto {
                let call_site = args
                    .first()
                    .map(|a| a.span)
                    .unwrap_or_else(|| abada_domain::diag::Span::synthetic());
                // M49: el intervalo REAL del retorno para la ligadura de
                // `resultado` (postcondición) — los bindings ya están
                // completos tras check_call_arg de todos los args.
                // FIX rc.2 (grieta B): el intervalo del retorno se PROPAGA
                // desde el cuerpo del callee con los intervalos ACTUALES de
                // los argumentos — el tipo declarado del retorno es la COTA,
                // no la respuesta (`return x` en eco(5.00) devuelve
                // [5.00..5.00], no el rango declarado de x). Sin cuerpo puro
                // se cae a la cota declarada: sound por monotonía.
                let return_binding: Option<(Interval, u8)> =
                    match Self::propagate_return_interval(self.env, info, &params, &arg_sigs) {
                        Some(fino) => Some(fino),
                        None => match substitute_sig(&ret_tpl, &bindings) {
                            Sig::Val(v) => Some((v.num.interval.clone(), v.num.scale)),
                            _ => None,
                        },
                    };
                let items = info.ensures.clone();
                for item in &items {
                    // RFC-0005 fase 3 — la instancia POSICIONAL solo aplica
                    // cuando CADA arg de la cláusula es expresable por el
                    // llamador: `resultado`, o el param del callee EN SU
                    // POSICIÓN. Un arg arbitrario (`pos(y)` con y local del
                    // callee, `menor(i, n)`, `pos(1.00 - x)`) NO es
                    // expresable: el enlace por posición usaría el intervalo
                    // del arg de llamada EQUIVOCADO (el falso-acepte latente
                    // de la rc.2 con args reordenados/expresiones). Esas
                    // cláusulas se HEREDAN del veredicto de la firma (la
                    // reconciliación del audit reporta la obligación si la
                    // firma tampoco la descargó — honesto; el llamador no
                    // puede "ajustar" un local ajeno → sin E0209 espurio).
                    let posicional = item
                        .params
                        .iter()
                        .enumerate()
                        .all(|(pi, _)| match item.args.get(pi).map(|a| &a.kind) {
                            Some(ExprKind::Ident(n)) => {
                                n == "resultado"
                                    || info
                                        .params
                                        .get(pi)
                                        .map(|(fpn, _)| fpn == n)
                                        .unwrap_or(false)
                            }
                            _ => false,
                        });
                    if !posicional {
                        continue;
                    }
                    let mut counterexample = String::new();
                    // CLON por cláusula: cada ensures instancia la llamada
                    // completa (tomar y drenar dejó la 2ª cláusula sin ivs).
                    let mode = EnsuresModo::CallSite(ivs.clone(), return_binding, args.to_vec());
                    match self.discharge_ensures(item, mode, &mut counterexample)? {
                        EnsuresVeredicto::Proven => {
                            // FIX rc.2 (grieta A): registrar la descarga REAL
                            // — el audit distingue "descargada en este módulo"
                            // de "nadie la descarga" (0 call sites).
                            self.call_site_discharges
                                .push((func.to_string(), item.prop.clone()));
                            self.notes.push(format!(
                                "{} > property {} DESCARGADA en call site (intervalos exactos de los argumentos)",
                                self.ctx("ensures"),
                                item.prop
                            ));
                        }
                        EnsuresVeredicto::NotProven => {
                            return Err(Diagnostic::new(
                                DiagCode::E0209,
                                format!(
                                    "la llamada a `{}` viola la propiedad `{}`: `{}` NO se cumple con los argumentos actuales (contraejemplo: {})",
                                    func,
                                    item.prop,
                                    item.body.show(),
                                    counterexample
                                ),
                            )
                            .with_span(call_site)
                            .with_context(self.ctx(func)));
                        }
                    }
                }
            }
        }
        Ok(substitute_sig(&ret_tpl, &bindings))
    }

    /// M49: and/or VERIFICADOS — ambos lados Boolean (sin coerción, R5).
    fn infer_bool_bin(&mut self, a: &Expr, b: &Expr, op: &str) -> Result<Sig, Diagnostic> {
        let sa = self.infer(a)?;
        let sb = self.infer(b)?;
        if matches!(sa, Sig::Bool) && matches!(sb, Sig::Bool) {
            Ok(Sig::Bool)
        } else {
            Err(Diagnostic::new(
                DiagCode::E0902,
                format!("los operandos de `{}` deben ser booleanos", op),
            )
            .with_span(a.span))
        }
    }

    /// M48: `texto(e1, e2, …) -> CStr` — composición de texto EXACTA.
    /// Cada argumento se verifica COMPLETO (el texto no relaja el checker:
    /// un 5..2 dentro del texto sigue siendo E0803 estático) y se renderiza
    /// con el MISMO renderer de M44 (Val::show / aba_txt_*): no hay un
    /// «valor de display» distinto del valor calculado. Los flotantes
    /// Approx NO tienen render canónico EXACTO → E9990, la misma familia
    /// honesta que print. El contenido es RUNTIME (el CStr compuesto cruza
    /// la frontera); la firma sigue siendo la única frontera (M12).
    fn infer_texto(&mut self, args: &[Expr]) -> Result<Sig, Diagnostic> {
        // M50: cuando TODOS los argumentos son literales de cadena, la
        // composición es CONOCIDA en compile-time (largo/byte la ven); con
        // cualquier argumento de runtime el contenido es el marcador
        // SIG_STR_RUNTIME (NUL — el lexer lo prohíbe en literales).
        let mut known: Option<String> = Some(String::new());
        for a in args {
            let sig = self.infer(a)?;
            if matches!(sig, Sig::FVal(_)) {
                return Err(Diagnostic::new(
                    DiagCode::E9990,
                    "`texto` no acepta flotantes Approx: no tienen render canónico EXACTO (usa exact_checked para traerlos al universo Exact)",
                )
                .with_span(a.span.clone()));
            }
            match sig {
                Sig::Str(t) => {
                    if let Some(k) = known.as_mut() {
                        k.push_str(&t);
                    }
                }
                _ => known = None,
            }
        }
        Ok(Sig::Str(known.unwrap_or_else(|| SIG_STR_RUNTIME.to_string())))
    }

    // ══ M50: el TEXTO EXACTO se puede medir ══
    // Cuatro builtins EXACTOS sobre la frontera: el byte es indivisible y la
    // cadena son bytes — `largo` es el espejo de strlen (sin NUL ⇒ exacto),
    // `byte` indexa en base 1 (como las matrices), `char`/`codigo` son el
    // puente EXPLÍCITO byte↔código (sin coerción, R5).

    fn infer_largo(&mut self, args: &[Expr]) -> Result<Sig, Diagnostic> {
        if args.len() != 1 {
            return Err(Diagnostic::new(
                DiagCode::E9990,
                "`largo` exige exactamente 1 argumento (la cadena)",
            )
            .with_context(self.ctx("largo")));
        }
        let sig = self.infer(&args[0])?;
        let text = match sig {
            Sig::Str(t) => t,
            _ => {
                return Err(Diagnostic::new(
                    DiagCode::E9990,
                    "`largo` exige una cadena de frontera (CStr): literal, texto(…) o parámetro",
                )
                .with_span(args[0].span.clone()));
            }
        };
        // Contenido CONOCIDO (literal o texto(…) todo-literal) → intervalo
        // EXACTO [n, n]; contenido de runtime → la cota honesta es size_t
        // (2^64−1): strlen no puede excederla y el Decimal la representa.
        let (lo, hi) = if text == SIG_STR_RUNTIME {
            (0, 18_446_744_073_709_551_615i128)
        } else {
            let n = text.len() as i128;
            (n, n)
        };
        let digits = needed_digits(lo.max(0), hi, 0)
            .ok_or_else(|| self.alg_err(AlgebraErr::DigitBudget { needed: 39 }, "largo"))?;
        Ok(Sig::Val(ValSig {
            dims: None,
            num: Num {
                digits,
                scale: 0,
                unit: UnitVector::dimensionless(),
                interval: Interval { lo, hi },
            },
            flex_unit: false,
        }))
    }

    fn infer_byte(&mut self, args: &[Expr]) -> Result<Sig, Diagnostic> {
        if args.len() != 2 {
            return Err(Diagnostic::new(
                DiagCode::E9990,
                "`byte` exige exactamente 2 argumentos (la cadena y el índice)",
            )
            .with_context(self.ctx("byte")));
        }
        let s0 = self.infer(&args[0])?;
        let s1 = self.infer(&args[1])?;
        let text = match s0 {
            Sig::Str(t) => t,
            _ => {
                return Err(Diagnostic::new(
                    DiagCode::E9990,
                    "`byte` exige una cadena de frontera (CStr) como primer argumento",
                )
                .with_span(args[0].span.clone()));
            }
        };
        let (ilo, ihi) = match &s1 {
            Sig::Val(v)
                if v.dims.is_none()
                    && v.num.scale == 0
                    && v.num.unit == UnitVector::dimensionless() =>
            {
                (v.num.interval.lo, v.num.interval.hi)
            }
            _ => {
                return Err(Diagnostic::new(
                    DiagCode::E9990,
                    "`byte` exige un índice entero exacto (Decimal de escala 0, sin unidades)",
                )
                .with_span(args[1].span.clone()));
            }
        };
        // Cota estática: si TODO el rango del índice cae fuera de 1..largo,
        // el acceso es IMPOSIBLE → E0403 (el mismo código del índice de
        // matriz fuera de rango). Con contenido de runtime no hay cota.
        if text != SIG_STR_RUNTIME {
            let len = text.len() as i128;
            if ilo > len || ihi < 1 {
                return Err(Diagnostic::new(
                    DiagCode::E0403,
                    format!(
                        "byte(s, {}..{}): el índice cae fuera de 1..{} (el literal mide {} bytes)",
                        ilo, ihi, len, len
                    ),
                )
                .with_span(args[1].span.clone()));
            }
        }
        Ok(Sig::Char)
    }

    fn infer_char(&mut self, args: &[Expr]) -> Result<Sig, Diagnostic> {
        if args.len() != 1 {
            return Err(Diagnostic::new(
                DiagCode::E9990,
                "`char` exige exactamente 1 argumento (el código)",
            )
            .with_context(self.ctx("char")));
        }
        let sig = self.infer(&args[0])?;
        match sig {
            Sig::Val(v)
                if v.dims.is_none()
                    && v.num.scale == 0
                    && v.num.unit == UnitVector::dimensionless() =>
            {
                // Cota estática: si TODO el rango cae fuera de 0..255 el byte
                // es imposible → E0903; el resto lo verifica el runtime.
                if v.num.interval.hi < 0 || v.num.interval.lo > 255 {
                    return Err(Diagnostic::new(
                        DiagCode::E0903,
                        format!(
                            "char({}..{}): el byte exacto es 0..255",
                            v.num.interval.lo, v.num.interval.hi
                        ),
                    )
                    .with_span(args[0].span.clone()));
                }
                Ok(Sig::Char)
            }
            _ => Err(Diagnostic::new(
                DiagCode::E9990,
                "`char` exige un entero exacto (Decimal de escala 0, sin unidades)",
            )
            .with_span(args[0].span.clone())),
        }
    }

    fn infer_codigo(&mut self, args: &[Expr]) -> Result<Sig, Diagnostic> {
        if args.len() != 1 {
            return Err(Diagnostic::new(
                DiagCode::E9990,
                "`codigo` exige exactamente 1 argumento (el Char)",
            )
            .with_context(self.ctx("codigo")));
        }
        match self.infer(&args[0])? {
            Sig::Char => Ok(Sig::Val(ValSig {
                dims: None,
                num: Num {
                    digits: 3,
                    scale: 0,
                    unit: UnitVector::dimensionless(),
                    interval: Interval { lo: 0, hi: 255 },
                },
                flex_unit: false,
            })),
            _ => Err(Diagnostic::new(
                DiagCode::E9990,
                "`codigo` exige un Char (el puente explícito byte↔código)",
            )
            .with_span(args[0].span.clone())),
        }
    }

    fn check_call_arg(
        &mut self,
        pname: &str,
        ptype: &ResolvedType,
        arg: Sig,
        bindings: &mut BTreeMap<String, i64>,
        func: &str,
    ) -> Result<(), Diagnostic> {
        let at = format!("{} > arg {}", func, pname);
        if let Sig::Str(_) = &arg {
            return match ptype {
                ResolvedType::CStr => Ok(()),
                _ => Err(Diagnostic::new(
                    DiagCode::E0301,
                    "el literal de cadena solo pasa a CStr (M12: solo retorno de frontera)",
                )
                .with_context(self.ctx(&at))),
            };
        }
        if let Sig::Char = &arg {
            return match ptype {
                ResolvedType::Char => Ok(()),
                _ => Err(Diagnostic::new(
                    DiagCode::E0301,
                    "el byte (Char) solo pasa a Char (M50: el byte es indivisible; codigo() es el puente numérico)",
                )
                .with_context(self.ctx(&at))),
            };
        }
        // M47: los parámetros `intervalo` son de primera clase — el
        // argumento Iv entra con su escala (propiedad del valor) y su
        // unidad CONTRATADA (el destino desnudo exige adimensional).
        if let (Sig::Iv(ia), ResolvedType::Iv { unit }) = (&arg, ptype) {
            let want = unit.clone().unwrap_or_else(UnitVector::dimensionless);
            if !ia.flex && ia.unit != want {
                return Err(Diagnostic::new(
                    DiagCode::E0301,
                    format!(
                        "la unidad del intervalo {} no satisface el contrato {}",
                        ia.unit,
                        match unit {
                            None => "adimensional".to_string(),
                            Some(u) => format!("[{}]", u),
                        }
                    ),
                )
                .with_context(self.ctx(&at)));
            }
            return Ok(());
        }
        // M47: un intervalo NO entra a un destino que no sea `intervalo`.
        if matches!(arg, Sig::Iv(_)) {
            return Err(Diagnostic::new(
                DiagCode::E0701,
                format!("el argumento es un intervalo pero {} no lo declara como `intervalo`", pname),
            )
            .with_context(self.ctx(&at)));
        }
        let v = match arg {
            Sig::Val(v) => v,
            // Universo Approx (M4/M6): unidades y anchos verificados igual
            // que en asignación/retorno.
            Sig::FVal(ref fx) => {
                return assign::assignable_fval(fx, ptype, bindings)
                    .map(|_| ())
                    .map_err(|d| d.with_context(self.ctx(&at)));
            }
            _ => {
                return Err(Diagnostic::new(DiagCode::E9990, "argumento Result sin desempacar")
                    .with_context(self.ctx(&at)))
            }
        };
        match ptype {
            ResolvedType::Mat { rows, cols, elem } => {
                let (ar, ac) = v.dims.clone().ok_or_else(|| {
                    Diagnostic::new(DiagCode::E0401, format!("{}: se esperaba matriz", pname))
                        .with_context(self.ctx(&at))
                })?;
                unify_dim(rows, &ar, bindings).map_err(|msg| {
                    dim_diag(self, rows, &ar, &format!("unificación de filas en arg {}", pname), msg)
                })?;
                unify_dim(cols, &ac, bindings).map_err(|msg| {
                    dim_diag(self, cols, &ac, &format!("unificación de columnas en arg {}", pname), msg)
                })?;
                let ev = ValSig { dims: None, num: v.num.clone(), flex_unit: v.flex_unit };
                assign::assignable_val(&ev, elem, assign::Wrap::None)
                    .map(|_| ())
                    .map_err(|d| d.with_context(self.ctx(&at)))
            }
            other => assign::assignable_val(&v, other, assign::Wrap::None)
                .map(|_| ())
                .map_err(|d| d.with_context(self.ctx(&at))),
        }
    }

    pub(crate) fn check_index(&mut self, idx: &Expr, dim: &DimExpr, axis: &str) -> Result<(), Diagnostic> {
        match &idx.kind {
            ExprKind::Literal(l, None) if l.s == 0 => {
                let i = i64::try_from(l.m).map_err(|_| {
                    Diagnostic::new(DiagCode::E0403, "índice literal fuera de i64").with_context(self.ctx(axis))
                })?;
                let (_, hi) = dim.eval_bounds(&self.dim_bounds).ok_or_else(|| {
                    Diagnostic::new(DiagCode::E0402, "dimensión sin cota para verificar índice")
                        .with_context(self.ctx(axis))
                })?;
                if i < 1 || i > hi {
                    Err(Diagnostic::new(
                        DiagCode::E0403,
                        format!("índice {} fuera del rango base 1 de {} (= {})", i, dim, hi),
                    )
                    .note(format!("rango válido: 1..{}", hi))
                    .with_context(self.ctx(axis)))
                } else {
                    Ok(())
                }
            }
            ExprKind::Ident(name) => match self.locals.get(name) {
                Some(Local::LoopVar { lo, hi }) => {
                    if *lo < 1 {
                        return Err(Diagnostic::new(DiagCode::E0403, "el bucle comienza bajo la base 1")
                            .with_context(self.ctx(axis)));
                    }
                    let (_, hhi) = hi.eval_bounds(&self.dim_bounds).ok_or_else(|| {
                        Diagnostic::new(DiagCode::E0402, "cota de bucle no evaluable")
                            .with_context(self.ctx(axis))
                    })?;
                    let (_, dhi) = dim.eval_bounds(&self.dim_bounds).ok_or_else(|| {
                        Diagnostic::new(DiagCode::E0402, "dimensión sin cota para índice simbólico")
                            .with_context(self.ctx(axis))
                    })?;
                    if hhi <= dhi {
                        Ok(())
                    } else {
                        Err(Diagnostic::new(
                            DiagCode::E0403,
                            format!("índice {} alcanza {} > dimensión {}", name, hhi, dhi),
                        )
                        .with_context(self.ctx(axis)))
                    }
                }
                _ => self.check_index_demostrado(idx, dim, axis),
            },
            _ => self.check_index_demostrado(idx, dim, axis),
        }
    }

    /// M17: índice GENERAL demostrado — cualquier expresión Exact
    /// (var, lit ± var-bucle, (n+1)'div(2, 0, floor)…) cuyo intervalo sea
    /// ENTERO y esté contenido en [1, dim]. El runtime conserva su defensa
    /// E0403 (límites reales).
    fn check_index_demostrado(&mut self, idx: &Expr, dim: &DimExpr, axis: &str) -> Result<(), Diagnostic> {
        let sig = self.infer(idx)?;
                let v = match sig {
                    Sig::Val(v) => v,
                    _ => {
                        return Err(Diagnostic::new(
                            DiagCode::E9990,
                            "índice no demostrable (el universo Approx no indexa)",
                        )
                        .with_context(self.ctx(axis)))
                    }
                };
                let p = abada_domain::interval::pow10(v.num.scale as u32).unwrap_or(0);
                if p == 0 || v.num.interval.lo % p != 0 || v.num.interval.hi % p != 0 {
                    return Err(Diagnostic::new(
                        DiagCode::E0403,
                        "el índice no es entero (su intervalo cruza fracciones)",
                    )
                    .with_context(self.ctx(axis)));
                }
                let ilo = v.num.interval.lo / p;
                let ihi = v.num.interval.hi / p;
                if ilo < 1 {
                    return Err(Diagnostic::new(
                        DiagCode::E0403,
                        format!("el índice alcanza {} < 1 (base 1)", ilo),
                    )
                    .with_context(self.ctx(axis)));
                }
                let (_, dhi) = dim.eval_bounds(&self.dim_bounds).ok_or_else(|| {
                    Diagnostic::new(DiagCode::E0402, "dimensión sin cota para índice demostrado")
                        .with_context(self.ctx(axis))
                })?;
                if ihi <= dhi as i128 {
                    Ok(())
                } else {
                    Err(Diagnostic::new(
                        DiagCode::E0403,
                        format!("el índice alcanza {} > dimensión {}", ihi, dhi),
                    )
                    .with_context(self.ctx(axis)))
                }
    }

    fn attr_f(&self, e: &Expr, at: &str) -> Result<u8, Diagnostic> {
        // Acepta literales de valor entero (2, 2.00, 7.000) entre 0 y 38.
        if let ExprKind::Literal(l, None) = &e.kind {
            if l.m >= 0 && l.s <= 38 {
                let p = abada_domain::interval::pow10(l.s as u32).unwrap_or(0);
                if p > 0 && l.m % p == 0 {
                    let v = l.m / p;
                    if v <= 38 {
                        return Ok(v as u8);
                    }
                }
            }
        }
        Err(Diagnostic::new(DiagCode::E9990, "el argumento F debe ser un literal entero 0..=38")
            .with_context(self.ctx(at)))
    }

    fn attr_mode(&self, e: &Expr, at: &str) -> Result<String, Diagnostic> {
        match &e.kind {
            ExprKind::Ident(s)
                if matches!(
                    s.as_str(),
                    "half_even" | "half_away" | "floor" | "ceiling" | "truncate"
                ) =>
            {
                Ok(s.clone())
            }
            _ => Err(Diagnostic::new(
                DiagCode::E9990,
                "modo debe ser half_even | half_away | floor | ceiling | truncate",
            )
            .with_context(self.ctx(at))),
        }
    }

    /// M45: `f'deriv(p, v1, …, vn)` — derivación simbólica PURA del modelo.
    /// El nombre de la función local es un valor: se construye la expresión
    /// ∂f/∂p por reglas algebraicas exactas (abada-lang::deriv) con los
    /// términos de unidad de los parámetros DECLARADOS, se sustituyen los
    /// parámetros por los argumentos de la llamada y el resultado se infiere
    /// con el machinery estándar (escalas, dígitos, unidades y presupuesto
    /// son los checks de SIEMPRE sobre la expresión expandida).
    fn infer_deriv(&mut self, recv: &Expr, args: &[Expr]) -> Result<Sig, Diagnostic> {
        let fname = match &recv.kind {
            ExprKind::Ident(s) => s.clone(),
            _ => {
                return Err(Diagnostic::new(
                    DiagCode::E0807,
                    "'deriv aplica a una función local por nombre: f'deriv(p, v1, …, vn)",
                )
                .with_context(self.ctx("'deriv")))
            }
        };
        let (pterms, body) = match self.env.fns.get(&fname) {
            Some(f) => {
                let mut pt = Vec::new();
                for (pn, prt) in &f.params {
                    match prt {
                        ResolvedType::Dec(i) => pt.push((pn.clone(), i.ty.unit.terms())),
                        _ => {
                            return Err(Diagnostic::new(
                                DiagCode::E0806,
                                format!(
                                    "el modelo {} tiene el parámetro `{}` no-Decimal: los modelos v1 son escalares exactos",
                                    fname, pn
                                ),
                            )
                            .with_context(self.ctx("'deriv")))
                        }
                    }
                }
                (pt, f.body.clone())
            }
            None => {
                return Err(Diagnostic::new(
                    DiagCode::E0807,
                    format!(
                        "función local desconocida: {} ('deriv deriva funciones del módulo)",
                        fname
                    ),
                )
                .with_context(self.ctx("'deriv")))
            }
        };
        let body = body.ok_or_else(|| {
            Diagnostic::new(
                DiagCode::E0806,
                format!(
                    "el cuerpo de {} no es un modelo derivable: exige un ÚNICO `return expr;` (sin let/for/while/if)",
                    fname
                ),
            )
            .with_context(self.ctx("'deriv"))
        })?;
        let target = match args.first().map(|a| &a.kind) {
            Some(ExprKind::Ident(s)) => s.clone(),
            _ => {
                return Err(Diagnostic::new(
                    DiagCode::E0807,
                    "el PRIMER argumento de 'deriv es el nombre del parámetro a derivar: f'deriv(p, v1, …, vn)",
                )
                .with_context(self.ctx("'deriv")))
            }
        };
        let expr = abada_lang::deriv::derivar(&pterms, &body, &args[1..], &target).map_err(|e| {
            match e {
                abada_lang::deriv::DerivErr::Dirigida(m) => {
                    Diagnostic::new(DiagCode::E0807, m).with_span(args[0].span.clone())
                }
                abada_lang::deriv::DerivErr::Op(m) => Diagnostic::new(DiagCode::E0808, m),
            }
            .with_context(self.ctx("'deriv"))
        })?;
        let sig = self.infer(&expr)?;
        self.notes.push(format!(
            "{} > 'deriv: ∂{}/∂{} registrada (derivación simbólica pura, reglas algebraicas exactas)",
            self.ctx("'deriv"),
            fname,
            target
        ));
        Ok(sig)
    }

    fn infer_attr(&mut self, recv: &Expr, name: AttrName, args: &[Expr]) -> Result<Sig, Diagnostic> {
        if matches!(name, AttrName::Deriv) {
            return self.infer_deriv(recv, args);
        }
        let rsig = self.infer(recv)?;
        if let Sig::FVal(f) = &rsig {
            return match name {
                AttrName::Transpose => match f.dims.clone() {
                    Some((a, b)) => Ok(Sig::FVal(FSig { dims: Some((b, a)), ..f.clone() })),
                    None => Err(Diagnostic::new(DiagCode::E9990, "'transpose exige matriz")
                        .with_context(self.ctx("'transpose"))),
                },
                // M14: 'abs flotante — preserva unidad y dims (la pérdida es
                // inherente al universo, la magnitud no cambia de signo).
                AttrName::Abs => Ok(Sig::FVal(FSig { dims: f.dims.clone(), width: f.width, unit: f.unit.clone(), flex: f.flex })),
                _ => Err(Diagnostic::new(
                    DiagCode::E9990,
                    "los atributos de precisión decimal ('round/'div/'abs) no aplican a Approx: la pérdida es inherente al universo",
                )
                .with_context(self.ctx("atributo"))),
            };
        }
        if let Sig::Iv(iv) = &rsig {
            return match name {
                AttrName::Lo => self.iv_proj(iv, false),
                AttrName::Hi => self.iv_proj(iv, true),
                AttrName::Width => self.iv_width(iv),
                AttrName::Div => self.iv_div_attr(iv, args),
                _ => Err(Diagnostic::new(
                    DiagCode::E9990,
                    "sobre intervalos solo aplican 'lo, 'hi, 'width y 'div(r2, F)",
                )
                .with_context(self.ctx("atributo"))),
            };
        }
        let r = match rsig {
            Sig::Val(v) => v,
            _ => {
                return Err(Diagnostic::new(DiagCode::E9990, "atributo sobre no-valor")
                    .with_context(self.ctx("atributo")))
            }
        };
        match name {
            AttrName::Lo | AttrName::Hi | AttrName::Width => Err(Diagnostic::new(
                DiagCode::E9990,
                "'lo/'hi/'width aplican a intervalos (a..b), no a decimales",
            )
            .with_context(self.ctx("atributo"))),
            AttrName::Deriv => unreachable!("'deriv se despacha en infer_deriv (M45)"),
            AttrName::Round => {
                if args.len() != 2 {
                    return Err(Diagnostic::new(DiagCode::E9990, "'round(F, modo) exige 2 argumentos")
                        .with_context(self.ctx("'round")));
                }
                let f = self.attr_f(&args[0], "'round")?;
                let mode = self.attr_mode(&args[1], "'round")?;
                let n = num_round(&r.num, f).map_err(|er| self.alg_err(er, "'round"))?;
                self.notes.push(format!(
                    "{} > 'round({}, {}) registrado (política de redondeo explícita, R1)",
                    self.ctx("'round"),
                    f,
                    mode
                ));
                Ok(Sig::Val(ValSig { dims: r.dims.clone(), num: n, flex_unit: false }))
            }
            AttrName::Div => {
                if args.len() != 3 {
                    return Err(Diagnostic::new(DiagCode::E9990, "'div(y, F, modo) exige 3 argumentos")
                        .with_context(self.ctx("'div")));
                }
                let y = match self.infer(&args[0])? {
                    Sig::Val(v) => v,
                    _ => {
                        return Err(Diagnostic::new(DiagCode::E9990, "divisor no-valor")
                            .with_context(self.ctx("'div")))
                    }
                };
                let f = self.attr_f(&args[1], "'div")?;
                let mode = self.attr_mode(&args[2], "'div")?;
                if y.num.interval.contains_zero() && !self.in_checked {
                    return Err(Diagnostic::new(
                        DiagCode::E0601,
                        format!(
                            "el divisor tiene intervalo [{} .. {}], contiene al 0",
                            fmt_val(y.num.interval.lo, y.num.scale),
                            fmt_val(y.num.interval.hi, y.num.scale)
                        ),
                    )
                    .help("usa checked(x'div(y, F, modo)) para convertir el riesgo en Result")
                    .with_context(self.ctx("'div")));
                }
                let n = if y.num.interval.contains_zero() {
                    // Dentro de checked: intervalo conservador completo del cociente.
                    let aligned = r
                        .num
                        .interval
                        .align(r.num.scale, f)
                        .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "'div"))?;
                    let m = aligned.lo.unsigned_abs().max(aligned.hi.unsigned_abs()) as i128;
                    let d = needed_digits(-m, m, f)
                        .ok_or_else(|| self.alg_err(AlgebraErr::DigitBudget { needed: 39 }, "'div"))?;
                    Num {
                        digits: d,
                        scale: f,
                        unit: r.num.unit.div(&y.num.unit),
                        interval: Interval { lo: -m, hi: m },
                    }
                } else {
                    let md = abada_domain::rmode::RMode::from_id(&mode).ok_or_else(|| {
                        Diagnostic::new(DiagCode::E9990, "modo desconocido para 'div")
                            .with_context(self.ctx("'div"))
                    })?;
                    num_div(&r.num, &y.num, f, md).map_err(|er| self.alg_err(er, "'div"))?
                };
                self.notes.push(format!(
                    "{} > 'div({}, {}) registrado (un solo redondeo, R3)",
                    self.ctx("'div"),
                    f,
                    mode
                ));
                Ok(Sig::Val(ValSig { dims: r.dims.clone(), num: n, flex_unit: false }))
            }
            AttrName::Sqrt => {
                // M17: raíz EXACTA correctamente redondeada — la comparación
                // entera N ≥ r²+r+1 DEMUESTRA que q es el sqrt de x a escala
                // F (sin empates: (r+½)² = r²+r+¼ no es entero). Elemento a
                // elemento en matrices (espejo de 'round).
                if args.len() != 2 {
                    return Err(Diagnostic::new(DiagCode::E9990, "'sqrt(F, modo) exige 2 argumentos")
                        .with_context(self.ctx("'sqrt")));
                }
                let f = self.attr_f(&args[0], "'sqrt")?;
                let mode = self.attr_mode(&args[1], "'sqrt")?;
                if r.num.interval.lo < 0 {
                    return Err(Diagnostic::new(
                        DiagCode::E0602,
                        format!(
                            "la raíz exige x ≥ 0; el intervalo [{} .. {}] incluye negativos",
                            fmt_val(r.num.interval.lo, r.num.scale),
                            fmt_val(r.num.interval.hi, r.num.scale)
                        ),
                    )
                    .help("demuestra x ≥ 0 por tipo/cota ('abs, cuadrados) o usa el universo Approx (sqrt)")
                    .with_context(self.ctx("'sqrt")));
                }
                if (r.num.scale as i64) > 2 * f as i64 {
                    return Err(Diagnostic::new(
                        DiagCode::E0203,
                        format!(
                            "escala destino insuficiente: la raíz correctamente redondeada exige 2F (= {}) ≥ escala(x) (= {})",
                            2 * f,
                            r.num.scale
                        ),
                    )
                    .with_context(self.ctx("'sqrt")));
                }
                // Unidad: exponentes PARES → mitades (espejo del sqrt Approx).
                let terms = r.num.unit.terms();
                if terms.iter().any(|(_, e)| e % 2 != 0) {
                    return Err(Diagnostic::new(
                        DiagCode::E0402,
                        format!(
                            "'sqrt exige exponentes PARES en la unidad (p. ej. [m^2]→[m]); {} tendría exponentes fraccionarios",
                            r.num.unit
                        ),
                    )
                    .with_context(self.ctx("'sqrt")));
                }
                let halves: Vec<(&str, i32)> = terms.iter().map(|(n, e)| (n.as_str(), e / 2)).collect();
                let unit = abada_domain::units::UnitVector::build(&halves);
                let rmode = match mode.as_str() {
                    "half_away" => abada_domain::rmode::RMode::HalfAway,
                    "floor" => abada_domain::rmode::RMode::Floor,
                    "ceiling" => abada_domain::rmode::RMode::Ceiling,
                    "truncate" => abada_domain::rmode::RMode::Truncate,
                    _ => abada_domain::rmode::RMode::HalfEven,
                };
                let n = num_sqrt(&r.num, f, rmode).map_err(|er| self.alg_err(er, "'sqrt"))?;
                let n = Num { digits: n.digits, scale: n.scale, unit, interval: n.interval };
                self.notes.push(format!(
                    "{} > 'sqrt({}, {}) — raíz correctamente redondeada DEMOSTRADA por comparación entera r²+r (M17)",
                    self.ctx("'sqrt"),
                    f,
                    mode
                ));
                Ok(Sig::Val(ValSig { dims: r.dims.clone(), num: n, flex_unit: false }))
            }
            AttrName::Nroot => {
                // M19: raíz N-ésima EXACTA — GENERALIZACIÓN del umbral de
                // M17 SIN empates de PARIDAD: rⁿ y (r+1)ⁿ son powers de
                // enteros consecutivos (paridad distinta) → su suma es
                // IMPAR y 2N es PAR → 2N = rⁿ+(r+1)ⁿ es imposible; la
                // comparación entera 2N ≥ rⁿ+(r+1)ⁿ ES la demostración de
                // que q es la raíz de x a escala F correctamente
                // redondeada. Elemento a elemento en matrices.
                if args.len() != 3 {
                    return Err(Diagnostic::new(
                        DiagCode::E9990,
                        "'nroot(n, F, modo) exige 3 argumentos",
                    )
                    .with_context(self.ctx("'nroot")));
                }
                let deg = self.attr_f(&args[0], "'nroot")?;
                if deg < 2 {
                    return Err(Diagnostic::new(DiagCode::E9990, "'nroot exige grado n ≥ 2")
                        .with_context(self.ctx("'nroot")));
                }
                let f = self.attr_f(&args[1], "'nroot")?;
                let mode = self.attr_mode(&args[2], "'nroot")?;
                let nf = deg as i64 * f as i64;
                if nf > 255 {
                    return Err(Diagnostic::new(
                        DiagCode::E9990,
                        format!("nF = {} excede el byte de escala del IR (255)", nf),
                    )
                    .with_context(self.ctx("'nroot")));
                }
                if r.num.interval.lo < 0 {
                    return Err(Diagnostic::new(
                        DiagCode::E0602,
                        format!(
                            "la raíz N-ésima exige x ≥ 0; el intervalo [{} .. {}] incluye negativos",
                            fmt_val(r.num.interval.lo, r.num.scale),
                            fmt_val(r.num.interval.hi, r.num.scale)
                        ),
                    )
                    .help("demuestra x ≥ 0 por tipo/cota ('abs, potencias) o usa el universo Approx (pow)")
                    .with_context(self.ctx("'nroot")));
                }
                if (r.num.scale as i64) > nf {
                    return Err(Diagnostic::new(
                        DiagCode::E0203,
                        format!(
                            "escala destino insuficiente: la raíz N-ésima correctamente redondeada exige nF (= {}) ≥ escala(x) (= {})",
                            nf, r.num.scale
                        ),
                    )
                    .with_context(self.ctx("'nroot")));
                }
                // Unidad: exponentes MÚLTIPLOS de n → cocientes ([m^6]
                // con n=3 → [m^2]); de lo contrario exponentes
                // fraccionarios (E0402).
                let terms = r.num.unit.terms();
                if terms.iter().any(|(_, e)| e % deg as i32 != 0) {
                    return Err(Diagnostic::new(
                        DiagCode::E0402,
                        format!(
                            "'nroot({}) exige exponentes MÚLTIPLOS de {} en la unidad (p. ej. [m^6]→[m^2]); {} tendría exponentes fraccionarios",
                            deg, deg, r.num.unit
                        ),
                    )
                    .with_context(self.ctx("'nroot")));
                }
                let cocientes: Vec<(&str, i32)> =
                    terms.iter().map(|(n, e)| (n.as_str(), e / deg as i32)).collect();
                let unit = abada_domain::units::UnitVector::build(&cocientes);
                let rmode = match mode.as_str() {
                    "half_away" => abada_domain::rmode::RMode::HalfAway,
                    "floor" => abada_domain::rmode::RMode::Floor,
                    "ceiling" => abada_domain::rmode::RMode::Ceiling,
                    "truncate" => abada_domain::rmode::RMode::Truncate,
                    _ => abada_domain::rmode::RMode::HalfEven,
                };
                let n = num_nroot(&r.num, deg, f, rmode).map_err(|er| self.alg_err(er, "'nroot"))?;
                let n = Num { digits: n.digits, scale: n.scale, unit, interval: n.interval };
                self.notes.push(format!(
                    "{} > 'nroot({}, {}, {}) — raíz N-ésima DEMOSTRADA por paridad (sin empates: 2N par, r^n+(r+1)^n impar) (M19)",
                    self.ctx("'nroot"),
                    deg,
                    f,
                    mode
                ));
                Ok(Sig::Val(ValSig { dims: r.dims.clone(), num: n, flex_unit: false }))
            }
            AttrName::Mod => {
                // M13 (O-4): módulo Ada exacto — r = x − m·⌊x/m⌋, signo del
                // divisor, |r| < |m|; escala común, SIN redondeo ni modo.
                if args.len() != 1 {
                    return Err(Diagnostic::new(DiagCode::E9990, "'mod(m) exige 1 argumento")
                        .with_context(self.ctx("'mod")));
                }
                if r.dims.is_some() {
                    return Err(Diagnostic::new(
                        DiagCode::E9990,
                        "'mod sobre matrices no soportado en M13 (solo escalares Exact)",
                    )
                    .with_context(self.ctx("'mod")));
                }
                let y = match self.infer(&args[0])? {
                    Sig::Val(v) => v,
                    _ => {
                        return Err(Diagnostic::new(DiagCode::E9990, "divisor no-valor")
                            .with_context(self.ctx("'mod")))
                    }
                };
                if y.dims.is_some() {
                    return Err(Diagnostic::new(
                        DiagCode::E9990,
                        "'mod exige divisor escalar (matriz no soportada en M13)",
                    )
                    .with_context(self.ctx("'mod")));
                }
                if r.num.unit != y.num.unit {
                    return Err(Diagnostic::new(
                        DiagCode::E0301,
                        format!("los vectores de unidades no coinciden: {} ≠ {}", r.num.unit, y.num.unit),
                    )
                    .with_context(self.ctx("'mod")));
                }
                if y.num.interval.contains_zero() && !self.in_checked {
                    return Err(Diagnostic::new(
                        DiagCode::E0601,
                        format!(
                            "el divisor tiene intervalo [{} .. {}], contiene al 0",
                            fmt_val(y.num.interval.lo, y.num.scale),
                            fmt_val(y.num.interval.hi, y.num.scale)
                        ),
                    )
                    .help("'mod no define x mod 0: acota el divisor o envuelve en checked")
                    .with_context(self.ctx("'mod")));
                }
                let n = if y.num.interval.contains_zero() {
                    // Dentro de checked: conservador — el residuo vive en
                    // (lo_m, hi_m) según el signo de m; m = 0 aborta en runtime.
                    let f = y.num.scale.max(r.num.scale);
                    let iv = y
                        .num
                        .interval
                        .align(y.num.scale, f)
                        .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "'mod"))?;
                    Num {
                        digits: needed_digits(iv.lo, iv.hi, f)
                            .ok_or_else(|| self.alg_err(AlgebraErr::DigitBudget { needed: 39 }, "'mod"))?,
                        scale: f,
                        unit: r.num.unit.clone(),
                        interval: iv,
                    }
                } else {
                    num_mod(&r.num, &y.num).map_err(|er| self.alg_err(er, "'mod"))?
                };
                self.notes.push(format!(
                    "{} > 'mod registrado (módulo Ada exacto, signo del divisor — M13)",
                    self.ctx("'mod")
                ));
                Ok(Sig::Val(ValSig { dims: r.dims.clone(), num: n, flex_unit: false }))
            }
            AttrName::Abs => {
                let n = num_abs(&r.num).map_err(|er| self.alg_err(er, "'abs"))?;
                Ok(Sig::Val(ValSig { dims: r.dims.clone(), num: n, flex_unit: false }))
            }
            AttrName::Transpose => match r.dims.clone() {
                Some((a, b)) => Ok(Sig::Val(ValSig {
                    dims: Some((b, a)),
                    num: r.num.clone(),
                    flex_unit: false,
                })),
                None => Err(Diagnostic::new(DiagCode::E9990, "'transpose exige matriz")
                    .with_context(self.ctx("'transpose"))),
            },
        }
    }

    fn infer_matrix_lit(&mut self, rows: &[Vec<Expr>]) -> Result<Sig, Diagnostic> {
        if rows.is_empty() || rows[0].is_empty() {
            return Err(Diagnostic::new(DiagCode::E9990, "matriz literal vacía")
                .with_context(self.ctx("matriz")));
        }
        let c = rows[0].len() as i64;
        let r = rows.len() as i64;
        let mut sigs = Vec::new();
        let mut fsigs: Vec<FSig> = Vec::new();
        let mut float_matrix = false;
        for row in rows {
            if row.len() as i64 != c {
                return Err(Diagnostic::new(DiagCode::E0401, "filas de longitud desigual en matriz literal")
                    .with_context(self.ctx("matriz")));
            }
            for el in row {
                match self.infer(el)? {
                    Sig::Val(v) if v.dims.is_none() => {
                        if float_matrix {
                            return Err(Diagnostic::new(
                                DiagCode::E0701,
                                "matriz literal con universos mezclados Exact/Approx (R4)",
                            )
                            .with_context(self.ctx("matriz")));
                        }
                        sigs.push(v);
                    }
                    Sig::FVal(f) if f.dims.is_none() => {
                        float_matrix = true;
                        fsigs.push(f);
                    }
                    _ => {
                        return Err(Diagnostic::new(DiagCode::E9990, "elemento de matriz no escalar")
                            .with_context(self.ctx("matriz")))
                    }
                }
            }
        }
        if float_matrix {
            if !sigs.is_empty() {
                return Err(Diagnostic::new(
                    DiagCode::E0701,
                    "matriz literal con universos mezclados Exact/Approx (R4)",
                )
                .with_context(self.ctx("matriz")));
            }
            let width = fsigs[0].width;
            let mut unit: Option<UnitVector> = None;
            for f in &fsigs {
                if f.width != width {
                    return Err(Diagnostic::new(
                        DiagCode::E0701,
                        format!("anchos Approx mezclados en la matriz literal: f{} y f{}", width, f.width),
                    )
                    .with_context(self.ctx("matriz")));
                }
                if !f.flex {
                    match &unit {
                        None => unit = Some(f.unit.clone()),
                        Some(u) if *u != f.unit => {
                            return Err(Diagnostic::new(
                                DiagCode::E0301,
                                format!("elementos con unidades distintas: {} ≠ {}", f.unit, u),
                            )
                            .with_context(self.ctx("matriz")))
                        }
                        _ => {}
                    }
                }
            }
            let unit = unit.unwrap_or_else(UnitVector::dimensionless);
            return Ok(Sig::FVal(FSig {
                dims: Some((DimExpr::konst(r), DimExpr::konst(c))),
                width,
                unit,
                flex: false,
            }));
        }
        // Escala común y unidad común (el sufijo de un elemento fija la unidad).
        let scale = sigs.iter().map(|s| s.num.scale).max().unwrap();
        let mut unit: Option<UnitVector> = None;
        for s in &sigs {
            if !s.flex_unit {
                match &unit {
                    None => unit = Some(s.num.unit.clone()),
                    Some(u) => {
                        if *u != s.num.unit {
                            return Err(Diagnostic::new(
                                DiagCode::E0301,
                                format!("elementos con unidades distintas: {} ≠ {}", s.num.unit, u),
                            )
                            .with_context(self.ctx("matriz")));
                        }
                    }
                }
            }
        }
        let unit = unit.unwrap_or_else(UnitVector::dimensionless);
        let mut lo = i128::MAX;
        let mut hi = i128::MIN;
        let mut digits = 1u8;
        for s in &sigs {
            let iv = s
                .num
                .interval
                .align(s.num.scale, scale)
                .ok_or_else(|| self.alg_err(AlgebraErr::Overflow, "matriz"))?;
            lo = lo.min(iv.lo);
            hi = hi.max(iv.hi);
            digits = digits.max(s.num.digits);
        }
        let needed = needed_digits(lo, hi, scale)
            .ok_or_else(|| self.alg_err(AlgebraErr::DigitBudget { needed: 39 }, "matriz"))?;
        digits = digits.max(needed);
        Ok(Sig::Val(ValSig {
            dims: Some((DimExpr::konst(r), DimExpr::konst(c))),
            num: Num { digits, scale, unit, interval: Interval { lo, hi } },
            flex_unit: false,
        }))
    }
}

/// Adopción de unidad para literales sin sufijo (P3): el sufijo del otro lado manda.
fn adopt_flex(va: &ValSig, vb: &ValSig) -> (Num, Num) {
    let mut na = va.num.clone();
    let mut nb = vb.num.clone();
    if va.flex_unit && !vb.flex_unit {
        na.unit = nb.unit.clone();
    } else if vb.flex_unit && !va.flex_unit {
        nb.unit = na.unit.clone();
    }
    (na, nb)
}

fn dim_mismatch_diag(ctx: &FnCtx<'_>, got: &DimExpr, want: &DimExpr, why: &str) -> Diagnostic {
    dim_diag(ctx, got, want, why, format!("{} ≠ {}", got, want))
}

fn dim_diag(ctx: &FnCtx<'_>, got: &DimExpr, want: &DimExpr, why: &str, msg: String) -> Diagnostic {
    let mut d = Diagnostic::new(DiagCode::E0401, format!("las dimensiones no se unifican: {}", msg))
        .note(format!("lado A: {}", got))
        .note(format!("lado B: {}", want));
    // Contraejemplo barato (D1): un valor concreto del parámetro que rompe la ecuación.
    let mut counter = String::new();
    for (p, _) in &want.coeffs {
        counter = format!("p. ej. {} = 8 → {} ≠ 3", p, p);
        break;
    }
    if !counter.is_empty() {
        d = d.note(counter);
    }
    d.help("revisa el orden de los operandos o las cotas genéricas")
        .with_context(ctx.ctx(why))
}

/// Unificación de dimensiones con ligadura de genéricos (D1, forma canónica).
pub fn unify_dim(
    p: &DimExpr,
    a: &DimExpr,
    bindings: &mut BTreeMap<String, i64>,
) -> Result<(), String> {
    for name in p.coeffs.keys() {
        if p.is_bare_param(name) && !bindings.contains_key(name) {
            if let Some(k) = a.konst_value() {
                bindings.insert(name.clone(), k);
                return Ok(());
            }
        }
    }
    let ps = p.substitute(bindings);
    let as_ = a.substitute(bindings);
    if ps == as_ {
        Ok(())
    } else {
        Err(format!("{} ≠ {}", ps, as_))
    }
}

/// Sustituye ligaduras en las dims de una firma (instanciación del retorno).
/// M10: ¿el tipo lleva el comodín de unidad `*`?
fn type_has_wild(t: &ResolvedType) -> bool {
    match t {
        ResolvedType::FReal { unit, .. } => unit.wild_pow().is_some(),
        ResolvedType::Mat { elem, .. } => type_has_wild(elem),
        _ => false,
    }
}

/// M10: sustituye el comodín `*` por la unidad ligada en todo el tipo.
fn subst_type_wild(t: &ResolvedType, bound: &UnitVector) -> ResolvedType {
    match t {
        ResolvedType::FReal { width, unit } => {
            ResolvedType::FReal { width: *width, unit: unit.substitute_wild(bound) }
        }
        ResolvedType::Mat { rows, cols, elem } => ResolvedType::Mat {
            rows: rows.clone(),
            cols: cols.clone(),
            elem: Box::new(subst_type_wild(elem, bound)),
        },
        other => other.clone(),
    }
}

/// M10: sustituye el comodín `*` en la firma de retorno.
fn subst_sig_wild(sig: &Sig, bound: &UnitVector) -> Sig {
    match sig {
        Sig::FVal(f) => Sig::FVal(FSig { unit: f.unit.substitute_wild(bound), ..f.clone() }),
        other => other.clone(),
    }
}

pub fn substitute_sig(sig: &Sig, b: &BTreeMap<String, i64>) -> Sig {
    match sig {
        Sig::FVal(f) => Sig::FVal(FSig {
            dims: f.dims.as_ref().map(|(r, c)| (r.substitute(b), c.substitute(b))),
            ..f.clone()
        }),
        Sig::Val(v) => Sig::Val(ValSig {
            dims: v.dims.as_ref().map(|(r, c)| (r.substitute(b), c.substitute(b))),
            num: v.num.clone(),
            flex_unit: v.flex_unit,
        }),
        Sig::Res(x) => Sig::Res(Box::new(substitute_sig(x, b))),
        Sig::Bool => Sig::Bool,
        Sig::Str(s) => Sig::Str(s.clone()),
        Sig::Char => Sig::Char,
        Sig::Iv(x) => Sig::Iv(x.clone()),
    }
}

/// Firma desde un tipo resuelto (intervalo = cota `where` o rango representable).
pub fn sig_of_type(t: &ResolvedType) -> Sig {
    match t {
        ResolvedType::CStr => Sig::Str(String::new()),
        ResolvedType::Char => Sig::Char,
        // M43: la anotación `intervalo` solo fija el KIND — la escala y el
        // rango son propiedad del valor inferido.
        ResolvedType::Iv { unit } => Sig::Iv(IvSig {
            iv: Interval { lo: -1, hi: 1 },
            scale: 0,
            digits: 0,
            unit: unit.clone().unwrap_or_else(abada_domain::units::UnitVector::dimensionless),
            flex: false,
        }),
        ResolvedType::Dec(info) => Sig::Val(ValSig {
            dims: None,
            num: Num {
                digits: info.ty.digits,
                scale: info.ty.scale,
                unit: info.ty.unit.clone(),
                interval: info
                    .range
                    .unwrap_or_else(|| Num::representable_of(info.ty.digits, info.ty.scale)),
            },
            flex_unit: false,
        }),
        ResolvedType::Mat { rows, cols, elem } => {
            match sig_of_type(elem) {
                Sig::Val(v) => {
                    Sig::Val(ValSig { dims: Some((rows.clone(), cols.clone())), num: v.num, flex_unit: false })
                }
                Sig::FVal(f) => Sig::FVal(FSig {
                    dims: Some((rows.clone(), cols.clone())),
                    ..f
                }),
                _ => Sig::Val(ValSig {
                    dims: Some((rows.clone(), cols.clone())),
                    num: Num {
                        digits: 1,
                        scale: 0,
                        unit: UnitVector::dimensionless(),
                        interval: Interval::zero(),
                    },
                    flex_unit: false,
                }),
            }
        }
        ResolvedType::FReal { width, unit } => Sig::FVal(FSig {
            dims: None,
            width: *width,
            unit: unit.clone(),
            flex: false,
        }),
        ResolvedType::Res(t) => Sig::Res(Box::new(sig_of_type(t))),
        ResolvedType::Fuente(_) | ResolvedType::Boolean => Sig::Val(ValSig {
            dims: None,
            num: Num {
                digits: 1,
                scale: 0,
                unit: UnitVector::dimensionless(),
                interval: Interval::zero(),
            },
            flex_unit: true,
        }),
    }
}

/// Firma de un literal (usado por `env` para constantes).
pub fn literal_sig(
    lit: LitNum,
    suffix: &Option<UnitTerms>,
    env: &Env,
) -> Result<Sig, Diagnostic> {
    let uv = match suffix {
        None => UnitVector::dimensionless(),
        Some(t) => env.expand_owned(t)?,
    };
    let num = Num::from_literal(lit.m, lit.s, uv).map_err(|e| match e {
        AlgebraErr::DigitBudget { needed } => Diagnostic::new(
            DiagCode::E0102,
            format!("el literal requiere {} dígitos > 38", needed),
        ),
        _ => Diagnostic::new(DiagCode::E0102, "literal fuera de rango"),
    })?;
    Ok(Sig::Val(ValSig { dims: None, num, flex_unit: suffix.is_none() }))
}

/// Extrae el `ValSig` de una firma (Res se desempaca; Bool → marcador flex).
pub fn sig_val(sig: &Sig) -> ValSig {
    match sig {
        Sig::Val(v) => v.clone(),
        // M43: marcador neutro — el intervalo no se materializa como ValSig.
        Sig::Iv(_) | Sig::Str(_) | Sig::Char => ValSig {
            dims: None,
            num: Num {
                digits: 1,
                scale: 0,
                unit: UnitVector::dimensionless(),
                interval: Interval::zero(),
            },
            flex_unit: false,
        },
        Sig::FVal(_) => ValSig {
            dims: None,
            num: Num {
                digits: 1,
                scale: 0,
                unit: UnitVector::dimensionless(),
                interval: Interval::zero(),
            },
            flex_unit: true,
        },
        Sig::Res(x) => sig_val(x),
        Sig::Bool => ValSig {
            dims: None,
            num: Num {
                digits: 1,
                scale: 0,
                unit: UnitVector::dimensionless(),
                interval: Interval::zero(),
            },
            flex_unit: true,
        },
    }
}

/// Rango declarado de un tipo resuelto (para acumuladores y frontera).
pub fn declared_interval(t: &ResolvedType) -> Interval {
    if matches!(t, ResolvedType::CStr) {
        return Interval::zero();
    }
    match t {
        ResolvedType::Dec(info) => info
            .range
            .unwrap_or_else(|| Num::representable_of(info.ty.digits, info.ty.scale)),
        ResolvedType::Mat { elem, .. } => declared_interval(elem),
        ResolvedType::Res(inner) => declared_interval(inner),
        _ => Interval { lo: i128::MIN, hi: i128::MAX },
    }
}

/// Conteo de iteraciones de un `for` (usado por `check` para §4.3).
pub fn for_bound_count(to: &ForBound, from: i64, bounds: &BTreeMap<String, (i64, i64)>) -> Option<i64> {
    let hi = match to {
        ForBound::Num(n) => *n,
        ForBound::Param(p) => bounds.get(p)?.1,
    };
    hi.checked_sub(from)?.checked_add(1)
}

/// M25 — identidad de expresiones shallow para dot: el MISMO identificador
/// en ambos argumentos (dot(v, v) ≥ 0). Espejo del check de infer_bin.
fn mismo_ident(a: &Expr, b: &Expr) -> bool {
    matches!((&a.kind, &b.kind), (ExprKind::Ident(x), ExprKind::Ident(y)) if x == y)
}
