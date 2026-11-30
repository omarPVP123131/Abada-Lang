//! Álgebra de escalas `Decimal<D,F>` — enteros escalados por potencias de 10
//! (RFC-0002 §3, decisiones D3 y §3.1–§3.6).
//!
//! Representación: valor = `m · 10^-F`, `|m| < 10^D`, con `F ≤ D ≤ 38`
//! (`i64`/`i128` en runtime; aquí `i128` como presupuesto máximo).
//!
//! Errata corregida respecto a RFC-0002 §3.1 v0.1: la magnitud máxima
//! representable es `(10^D − 1) · 10^−F` (no `(10^(D−F) − 1) · 10^−F`).
//! Detectada al implementar M0; el RFC se actualiza en paralelo.

use super::interval::{
    ceil_div, div_round_int, floor_div, needed_digits, pow10, Interval, BUDGET_DIGITS,
};
use super::units::UnitVector;

/// Errores de las álgebras numéricas: el checker los traduce a diagnósticos
/// E0xxx con contexto (spans, notas, sugerencias).
#[derive(Clone, Debug)]
pub enum AlgebraErr {
    /// Vectores de unidades distintos en una operación que exige igualdad (→ E0301).
    UnitsMismatch { got: UnitVector, want: UnitVector },
    /// El `D` inferido excede el presupuesto de 38 dígitos (→ E0102).
    DigitBudget { needed: u32 },
    /// El intervalo del divisor contiene al cero (→ E0601 si no hay `checked`).
    DivisorMayBeZero,
    /// Overflow de mantisa `i128` en una operación intermedia (→ E0102).
    Overflow,
}

/// Tipo exacto declarado: `Decimal<D, F>[U]`.
#[derive(Clone, Debug)]
pub struct DecimalType {
    pub digits: u8,
    pub scale: u8,
    pub unit: UnitVector,
}

/// Firma numérica inferida de una expresión: tipo + intervalo demostrado.
#[derive(Clone, Debug)]
pub struct Num {
    pub digits: u8,
    pub scale: u8,
    pub unit: UnitVector,
    pub interval: Interval,
}

impl Num {
    /// Firma de un literal decimal exacto (RFC-0002 §3.2):
    /// `D = dígitos enteros (mínimo 1) + F`. El literal jamás es flotante.
    pub fn from_literal(m: i128, scale: u8, unit: UnitVector) -> Result<Self, AlgebraErr> {
        let intd = super::interval::int_digits_of(m, scale);
        let total = intd + scale as u32;
        if total > BUDGET_DIGITS {
            return Err(AlgebraErr::DigitBudget { needed: total });
        }
        Ok(Self { digits: total as u8, scale, unit, interval: Interval::point(m) })
    }

    /// Rango representable del tipo: `±(10^D − 1) · 10^−F` (errata §3.1 corregida).
    pub fn representable(&self) -> Interval {
        let m = pow10(self.digits as u32).map(|p| p - 1).unwrap_or(i128::MAX);
        Interval { lo: -m, hi: m }
    }

    /// Rango representable para un tipo declarado (helper estático).
    /// La mantisa máxima es ±(10^D − 1) a la escala F del tipo (errata §3.1 corregida).
    pub fn representable_of(digits: u8, _scale: u8) -> Interval {
        let m = pow10(digits as u32).map(|p| p - 1).unwrap_or(i128::MAX);
        Interval { lo: -m, hi: m }
    }
}

fn require_same_unit(a: &Num, b: &Num) -> Result<(), AlgebraErr> {
    if a.unit == b.unit {
        Ok(())
    } else {
        Err(AlgebraErr::UnitsMismatch { got: b.unit.clone(), want: a.unit.clone() })
    }
}

/// Suma exacta (RFC-0002 §3.3): escala `max(F)`, `D = max(D−F) + 1 (acarreo) + F`,
/// intervalo suma. Exige igualdad de unidades (E0301).
pub fn num_add(a: &Num, b: &Num) -> Result<Num, AlgebraErr> {
    require_same_unit(a, b)?;
    let scale = a.scale.max(b.scale);
    let ia = a.interval.align(a.scale, scale).ok_or(AlgebraErr::Overflow)?;
    let ib = b.interval.align(b.scale, scale).ok_or(AlgebraErr::Overflow)?;
    let iv = ia.add(ib).ok_or(AlgebraErr::Overflow)?;
    let intd = ((a.digits - a.scale) as u16).max((b.digits - b.scale) as u16) + 1;
    let total = intd + scale as u16;
    if total > BUDGET_DIGITS as u16 {
        return Err(AlgebraErr::DigitBudget { needed: total as u32 });
    }
    Ok(Num { digits: total as u8, scale, unit: a.unit.clone(), interval: iv })
}

