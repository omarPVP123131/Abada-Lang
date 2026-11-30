//! Entorno del checker: unidades expandidas, tipos resueltos y firmas de funciones.
//! La resolución expande unidades derivadas **en orden de declaración** (`J = N·m`
//! consume el `N` ya declarado) y consume las cotas `where` como demostraciones.

use std::collections::BTreeMap;

use crate::domain::decimal::DecimalType;
use crate::domain::diag::{DiagCode, Diagnostic};
use crate::domain::dims::DimExpr;
use crate::domain::interval::{needed_digits, Interval};
use crate::domain::units::UnitVector;
use crate::lang::ast::{GenericParam, LitNum, Module, TypeExpr};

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
}

impl ResolvedType {
    /// Nombre legible para diagnósticos.
    pub fn show(&self) -> String {
        match self {
            Self::Dec(i) => {
                let base = format!("Decimal<{}, {}>", i.ty.digits, i.ty.scale);
                if i.ty.unit.is_dimensionless() {
                    base
                } else {
                    format!("{}[{}]", base, i.ty.unit)
                }
            }
            Self::Mat { rows, cols, elem } => {
                format!("Matrix<{}, {}, {}>", rows, cols, elem.show())
            }
            Self::Res(t) => format!("Result<{}>", t.show()),
            Self::Fuente(t) => format!("Fuente<{}>", t.show()),
            Self::Boolean => "Boolean".to_string(),
            Self::CStr => "CStr".to_string(),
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
#[derive(Clone, Debug)]
pub struct FnInfo {
    pub name: String,
    pub export: bool,
    pub generics: Vec<GenericParam>,
    pub params: Vec<(String, ResolvedType)>,
    pub ret: ResolvedType,
    pub ret_tpl: crate::app::infer::Sig,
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
            let sig = crate::app::infer::literal_sig(c.value, &None, &env)
                .map_err(|d| d.with_context(format!("{} > const {}", m.name, c.name)))?;
            crate::app::assign::assignable_val(&sig_val_of(&sig), &rty, crate::app::assign::Wrap::None)
                .map_err(|d| d.with_context(format!("{} > const {}", m.name, c.name)))?;
            env.consts.insert(c.name.clone(), rty);
        }

        // 4. Funciones: firma resuelta + plantilla de retorno.
        for f in &m.functions {
            let fname = f.name.clone();
            let mut params = Vec::new();
            for (pn, pt) in &f.params {
                let r = env.resolve_type(pt).map_err(|d| d.with_context(format!("{} > fn {} > param {}", m.name, fname, pn)))?;
                if matches!(r, ResolvedType::CStr) {
                    return Err(Diagnostic::new(
                        DiagCode::E9990,
                        format!("parámetro CStr no soportado en M12: la cadena de frontera solo como RETORNO ({} en {})", pn, fname),
                    )
                    .with_context(format!("{} > fn {}", m.name, fname)));
                }
                params.push((pn.clone(), r));
            }
            let ret = env.resolve_type(&f.ret).map_err(|d| d.with_context(format!("{} > fn {} > return", m.name, fname)))?;
            let ret_tpl = crate::app::infer::sig_of_type(&ret);
            if env.fns.contains_key(&fname) {
                return Err(Diagnostic::new(DiagCode::E9990, format!("función duplicada: {}", fname))
                    .with_context(format!("{} > fn {}", m.name, fname)));
            }
            env.fns.insert(
                fname.clone(),
                FnInfo { name: fname, export: f.export, generics: f.generics.clone(), params, ret, ret_tpl },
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
            TypeExpr::Named(n) => self.types.get(n).cloned().ok_or_else(|| {
                Diagnostic::new(DiagCode::E9990, format!("tipo desconocido: {}", n))
            }),
        }
    }
}

/// Alinea las cotas `where` a la escala del tipo (exactas por construcción).
fn align_range(lo: LitNum, hi: LitNum, scale: u8) -> Result<Interval, Diagnostic> {
    let f = |x: &LitNum| -> Result<i128, Diagnostic> {
        if x.s == scale {
            Ok(x.m)
        } else if x.s < scale {
            crate::domain::interval::pow10((scale - x.s) as u32)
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

fn sig_val_of(sig: &crate::app::infer::Sig) -> crate::app::infer::ValSig {
    match sig {
        crate::app::infer::Sig::Val(v) => v.clone(),
        crate::app::infer::Sig::Str(_) => crate::app::infer::ValSig {
            dims: None,
            num: crate::domain::decimal::Num {
                digits: 1,
                scale: 0,
                unit: UnitVector::dimensionless(),
                interval: Interval::zero(),
            },
            flex_unit: false,
        },
        crate::app::infer::Sig::FVal(_) => crate::app::infer::ValSig {
            dims: None,
            num: crate::domain::decimal::Num {
                digits: 1,
                scale: 0,
                unit: UnitVector::dimensionless(),
                interval: Interval::zero(),
            },
            flex_unit: true,
        },
        crate::app::infer::Sig::Res(inner) => sig_val_of(inner),
        crate::app::infer::Sig::Bool => {
            // Solo ocurre con const booleana; el corpus no la usa.
            crate::app::infer::ValSig {
                dims: None,
                num: crate::domain::decimal::Num {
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
