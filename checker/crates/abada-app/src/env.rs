//! Entorno del checker: unidades expandidas, tipos resueltos y firmas de funciones.
//! La resolución expande unidades derivadas **en orden de declaración** (`J = N·m`
//! consume el `N` ya declarado) y consume las cotas `where` como demostraciones.

use std::collections::BTreeMap;

use abada_domain::decimal::DecimalType;
use abada_domain::diag::{DiagCode, Diagnostic, Span};
use abada_domain::dims::DimExpr;
use abada_domain::interval::{needed_digits, Interval};
use abada_domain::units::UnitVector;
use abada_lang::ast::{Expr, ExprKind, GenericParam, LitNum, Module, TypeExpr};

/// Tipo decimal resuelto: algebra del dominio + cota `where` como intervalo demostrado.
#[derive(Clone, Debug)]
pub struct DecimalInfo {
    pub ty: DecimalType,
    /// Cota `where` a la escala del tipo; `None` → rango representable.
    pub range: Option<Interval>,
}

/// Tipo resuelto (post-expansión de unidades y nombres).
#[derive(Clone, Debug)]
pub enum ResolvedType {
    Dec(DecimalInfo),
    Mat { rows: DimExpr, cols: DimExpr, elem: Box<ResolvedType> },
    Res(Box<ResolvedType>),
    Fuente(Box<ResolvedType>),
    Boolean,
    /// IEEE-754 (universo `Approx`): `width` ∈ {32, 64}, con unidades (§2.6).
    FReal { width: u8, unit: UnitVector },
    /// Cadena de frontera (M12, O-5): literales inmutables; ABI `const char *`.
    CStr,
    /// M50: `Char` — UN byte exacto de la frontera (0..255, universo Exact);
    /// ABI C `unsigned char`. No es numérico: `codigo()` es el puente.
    Char,
    /// M43: intervalo de primera clase (`intervalo` — anotación de retorno).
    /// M47: el intervalo con unidad opcional CONTRATADA en la anotación.
    Iv { unit: Option<UnitVector> },
}

impl ResolvedType {
    /// Nombre legible para diagnósticos.
    pub fn show(&self) -> String {
        match self {
            Self::Dec(i) => {
                let base = format!("Decimal<{}, {}>", i.ty.digits, i.ty.scale);
                let with_unit = if i.ty.unit.is_dimensionless() {
                    base
                } else {
                    format!("{}[{}]", base, i.ty.unit)
                };
                // O-7: la cota ES el contrato — show() la muestra siempre
                // (honestidad del byte: el hover/anotación dice exactamente
                // cuánto sabe el tipo, no solo su forma).
                match &i.range {
                    None => with_unit,
                    Some(iv) => format!(
                        "{} where {} .. {}",
                        with_unit,
                        abada_domain::decimal::fmt_val(iv.lo, i.ty.scale),
                        abada_domain::decimal::fmt_val(iv.hi, i.ty.scale)
                    ),
                }
            }
            Self::Mat { rows, cols, elem } => {
                format!("Matrix<{}, {}, {}>", rows, cols, elem.show())
            }
            Self::Res(t) => format!("Result<{}>", t.show()),
            Self::Fuente(t) => format!("Fuente<{}>", t.show()),
            Self::Boolean => "Boolean".to_string(),
            Self::CStr => "CStr".to_string(),
            Self::Char => "Char".to_string(),
            Self::Iv { unit } => match unit {
                None => "intervalo".to_string(),
                Some(u) => format!("intervalo[{}]", u),
            },
            Self::FReal { width, unit } => {
                if unit.is_dimensionless() {
                    format!("Approx{}", width)
                } else {
                    format!("Approx{}[{}]", width, unit)
                }
            }
        }
    }
}

/// Firma de función capturada en la declaración: params/ret resueltos y la
/// plantilla de retorno (dims simbólicas) para instanciar en llamadas.
/// M34 — propiedad nombrada con la firma YA resuelta (los parámetros a
/// `ResolvedType`); el cuerpo se conserva como `Expr` porque se infiere
/// en el contexto de CADA descarga (firma o call site).
#[derive(Clone, Debug)]
pub struct ResolvedProperty {
    pub name: String,
    pub params: Vec<(String, ResolvedType)>,
    pub body: Expr,
    pub span: Span,
}