/// Resta exacta: mismas reglas de escala/dígitos, intervalo diferencia.
pub fn num_sub(a: &Num, b: &Num) -> Result<Num, AlgebraErr> {
    require_same_unit(a, b)?;
    let scale = a.scale.max(b.scale);
    let ia = a.interval.align(a.scale, scale).ok_or(AlgebraErr::Overflow)?;
    let ib = b.interval.align(b.scale, scale).ok_or(AlgebraErr::Overflow)?;
    let iv = ia.sub(ib).ok_or(AlgebraErr::Overflow)?;
    let intd = ((a.digits - a.scale) as u16).max((b.digits - b.scale) as u16) + 1;
    let total = intd + scale as u16;
    if total > BUDGET_DIGITS as u16 {
        return Err(AlgebraErr::DigitBudget { needed: total as u32 });
    }
    Ok(Num { digits: total as u8, scale, unit: a.unit.clone(), interval: iv })
}

/// Multiplicación exacta (RFC-0002 §3.4): `Decimal<D1,F1> × Decimal<D2,F2> →
/// Decimal<D1+D2, F1+F2>`, sujeto al presupuesto de dígitos (E0102).
/// Unidades: suma de vectores. Intervalo: producto de fronteras.
pub fn num_mul(a: &Num, b: &Num) -> Result<Num, AlgebraErr> {
    let total = a.digits as u16 + b.digits as u16;
    if total > BUDGET_DIGITS as u16 {
        return Err(AlgebraErr::DigitBudget { needed: total as u32 });
    }
    let iv = a.interval.mul(b.interval).ok_or(AlgebraErr::Overflow)?;
    Ok(Num {
        digits: total as u8,
        scale: a.scale + b.scale, // ≤ D1+D2 ≤ 38 por el chequeo anterior
        unit: a.unit.mul(&b.unit),
        interval: iv,
    })
}

/// M25 — identidad de expresiones: x·x es un CUADRADO y su imagen es ≥ 0.
/// El producto de fronteras de num_mul incluye el combo cruzado lo·hi,
/// que puede ser NEGATIVO (por eso M17/M20 necesitaban 'abs sobre los
/// cuadrados); el cuadrado JAMÁS lo es: la imagen de t ↦ t² sobre
/// [lo, hi] es [lo², hi²] (lo ≥ 0), [hi², lo²] (hi ≤ 0) o
/// [0, max(|lo|,|hi|)²] (straddle). Jubila dot(v, v)'abs y (th·th)'abs:
/// Σx² ≥ 0 queda DEMOSTRADO por identidad, no documentado por 'abs.
pub fn num_square(a: &Num) -> Result<Num, AlgebraErr> {
    let total = a.digits as u16 * 2;
    if total > BUDGET_DIGITS as u16 {
        return Err(AlgebraErr::DigitBudget { needed: total as u32 });
    }
    let (lo, hi) = (a.interval.lo, a.interval.hi);
    let lo2 = lo.checked_mul(lo).ok_or(AlgebraErr::Overflow)?;
    let hi2 = hi.checked_mul(hi).ok_or(AlgebraErr::Overflow)?;
    let iv = if lo >= 0 {
        Interval { lo: lo2, hi: hi2 }
    } else if hi <= 0 {
        Interval { lo: hi2, hi: lo2 }
    } else {
        Interval { lo: 0, hi: lo2.abs().max(hi2.abs()) }
    };
    Ok(Num {
        digits: total as u8,
        scale: a.scale + a.scale,
        unit: a.unit.mul(&a.unit),
        interval: iv,
    })
}

/// Potencia entera `x^n` (RFC-0002 §3.4): `Decimal<n·D, n·F>`, presupuesto aplicado.
pub fn num_pow(a: &Num, n: u32) -> Result<Num, AlgebraErr> {
    if n == 0 {
        return Ok(Num {
            digits: 1,
            scale: 0,
            unit: UnitVector::dimensionless(),
            interval: Interval::point(1),
        });
    }
    let total = a.digits as u32 * n;
    if total > BUDGET_DIGITS {
        return Err(AlgebraErr::DigitBudget { needed: total });
    }
    let iv = a.interval.pow_exp(n).ok_or(AlgebraErr::Overflow)?;
    Ok(Num {
        digits: total as u8,
        scale: (a.scale as u32 * n) as u8, // n·F ≤ n·D ≤ 38
        unit: a.unit.pow(n as i32),
        interval: iv,
    })
}

