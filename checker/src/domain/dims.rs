//! Solver de dimensiones matriciales — formas canónicas lineales, QF-LIA
//! (RFC-0002 §2.1, decisión D1).
//!
//! Toda expresión de dimensión se normaliza a un vector de coeficientes
//! enteros sobre parámetros + constante. Dos dimensiones unifican si y solo
//! si sus formas canónicas son idénticas; la igualdad estructural sustituye
//! a un solver SMT en v0.1 y produce contraejemplos baratos para E0401.

use std::collections::BTreeMap;

/// Expresión de dimensión en forma canónica: `constant + Σ coeff_i · param_i`.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct DimExpr {
    pub constant: i64,
    pub coeffs: BTreeMap<String, i64>,
}

impl DimExpr {
    /// Dimensión constante `c`.
    pub fn konst(c: i64) -> Self {
        Self { constant: c, coeffs: BTreeMap::new() }
    }

    /// Parámetro simbólico con coeficiente 1: `p`.
    pub fn param(name: &str) -> Self {
        let mut coeffs = BTreeMap::new();
        coeffs.insert(name.to_string(), 1);
        Self { constant: 0, coeffs }
    }

    /// Suma de expresiones.
    pub fn add(&self, o: &Self) -> Self {
        let mut r = self.clone();
        r.constant += o.constant;
        for (k, v) in &o.coeffs {
            *r.coeffs.entry(k.clone()).or_insert(0) += v;
        }
        r.coeffs.retain(|_, v| *v != 0);
        r
    }

    /// Resta de expresiones.
    pub fn sub(&self, o: &Self) -> Self {
        let mut r = self.clone();
        r.constant -= o.constant;
        for (k, v) in &o.coeffs {
            *r.coeffs.entry(k.clone()).or_insert(0) -= v;
        }
        r.coeffs.retain(|_, v| *v != 0);
        r
    }

    /// Multiplicación por constante entera.
    pub fn scaled(&self, c: i64) -> Self {
        let mut r = self.clone();
        r.constant *= c;
        for v in r.coeffs.values_mut() {
            *v *= c;
        }
        r
    }

    /// ¿Es exactamente el parámetro `name` a coeficiente 1 sin constante?
    pub fn is_bare_param(&self, name: &str) -> bool {
        self.constant == 0
            && self.coeffs.len() == 1
            && self.coeffs.get(name) == Some(&1)
    }

    /// Valor constante, si la forma no tiene parámetros.
    pub fn konst_value(&self) -> Option<i64> {
        if self.coeffs.is_empty() {
            Some(self.constant)
        } else {
            None
        }
    }

    /// Sustituye parámetros por constantes (instanciación genérica en llamada).
    pub fn substitute(&self, bindings: &BTreeMap<String, i64>) -> Self {
        let mut r = Self { constant: self.constant, coeffs: BTreeMap::new() };
        for (k, c) in &self.coeffs {
            match bindings.get(k) {
                Some(v) => r.constant += c * v,
                None => {
                    *r.coeffs.entry(k.clone()).or_insert(0) += c;
                }
            }
        }
        r.coeffs.retain(|_, v| *v != 0);
        r
    }

    /// Evalúa numéricamente con valores concretos de los parámetros (runtime M2).
    pub fn eval_with(&self, vals: &BTreeMap<String, i64>) -> Option<i64> {
        let mut r = self.constant;
        for (p, c) in &self.coeffs {
            r = r.checked_add(c.checked_mul(*vals.get(p)?)?)?;
        }
        Some(r)
    }

    /// Evalúa `(mínimo, máximo)` de la expresión bajo cotas de parámetros.
    /// Lineal en parámetros independientes → extremos en las esquinas del caja.
    /// `None` si algún parámetro carece de cotas (→ E0402 en el checker) o overflow.
    pub fn eval_bounds(&self, bounds: &BTreeMap<String, (i64, i64)>) -> Option<(i64, i64)> {
        let mut lo = self.constant;
        let mut hi = self.constant;
        for (p, c) in &self.coeffs {
            let b = bounds.get(p)?;
            let (a, b2) = if *c >= 0 { (b.0, b.1) } else { (b.1, b.0) };
            lo = lo.checked_add(c.checked_mul(a)?)?;
            hi = hi.checked_add(c.checked_mul(b2)?)?;
        }
        Some((lo, hi))
    }
}

impl std::fmt::Display for DimExpr {
    /// Formato canónico: `2·N + 1`, `3`, `N`.
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut parts: Vec<String> = Vec::new();
        for (k, v) in &self.coeffs {
            match *v {
                1 => parts.push(k.clone()),
                -1 => parts.push(format!("-{}", k)),
                c => parts.push(format!("{}·{}", c, k)),
            }
        }
        if self.constant != 0 || parts.is_empty() {
            parts.push(self.constant.to_string());
        }
        write!(f, "{}", parts.join(" + "))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forma_canonica_igualdad() {
        // 2·N + 1 construido de dos formas distintas unifica igual
        let a = DimExpr::param("N").scaled(2).add(&DimExpr::konst(1));
        let b = DimExpr::konst(1).add(&DimExpr::param("N").scaled(2));
        assert_eq!(a, b);
        assert_eq!(a.to_string(), "2·N + 1");
    }

    #[test]
    fn cotas_evaluan_extremos() {
        let e = DimExpr::param("N").scaled(2).add(&DimExpr::konst(1));
        let mut bounds = BTreeMap::new();
        bounds.insert("N".to_string(), (1i64, 1024i64));
        assert_eq!(e.eval_bounds(&bounds), Some((3, 2049)));
    }

    #[test]
    fn bare_param_detection() {
        assert!(DimExpr::param("N").is_bare_param("N"));
        assert!(!DimExpr::param("N").is_bare_param("M"));
        assert!(!DimExpr::konst(8).is_bare_param("N"));
    }
}