/// M34 — contrato `ensures` listo para descargar: la propiedad RESUELTA
/// (autocontenida: cruza módulos con `inject_external`) + los argumentos
/// de instanciación (expresiones del contexto llamador).
#[derive(Clone, Debug)]
pub struct EnsuresItem {
    pub prop: String,
    pub params: Vec<(String, ResolvedType)>,
    pub body: Expr,
    pub span: Span,
    pub args: Vec<Expr>,
}

impl EnsuresItem {
    /// M49: ¿la cláusula (o el cuerpo de la propiedad) refiere `resultado`?
    /// Delega al walk de la cláusula fuente (abada-lang::ast).
    pub fn usa_resultado(&self) -> bool {
        // El walk completo está en ast::EnsuresClause; aquí replicamos la
        // pregunta sobre el item RESUELTO (body de la propiedad + args).
        let mut v = false;
        busca_resultado_env(&self.body, &mut v);
        for a in &self.args {
            busca_resultado_env(a, &mut v);
        }
        v
    }
}

/// Walk sobre Expr resuelta: ¿hay `Ident("resultado")`?
fn busca_resultado_env(e: &Expr, v: &mut bool) {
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
        ExprKind::All { body, .. } | ExprKind::Exists { body, .. } => busca_resultado_env(body, v),
        ExprKind::Neg(a) | ExprKind::Not(a) | ExprKind::Checked(a) | ExprKind::Saturate(a)
        | ExprKind::Assume(a) | ExprKind::Propagate(a) => busca_resultado_env(a, v),
        ExprKind::And(a, b) | ExprKind::Or(a, b) => {
            busca_resultado_env(a, v);
            busca_resultado_env(b, v);
        }
        ExprKind::Bin { lhs, rhs, .. } | ExprKind::Cmp { lhs, rhs, .. } => {
            busca_resultado_env(lhs, v);
            busca_resultado_env(rhs, v);
        }
        ExprKind::Pow { base, .. } => busca_resultado_env(base, v),
        ExprKind::Call { args, .. } => {
            for a in args {
                busca_resultado_env(a, v);
            }
        }
        ExprKind::Method { recv, args, .. } => {
            busca_resultado_env(recv, v);
            for a in args {
                busca_resultado_env(a, v);
            }
        }
        ExprKind::Index { recv, row, col } => {
            busca_resultado_env(recv, v);
            busca_resultado_env(row, v);
            busca_resultado_env(col, v);
        }
        ExprKind::Attr { recv, args, .. } => {
            busca_resultado_env(recv, v);
            for a in args {
                busca_resultado_env(a, v);
            }
        }
        ExprKind::MatrixLit(rows) => {
            for r in rows {
                for a in r {
                    busca_resultado_env(a, v);
                }
            }
        }
        ExprKind::Iv { lo, hi } => {
            busca_resultado_env(lo, v);
            busca_resultado_env(hi, v);
        }
    }
}

#[derive(Clone, Debug)]
pub struct FnInfo {
    pub name: String,
    pub export: bool,
    pub generics: Vec<GenericParam>,
    pub params: Vec<(String, ResolvedType)>,
    pub ret: ResolvedType,
    pub ret_tpl: crate::infer::Sig,
    /// M34: contratos `ensures` resueltos (propiedad + args de instanciación).
    pub ensures: Vec<EnsuresItem>,
    /// M45: cuerpo modelo (`return expr;` único) — None si la función no
    /// es derivable (let/for/while/if en el cuerpo). La derivación
    /// simbólica `f'deriv(p, …)` lo consume (abada-lang::deriv).
    pub body: Option<abada_lang::ast::Expr>,
}

impl FnInfo {
    /// Dims declaradas del retorno matricial (para instanciar en llamadas).
    pub fn ret_rows_marker(&self) -> Option<DimExpr> {
        match &self.ret {
            ResolvedType::Mat { rows, .. } => Some(rows.clone()),
            _ => None,
        }
    }
    pub fn ret_cols_marker(&self) -> Option<DimExpr> {
        match &self.ret {
            ResolvedType::Mat { cols, .. } => Some(cols.clone()),
            _ => None,
        }
    }
}