/// Estrechamiento/ensanchamiento de escala `'round(F, modo)` (RFC-0002 §3.6).
/// Para el *intervalo* el redondeo de fronteras es siempre **hacia afuera**
/// (§4.2): el resultado sigue conteniendo a todos los valores posibles.
/// Los modos (`half_even`, …) afectan al valor en runtime; el checker solo
/// precisa la cota sound.
pub fn num_round(a: &Num, f_new: u8) -> Result<Num, AlgebraErr> {
    if f_new == a.scale {
        // No-op de escala: recalcula D (verificación, costo cero).
        let d = needed_digits(a.interval.lo, a.interval.hi, f_new)
            .ok_or(AlgebraErr::DigitBudget { needed: BUDGET_DIGITS + 1 })?;
        return Ok(Num { digits: d, scale: f_new, unit: a.unit.clone(), interval: a.interval });
    }
    if f_new > a.scale {
        // Ensanchamiento exacto: padding de ceros.
        let iv = a.interval.align(a.scale, f_new).ok_or(AlgebraErr::Overflow)?;
        let d = needed_digits(iv.lo, iv.hi, f_new)
            .ok_or(AlgebraErr::DigitBudget { needed: BUDGET_DIGITS + 1 })?;
        return Ok(Num { digits: d, scale: f_new, unit: a.unit.clone(), interval: iv });
    }
    // Estrechamiento: piso para `lo`, techo para `hi` (redondeo dirigido hacia afuera).
    let k = (a.scale - f_new) as u32;
    let p = pow10(k).ok_or(AlgebraErr::Overflow)?;
    let lo = floor_div(a.interval.lo, p).ok_or(AlgebraErr::Overflow)?;
    let hi = ceil_div(a.interval.hi, p).ok_or(AlgebraErr::Overflow)?;
    let d = needed_digits(lo, hi, f_new)
        .ok_or(AlgebraErr::DigitBudget { needed: BUDGET_DIGITS + 1 })?;
    Ok(Num { digits: d, scale: f_new, unit: a.unit.clone(), interval: Interval { lo, hi } })
}

/// División con política explícita `'div(y, F, modo)` (RFC-0002 §3.5).
/// Precondición demostrada: el intervalo del divisor excluye el 0 (E0601).
/// Un solo redondeo, hacia afuera en fronteras de intervalo; `D` recalculado.
pub fn num_div(
    a: &Num,
    b: &Num,
    f_out: u8,
    mode: crate::rmode::RMode,
) -> Result<Num, AlgebraErr> {
    if b.interval.contains_zero() {
        return Err(AlgebraErr::DivisorMayBeZero);
    }
    // Cociente a escala f_out: mantisa_q = (ma · 10^(f_out + Fb − Fa)) / mb
    let e = f_out as i64 + b.scale as i64 - a.scale as i64;
    let (mult_n, mult_d) = if e >= 0 {
        (pow10(e as u32).ok_or(AlgebraErr::Overflow)?, 1i128)
    } else {
        (1i128, pow10((-e) as u32).ok_or(AlgebraErr::Overflow)?)
    };
    // M22: intervalo MODE-AWARE (espejo de 'sqrt M17) — la imagen del
    // MODO sobre cada combo, no la unión [floor_lo, ceil_hi] de todos
    // los modos. Sound por monotonía (el racional extremo vive en un
    // combo y el redondeo es monótono) y EXACTO para el modo dado:
    // ceiling demuestra techos (⌈pc/100⌉ ∈ [1, 64] con pc ∈ [1, 6336]).
    let mut lo = i128::MAX;
    let mut hi = i128::MIN;
    for &ma in &[a.interval.lo, a.interval.hi] {
        let num = ma.checked_mul(mult_n).ok_or(AlgebraErr::Overflow)?;
        for &mb in &[b.interval.lo, b.interval.hi] {
            let den = mb.checked_mul(mult_d).ok_or(AlgebraErr::Overflow)?;
            let q = div_round_int(num, den, mode).ok_or(AlgebraErr::Overflow)?;
            lo = lo.min(q);
            hi = hi.max(q);
        }
    }
    let d = needed_digits(lo, hi, f_out)
        .ok_or(AlgebraErr::DigitBudget { needed: BUDGET_DIGITS + 1 })?;
    Ok(Num { digits: d, scale: f_out, unit: a.unit.div(&b.unit), interval: Interval { lo, hi } })
}

