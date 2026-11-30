//! Álgebra de unidades: vectores dispersos de exponentes enteros (RFC-0002 §5).
//!
//! Las unidades derivadas se almacenan **ya expandidas** a la declaración
//! (`N = kg·m·s^-2`), de modo que la igualdad de vectores es igualdad
//! estructural — exactamente la factorización única que hace trivial la
//! verificación de suma/resta (E0301).

use std::collections::BTreeMap;
use std::fmt;

/// Vector disperso de exponentes enteros sobre unidades base.
/// Los términos con exponente 0 se descartan en toda operación (forma canónica).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct UnitVector {
    exps: BTreeMap<String, i32>,
}

impl UnitVector {
    /// ¿Contiene el pseudo-unit comodín `*` (M10)? Con qué exponente.
    pub fn wild_pow(&self) -> Option<i32> {
        self.exps.get("*").copied()
    }

    /// Sustituye el comodín `*` por la unidad ligada `bound`: `[*^k]` →
    /// `bound^k` (el resto de la unidad — p. ej. `[*/s]` — se conserva).
    pub fn substitute_wild(&self, bound: &UnitVector) -> Self {
        match self.wild_pow() {
            None => self.clone(),
            Some(k) => {
                let mut rest = self.clone();
                rest.exps.remove("*");
                if k >= 0 { rest.mul(&bound.pow(k)) } else { rest.div(&bound.pow(-k)) }
            }
        }
    }
}

impl UnitVector {
    /// El vector nulo: magnitud adimensional (escalar puro).
    pub fn dimensionless() -> Self {
        Self { exps: BTreeMap::new() }
    }

    /// Unidad base simple: `name^1`.
    pub fn base(name: &str) -> Self {
        let mut exps = BTreeMap::new();
        exps.insert(name.to_string(), 1);
        Self { exps }
    }

    /// Construye un vector desde pares `(unidad, exponente)`.
    /// Los nombres se tratan como unidades ya declaradas (la expansión de
    /// derivadas la hace el entorno; ver `app::env`).
    pub fn build(terms: &[(&str, i32)]) -> Self {
        let mut exps: BTreeMap<String, i32> = BTreeMap::new();
        for (name, e) in terms {
            *exps.entry((*name).to_string()).or_insert(0) += e;
        }
        exps.retain(|_, v| *v != 0);
        Self { exps }
    }

    /// Producto de unidades: suma de vectores de exponentes.
    pub fn mul(&self, o: &Self) -> Self {
        let mut exps = self.exps.clone();
        for (k, v) in &o.exps {
            *exps.entry(k.clone()).or_insert(0) += v;
        }
        exps.retain(|_, v| *v != 0);
        Self { exps }
    }

    /// Cociente de unidades: resta de vectores de exponentes.
    pub fn div(&self, o: &Self) -> Self {
        let mut exps = self.exps.clone();
        for (k, v) in &o.exps {
            *exps.entry(k.clone()).or_insert(0) -= v;
        }
        exps.retain(|_, v| *v != 0);
        Self { exps }
    }

    /// Potencia entera: escala de todos los exponentes.
    pub fn pow(&self, n: i32) -> Self {
        let mut exps = self.exps.clone();
        for v in exps.values_mut() {
            *v *= n;
        }
        exps.retain(|_, v| *v != 0);
        Self { exps }
    }

    /// ¿Representa una magnitud adimensional?
    pub fn is_dimensionless(&self) -> bool {
        self.exps.is_empty()
    }

    /// Términos en orden canónico (para diagnósticos y testing).
    pub fn terms(&self) -> Vec<(String, i32)> {
        self.exps.iter().map(|(k, v)| (k.clone(), *v)).collect()
    }
}

impl fmt::Display for UnitVector {
    /// Formato canónico: `kg·m·s^-2`; adimensional → `1`.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.exps.is_empty() {
            return write!(f, "1");
        }
        let parts: Vec<String> = self
            .exps
            .iter()
            .map(|(k, v)| {
                if *v == 1 {
                    k.clone()
                } else {
                    format!("{}^{}", k, v)
                }
            })
            .collect();
        write!(f, "{}", parts.join("·"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newton_se_factoriza_en_base() {
        // N = kg·m·s^-2
        let n = UnitVector::build(&[("kg", 1), ("m", 1), ("s", -2)]);
        let manual = UnitVector::build(&[("s", -2), ("kg", 1), ("m", 1)]);
        assert_eq!(n, manual);
    }

    #[test]
    fn producto_division_y_cancelacion() {
        let eur = UnitVector::base("EUR");
        let fx = UnitVector::build(&[("USD", 1), ("EUR", -1)]);
        let producto = eur.mul(&fx);
        assert_eq!(producto, UnitVector::base("USD"));
        assert_eq!(eur.div(&eur), UnitVector::dimensionless());
    }

    #[test]
    fn potencia_y_trabajo() {
        let n = UnitVector::build(&[("kg", 1), ("m", 1), ("s", -2)]);
        let j = n.mul(&UnitVector::base("m"));
        assert_eq!(j, UnitVector::build(&[("kg", 1), ("m", 2), ("s", -2)]));
        assert_eq!(j.pow(2), UnitVector::build(&[("kg", 2), ("m", 4), ("s", -4)]));
    }

    #[test]
    fn display_canonico() {
        let n = UnitVector::build(&[("kg", 1), ("m", 1), ("s", -2)]);
        assert_eq!(n.to_string(), "kg·m·s^-2");
        assert_eq!(UnitVector::dimensionless().to_string(), "1");
    }
}