/// Entorno global del módulo.
pub struct Env {
    pub module: String,
    pub units: BTreeMap<String, UnitVector>,
    pub types: BTreeMap<String, ResolvedType>,
    pub consts: BTreeMap<String, ResolvedType>,
    /// M34: propiedades nombradas del módulo, firmas resueltas.
    pub properties: BTreeMap<String, ResolvedProperty>,
    pub fns: BTreeMap<String, FnInfo>,
    /// Funciones PRIVADAS de módulos importados (nombre → módulo): solo para
    /// el diagnóstico de calidad (§10) cuando el programa intenta llamarlas.
    pub hidden: BTreeMap<String, String>,
}

impl Env {
    /// Construye el entorno desde el módulo; primer error de declaración aborta.
    pub fn build(m: &Module) -> Result<Self, Diagnostic> {
        let mut env = Self {
            module: m.name.clone(),
            units: BTreeMap::new(),
            types: BTreeMap::new(),
            consts: BTreeMap::new(),
            properties: BTreeMap::new(),
            fns: BTreeMap::new(),
            hidden: BTreeMap::new(),
        };

        // 1. Unidades en orden de declaración (las derivadas consumen a las previas).
        for u in &m.units {
            let v = match &u.def {
                None => UnitVector::base(&u.name),
                Some(terms) => env.expand_owned(terms).map_err(|d| {
                    d.with_context(format!("{} > unit {}", m.name, u.name))
                })?,
            };
            if env.units.contains_key(&u.name) {
                return Err(Diagnostic::new(DiagCode::E9990, format!("unidad duplicada: {}", u.name))
                    .with_context(format!("{} > unit {}", m.name, u.name)));
            }
            env.units.insert(u.name.clone(), v);
        }

        // 2. Tipos nombrados.
        for t in &m.types {
            let r = env.resolve_type(&t.ty).map_err(|d| d.with_context(format!("{} > type {}", m.name, t.name)))?;
            if env.types.contains_key(&t.name) {
                return Err(Diagnostic::new(DiagCode::E9990, format!("tipo duplicado: {}", t.name))
                    .with_context(format!("{} > type {}", m.name, t.name)));
            }
            env.types.insert(t.name.clone(), r);
        }

        // 3. Constantes: literal verificado contra su tipo (R5/R6).
        for c in &m.consts {
            let rty = env.types.get(&c.ty).cloned().ok_or_else(|| {
                Diagnostic::new(DiagCode::E9990, format!("tipo desconocido: {}", c.ty))
                    .with_context(format!("{} > const {}", m.name, c.name))
            })?;
            let sig = crate::infer::literal_sig(c.value, &None, &env)
                .map_err(|d| d.with_context(format!("{} > const {}", m.name, c.name)))?;
            crate::assign::assignable_val(&sig_val_of(&sig), &rty, crate::assign::Wrap::None)
                .map_err(|d| d.with_context(format!("{} > const {}", m.name, c.name)))?;
            env.consts.insert(c.name.clone(), rty);
        }

        // 3.5 M34 — propiedades: firma resuelta + cuerpo validado como
        // UNA comparación (el solver de intervalos es la táctica; E0208 si
        // el cuerpo no es decidible por intervalos).
        for p in &m.properties {
            let ctx = format!("{} > property {}", m.name, p.name);
            if env.properties.contains_key(&p.name) {
                return Err(Diagnostic::new(
                    DiagCode::E0210,
                    format!("propiedad duplicada: `{}` (una propiedad se declara una vez por módulo)", p.name),
                )
                .with_span(p.span)
                .with_context(ctx));
            }
            // M49: el cuerpo admite and/or/not sobre comparaciones lineales
            // (la decisión recursiva prove_bool exige ambos / alguno / niega
            // — SOUND con intervalos conservadores). Lo demás sigue E0208.
            if !matches!(
                p.body.kind,
                ExprKind::Cmp { .. }
                    | ExprKind::And(..)
                    | ExprKind::Or(..)
                    | ExprKind::Not(..)
                    | ExprKind::All { .. }
                    | ExprKind::Exists { .. }
            ) {
                return Err(Diagnostic::new(
                    DiagCode::E0208,
                    format!(
                        "el cuerpo de la propiedad `{}` debe ser una comparación lineal (o and/or/not de comparaciones — M49): las propiedades se descargan por intervalos exactos",
                        p.name
                    ),
                )
                .with_span(p.body.span)
                .with_context(ctx));
            }
            let mut params = Vec::new();
            for (pn, pt) in &p.params {
                let r = env
                    .resolve_type(pt)
                    .map_err(|d| d.with_context(format!("{} > param {}", ctx, pn)))?;
                params.push((pn.clone(), r));
            }
            env.properties.insert(
                p.name.clone(),
                ResolvedProperty { name: p.name.clone(), params, body: p.body.clone(), span: p.span },
            );
        }

        // 4. Funciones: firma resuelta + plantilla de retorno.
        for f in &m.functions {
            let fname = f.name.clone();
            let mut params = Vec::new();
            for (pn, pt) in &f.params {
                let r = env.resolve_type(pt).map_err(|d| d.with_context(format!("{} > fn {} > param {}", m.name, fname, pn)))?;
                // M49: el parámetro CStr es passthrough de frontera — la
                // cadena entra y sale EXACTA sin que el checker vea dentro.
                params.push((pn.clone(), r));
            }
            let ret = env.resolve_type(&f.ret).map_err(|d| d.with_context(format!("{} > fn {} > return", m.name, fname)))?;
            let ret_tpl = crate::infer::sig_of_type(&ret);
            // M34 — cláusulas `ensures`: la propiedad se resuelve contra
            // las propiedades DE ESTE módulo (E0206 desconocida, E0207
            // aridad); el EnsuresItem es autocontenido y viaja con la
            // firma exportada (inject_external) hasta cada call site.
            let mut ensures = Vec::new();
            for c in &f.ensures {
                let ctx = format!("{} > fn {} > ensures {}", m.name, fname, c.prop);
                let p = env.properties.get(&c.prop).ok_or_else(|| {
                    Diagnostic::new(
                        DiagCode::E0206,
                        format!(
                            "propiedad desconocida: `{}` — declárala en este módulo con `property {}(…): …;`",
                            c.prop, c.prop
                        ),
                    )
                    .with_span(c.span)
                    .with_context(ctx.clone())
                })?;
                if p.params.len() != c.args.len() {
                    return Err(Diagnostic::new(
                        DiagCode::E0207,
                        format!(
                            "la propiedad `{}` exige {} argumento(s) y la cláusula ensures pasa {}",
                            c.prop,
                            p.params.len(),
                            c.args.len()
                        ),
                    )
                    .with_span(c.span)
                    .with_context(ctx));
                }
                // M49: `resultado` solo liga a un retorno escalar Exact —
                // el error estático E0211 evita el NoDemostrable silencioso.
                let ret_res = env.resolve_type(&f.ret).map_err(|d| d.with_context(format!("{} > fn {} > return", m.name, fname)))?;
                if c.usa_resultado(&p.body)
                    && !matches!(ret_res, crate::env::ResolvedType::Dec(_))
                {
                    return Err(Diagnostic::new(
                        DiagCode::E0211,
                        format!(
                            "la cláusula `ensures {}` refiere `resultado` pero el retorno de `{}` no es un escalar Exact (Decimal/Int): la postcondición solo se descarga sobre valores con intervalos",
                            c.prop, fname
                        ),
                    )
                    .with_span(c.span)
                    .with_context(format!("{} > fn {}", m.name, fname)));
                }
                ensures.push(EnsuresItem {
                    prop: c.prop.clone(),
                    params: p.params.clone(),
                    body: p.body.clone(),
                    span: c.span,
                    args: c.args.clone(),
                });
            }
            if env.fns.contains_key(&fname) {
                return Err(Diagnostic::new(DiagCode::E9990, format!("función duplicada: {}", fname))
                    .with_context(format!("{} > fn {}", m.name, fname)));
            }
            env.fns.insert(
                fname.clone(),
                FnInfo { name: fname, export: f.export, generics: f.generics.clone(), params, ret, ret_tpl, ensures, body: abada_lang::deriv::modelo_de(f) },
            );
        }

        Ok(env)
    }