/// Módulo Ada exacto `x'mod(m)` (RFC-0002 §3.9, M13): r = x − m·⌊x/m⌋,
/// con el SIGNO DEL DIVISOR y `|r| < |m|` — EXACTO (dominio entero común,
/// sin redondeo ni modo). Precondición demostrada por el llamador:
/// 0 ∉ intervalo(m) (E0601). Intervalo resultado por FORMA EXACTA (M24,
/// espejo del MODE-AWARE de M22: la cota estricta |r| < |m| resta UN ulp
/// de la escala de m — antes era [0, hi_m], sound pero flojo por 1, y
/// no demostraba los rangos where de x 'mod(k) + c):
/// m > 0 → [0, hi_m − 1]; m < 0 → [lo_m + 1, 0] (mantisa, escala de m).
pub fn num_mod(a: &Num, b: &Num) -> Result<Num, AlgebraErr> {
    if b.interval.contains_zero() {
        return Err(AlgebraErr::DivisorMayBeZero);
    }
    let f = a.scale.max(b.scale);
    let (lo, hi) = if b.interval.lo > 0 {
        (0i128, b.interval.hi - 1)
    } else {
        (b.interval.lo + 1, 0i128)
    };
    let iv = Interval { lo, hi }.align(b.scale, f).ok_or(AlgebraErr::Overflow)?;
    let d = needed_digits(iv.lo, iv.hi, f)
        .ok_or(AlgebraErr::DigitBudget { needed: BUDGET_DIGITS + 1 })?;
    Ok(Num { digits: d, scale: f, unit: a.unit.clone(), interval: iv })
}

/// Raíz exacta `'sqrt(F, modo)` (M17): q/10^F = sqrt(x) CORRECTAMENTE
/// redondeado — N = x·10^(2F) exacto (2F ≥ escala(x)), r = ⌊√N⌋ y la
/// comparación entera N ≥ r²+r+1 decide el redondeo SIN empates. El
/// intervalo resultado es [q(lo), q(hi)] (los modos son monótonos).
/// Precondiciones (las valida el checker): x ≥ 0 (E0602) y 2F ≥ escala (E0203).
pub fn num_sqrt(a: &Num, f: u8, mode: crate::rmode::RMode) -> Result<Num, AlgebraErr> {
    if a.interval.lo < 0 {
        return Err(AlgebraErr::Overflow);
    }
    let k = 2 * f as u32 - a.scale as u32;
    let p = pow10(k).ok_or(AlgebraErr::Overflow)?;
    let n_lo = a.interval.lo.checked_mul(p).ok_or(AlgebraErr::DigitBudget { needed: BUDGET_DIGITS + 1 })?;
    let n_hi = a.interval.hi.checked_mul(p).ok_or(AlgebraErr::DigitBudget { needed: BUDGET_DIGITS + 1 })?;
    let q_lo = crate::interval::sqrt_round_int(n_lo, mode);
    let q_hi = crate::interval::sqrt_round_int(n_hi, mode);
    let d = needed_digits(q_lo, q_hi, f)
        .ok_or(AlgebraErr::DigitBudget { needed: BUDGET_DIGITS + 1 })?;
    Ok(Num { digits: d, scale: f, unit: a.unit.clone(), interval: Interval { lo: q_lo, hi: q_hi } })
}

/// M19: raíz N-ésima `'nroot(deg, F, modo)` — N = x·10^(deg·F) exacto
/// (precondición deg·F ≥ escala(x); si no, Overflow → E0203 en la
/// inferencia). El intervalo resultado es [q(lo), q(hi)] con q = la raíz
/// N-ésima correctamente redondeada (modos monótonos en N — espejo del
/// argumento de M17: el mapa N ↦ q(N) es monótono y los extremos deciden).
pub fn num_nroot(a: &Num, deg: u8, f: u8, mode: crate::rmode::RMode) -> Result<Num, AlgebraErr> {
    if a.interval.lo < 0 {
        return Err(AlgebraErr::Overflow);
    }
    let k = deg as i64 * f as i64 - a.scale as i64;
    if k < 0 {
        return Err(AlgebraErr::Overflow);
    }
    let p = pow10(k.max(0) as u32).ok_or(AlgebraErr::Overflow)?;
    let n_lo = a.interval.lo.checked_mul(p).ok_or(AlgebraErr::DigitBudget { needed: BUDGET_DIGITS + 1 })?;
    let n_hi = a.interval.hi.checked_mul(p).ok_or(AlgebraErr::DigitBudget { needed: BUDGET_DIGITS + 1 })?;
    let dg = deg as u32;
    let q_lo = crate::interval::kth_round_int(n_lo, dg, mode);
    let q_hi = crate::interval::kth_round_int(n_hi, dg, mode);
    let d = needed_digits(q_lo, q_hi, f)
        .ok_or(AlgebraErr::DigitBudget { needed: BUDGET_DIGITS + 1 })?;
    Ok(Num { digits: d, scale: f, unit: a.unit.clone(), interval: Interval { lo: q_lo, hi: q_hi } })
}