    /// Expande términos simbólicos a un vector de unidades (recursión sobre declaradas).
    pub fn expand_terms(&self, terms: &[(&str, i32)]) -> Result<UnitVector, Diagnostic> {
        self.expand_owned(&terms.iter().map(|(k, v)| ((*k).to_string(), *v)).collect::<Vec<_>>())
    }

    /// Versión con términos ya poseídos (usada por `infer` y `env`).
    pub fn expand_owned(&self, terms: &[(String, i32)]) -> Result<UnitVector, Diagnostic> {
        let mut v = UnitVector::dimensionless();
        for (name, e) in terms {
            // M10: el comodín `*` NO es una unidad declarable — viaja
            // simbólico en el vector y se liga en cada llamada.
            if name == "*" {
                let w = UnitVector::base("*").pow(*e);
                v = if *e >= 0 { v.mul(&w) } else { v.div(&w.pow(-1)) };
                continue;
            }
            let u = self.units.get(name).ok_or_else(|| {
                Diagnostic::new(DiagCode::E0301, format!("unidad desconocida: {}", name))
            })?;
            v = if *e >= 0 { v.mul(&u.pow(*e)) } else { v.div(&u.pow(-(*e))) };
        }
        Ok(v)
    }

    /// Resuelve una expresión de tipo a `ResolvedType`.
    pub fn resolve_type(&self, te: &TypeExpr) -> Result<ResolvedType, Diagnostic> {
        match te {
            TypeExpr::Decimal { digits, scale, unit, range } => {
                if scale > digits || *digits > 38 {
                    return Err(Diagnostic::new(
                        DiagCode::E0101,
                        format!("Decimal<{}, {}>: exige F ≤ D ≤ 38", digits, scale),
                    ));
                }
                let uv = match unit {
                    None => UnitVector::dimensionless(),
                    Some(t) => self.expand_owned(t)?,
                };
                let range = match range {
                    None => None,
                    Some((lo, hi)) => {
                        let iv = align_range(*lo, *hi, *scale)?;
                        // Las cotas where SON demostraciones: deben ser coherentes.
                        if iv.lo > iv.hi {
                            return Err(Diagnostic::new(DiagCode::E0201, "cota where invertida (lo > hi)"));
                        }
                        Some(iv)
                    }
                };
                Ok(ResolvedType::Dec(DecimalInfo {
                    ty: DecimalType { digits: *digits, scale: *scale, unit: uv },
                    range,
                }))
            }
            TypeExpr::Matrix { rows, cols, elem } => Ok(ResolvedType::Mat {
                rows: rows.clone(),
                cols: cols.clone(),
                elem: Box::new(self.resolve_type(elem)?),
            }),
            TypeExpr::Result(t) => Ok(ResolvedType::Res(Box::new(self.resolve_type(t)?))),
            TypeExpr::Fuente(t) => Ok(ResolvedType::Fuente(Box::new(self.resolve_type(t)?))),
            TypeExpr::Boolean => Ok(ResolvedType::Boolean),
            TypeExpr::CStr => Ok(ResolvedType::CStr),
            TypeExpr::Char => Ok(ResolvedType::Char),
            TypeExpr::Approx { width, unit } => {
                if *width != 32 && *width != 64 {
                    return Err(Diagnostic::new(
                        DiagCode::E0101,
                        format!("Approx{}: el ancho debe ser 32 o 64 (IEEE-754)", width),
                    ));
                }
                let uv = match unit {
                    None => UnitVector::dimensionless(),
                    Some(t) => self.expand_owned(t)?,
                };
                Ok(ResolvedType::FReal { width: *width, unit: uv })
            }
            TypeExpr::Iv { unit } => Ok(ResolvedType::Iv {
                unit: match unit {
                    None => None,
                    Some(t) => Some(self.expand_owned(t)?),
                },
            }),
            TypeExpr::Named(n) => match self.types.get(n) {
                Some(t) => Ok(t.clone()),
                // M43: el nombre builtin del intervalo de primera clase.
                None if n == "intervalo" => Ok(ResolvedType::Iv { unit: None }),
                None => Err(Diagnostic::new(
                    DiagCode::E9990,
                    format!("tipo desconocido: {}", n),
                )),
            },
        }
    }
}