/// Valor absoluto `'abs`: intervalo absoluto, tipo invariante.
pub fn num_abs(a: &Num) -> Result<Num, AlgebraErr> {
    let iv = a.interval.abs().ok_or(AlgebraErr::Overflow)?;
    Ok(Num { digits: a.digits, scale: a.scale, unit: a.unit.clone(), interval: iv })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::interval::Interval;

    fn n(m: i128, s: u8) -> Num {
        Num::from_literal(m, s, UnitVector::dimensionless()).unwrap()
    }

    #[test]
    fn literales_exactos_rfc() {
        // RFC-0002 §3.2: 1.00 → D3,F2 ; 0.001 → D4,F3 ; 42 → D2,F0
        assert_eq!(n(100, 2).digits, 3);
        assert_eq!(n(1, 3).digits, 4);
        assert_eq!(n(42, 0).digits, 2);
        assert_eq!(n(0, 0).digits, 1);
    }

    #[test]
    fn suma_con_acarreo() {
        // Decimal<20,2> + Decimal<23,4> → D24,F4 (facturacion: total_bruto)
        let a = Num { digits: 20, scale: 2, unit: UnitVector::dimensionless(), interval: Interval { lo: 0, hi: 100_000_000 } };
        let b = Num { digits: 23, scale: 4, unit: UnitVector::dimensionless(), interval: Interval { lo: 0, hi: 10_000_000_000 } };
        let s = num_add(&a, &b).unwrap();
        assert_eq!(s.digits, 24);
        assert_eq!(s.scale, 4);
        assert_eq!(s.interval, Interval { lo: 0, hi: 2 * 10_000_000_000 });
    }

    #[test]
    fn promocion_multiplicacion() {
        // Decimal<12,4> × Decimal<8,3> → Decimal<20,7> (trabajo_i)
        let a = Num { digits: 12, scale: 4, unit: UnitVector::dimensionless(), interval: Interval { lo: -999_999_999_999, hi: 999_999_999_999 } };
        let b = Num { digits: 8, scale: 3, unit: UnitVector::dimensionless(), interval: Interval { lo: 0, hi: 100_000_000 } };
        let p = num_mul(&a, &b).unwrap();
        assert_eq!(p.digits, 20);
        assert_eq!(p.scale, 7);
    }

    #[test]
    fn presupuesto_de_digitos() {
        let a = n(99999999999999999999999999999999999999, 0); // 38 dígitos
        assert!(num_mul(&a, &a).is_err()); // 76 > 38 → E0102
    }

    #[test]
    fn round_hacia_afuera() {
        // [0, 2×10^10] a F4 → F2: [0, 2×10^8] (techo hacia arriba)
        let a = Num { digits: 24, scale: 4, unit: UnitVector::dimensionless(), interval: Interval { lo: 0, hi: 20_000_000_000 } };
        let r = num_round(&a, 2).unwrap();
        assert_eq!(r.scale, 2);
        assert_eq!(r.interval, Interval { lo: 0, hi: 200_000_000 });
    }

    #[test]
    fn unidades_exigidas_en_suma() {
        let metros = n(100, 0).clone();
        let metros = Num { unit: UnitVector::base("m"), ..metros };
        let segs = Num { unit: UnitVector::base("s"), ..n(100, 0) };
        match num_add(&metros, &segs) {
            Err(AlgebraErr::UnitsMismatch { got, want }) => {
                assert_eq!(got.to_string(), "s");
                assert_eq!(want.to_string(), "m");
            }
            other => panic!("esperaba UnitsMismatch, obtuve {:?}", other),
        }
    }
}

/// Formatea mantisa+escala como decimal exacto legible (para diagnósticos,
/// el lexer y el LSP) — M33: vive en el dominio; el lexer de abaco-syntax
/// la usaba vía app (fuga de capa expuesta por el refactor).
pub fn fmt_val(m: i128, s: u8) -> String {
    let neg = m < 0;
    let a = m.unsigned_abs();
    let p = crate::interval::pow10(s as u32).unwrap_or(1) as u128;
    let int = a / p;
    let frac = a % p;
    let sign = if neg { "-" } else { "" };
    if s == 0 {
        format!("{}{}", sign, int)
    } else {
        format!("{}{}.{:0width$}", sign, int, frac, width = s as usize)
    }
}