/// Alinea las cotas `where` a la escala del tipo (exactas por construcción).
fn align_range(lo: LitNum, hi: LitNum, scale: u8) -> Result<Interval, Diagnostic> {
    let f = |x: &LitNum| -> Result<i128, Diagnostic> {
        if x.s == scale {
            Ok(x.m)
        } else if x.s < scale {
            abada_domain::interval::pow10((scale - x.s) as u32)
                .and_then(|p| x.m.checked_mul(p))
                .ok_or_else(|| Diagnostic::new(DiagCode::E0102, "cota where excede mantisa i128"))
        } else {
            Err(Diagnostic::new(
                DiagCode::E0201,
                format!("cota where con escala {} > escala del tipo {}", x.s, scale),
            ))
        }
    };
    Ok(Interval { lo: f(&lo)?, hi: f(&hi)? })
}

fn sig_val_of(sig: &crate::infer::Sig) -> crate::infer::ValSig {
    match sig {
        crate::infer::Sig::Val(v) => v.clone(),
        // M43: el intervalo no se materializa como ValSig (su firma vive en
        // Sig::Iv); este helper solo consume valores asignables.
        crate::infer::Sig::Iv(_) | crate::infer::Sig::Str(_) | crate::infer::Sig::Char => crate::infer::ValSig {
            dims: None,
            num: abada_domain::decimal::Num {
                digits: 1,
                scale: 0,
                unit: UnitVector::dimensionless(),
                interval: Interval::zero(),
            },
            flex_unit: false,
        },
        crate::infer::Sig::FVal(_) => crate::infer::ValSig {
            dims: None,
            num: abada_domain::decimal::Num {
                digits: 1,
                scale: 0,
                unit: UnitVector::dimensionless(),
                interval: Interval::zero(),
            },
            flex_unit: true,
        },
        crate::infer::Sig::Res(inner) => sig_val_of(inner),
        crate::infer::Sig::Bool => {
            // Solo ocurre con const booleana; el corpus no la usa.
            crate::infer::ValSig {
                dims: None,
                num: abada_domain::decimal::Num {
                    digits: 1,
                    scale: 0,
                    unit: UnitVector::dimensionless(),
                    interval: Interval::zero(),
                },
                flex_unit: true,
            }
        }
    }
}

/// Dígitos necesarios para una cota (helper compartido).
pub fn digits_for_interval(iv: Interval, scale: u8) -> Option<u8> {
    needed_digits(iv.lo, iv.hi, scale)
}

/// M6 — inyección de las firmas EXPORTADAS de los módulos importados en el
/// entorno del módulo principal. La comparación de tipos es ESTRUCTURAL
/// (`ResolvedType` resuelto por el entorno del módulo de origen: mismas
/// álgebras de unidades/dims/intervalos), así las llamadas cross-módulo
/// verifican igual que las locales. Las funciones con genéricos de dimensión
/// se omiten (limitación M6: genéricos solo intra-módulo); las privadas se
/// registran en `hidden` para el diagnóstico "es privada del módulo X".
pub fn inject_external(env: &mut Env, dep: &Env) {
    for (name, info) in &dep.fns {
        if env.fns.contains_key(name) {
            continue; // el módulo principal manda (sombra local)
        }
        if !info.export {
            // Privada del módulo (R9) → solo existe para el diagnóstico
            // de calidad "no accesible desde fuera".
            env.hidden.insert(name.clone(), dep.module.clone());
            continue;
        }
        // M8: los exports GENÉRICOS también cruzan la frontera — la firma
        // viaja con sus GenericParam (nombre + cota) intactos y las cotas
        // del callee se contrastan en cada llamada (infer_call).
        let own = info.clone();
        env.fns.insert(name.clone(), own);
    }
}
