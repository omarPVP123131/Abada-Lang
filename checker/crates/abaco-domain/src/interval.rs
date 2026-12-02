//! Intervalos cerrados exactos sobre mantisas `i128` a una escala decimal dada
//! (RFC-0002 §4).
//!
//! M0 implementa **intervalos clásicos** (monótonos, sound). El contrato de la
//! capa es que toda operación produce un intervalo que *contiene* al resultado
//! exacto; el redondeo de fronteras es siempre **hacia afuera** (§4.2). El
//! puerto para reemplazar esto por aritmética afín vive en `app` (v0.2 del
//! prototipo); la interfaz de operaciones no cambia.

/// Presupuesto de dígitos `D ≤ 38` (universo `Exact`, nativo `i128` — RFC-0002 §3.1/D3).
pub const BUDGET_DIGITS: u32 = 38;

/// Intervalo cerrado `[lo, hi]` en mantisas `i128` a la escala del dueño.
/// Invariante de soundness: `lo <= hi`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Interval {
    pub lo: i128,
    pub hi: i128,
}

impl Interval {
    /// Intervalo punto `[v, v]`.
    pub fn point(v: i128) -> Self {
        Self { lo: v, hi: v }
    }

    /// El intervalo `[0, 0]`.
    pub fn zero() -> Self {
        Self::point(0)
    }

    /// Intersección con otro intervalo (para acumuladores con tipado fijo).
    pub fn intersect(self, o: Self) -> Self {
        Self { lo: self.lo.max(o.lo), hi: self.hi.min(o.hi) }
    }

    /// ¿Contiene al cero? (precondición de división — E0601).
    pub fn contains_zero(self) -> bool {
        self.lo <= 0 && 0 <= self.hi
    }

    /// ¿Este intervalo contiene por completo al otro? (regla §3.7.4, E0501).
    pub fn contains(self, o: Self) -> bool {
        self.lo <= o.lo && o.hi <= self.hi
    }

    /// Alineación de escala: multiplica ambas mantisas por `10^(to-from)`.
    /// Solo ensancha (`to >= from`); en caso contrario devuelve `None`.
    pub fn align(self, from: u8, to: u8) -> Option<Self> {
        if to < from {
            return None;
        }
        let f = pow10((to - from) as u32)?;
        Some(Self { lo: self.lo.checked_mul(f)?, hi: self.hi.checked_mul(f)? })
    }

    /// Suma componente a componente (monótona y sound).
    pub fn add(self, o: Self) -> Option<Self> {
        Some(Self {
            lo: self.lo.checked_add(o.lo)?,
            hi: self.hi.checked_add(o.hi)?,
        })
    }

    /// Resta componente a componente.
    pub fn sub(self, o: Self) -> Option<Self> {
        Some(Self {
            lo: self.lo.checked_sub(o.hi)?,
            hi: self.hi.checked_sub(o.lo)?,
        })
    }

    /// Producto: mínimo/máximo de los cuatro productos de fronteras (§3.4).
    pub fn mul(self, o: Self) -> Option<Self> {
        let c = [
            self.lo.checked_mul(o.lo)?,
            self.lo.checked_mul(o.hi)?,
            self.hi.checked_mul(o.lo)?,
            self.hi.checked_mul(o.hi)?,
        ];
        Some(Self { lo: *c.iter().min()?, hi: *c.iter().max()? })
    }

    /// Escalamiento por un entero (acumulaciones: `[N·lo, N·hi]` — §4.3).
    pub fn scale_by(self, k: i128) -> Option<Self> {
        if k == 0 {
            return Some(Self::zero());
        }
        let a = self.lo.checked_mul(k)?;
        let b = self.hi.checked_mul(k)?;
        Some(if a <= b { Self { lo: a, hi: b } } else { Self { lo: b, hi: a } })
    }

    /// Potencia entera por multiplicaciones repetidas (n pequeño en M0).
    pub fn pow_exp(self, n: u32) -> Option<Self> {
        let mut acc = Self::point(1);
        for _ in 0..n {
            acc = acc.mul(self)?;
        }
        Some(acc)
    }

    /// Valor absoluto del intervalo.
    pub fn abs(self) -> Option<Self> {
        if self.lo >= 0 {
            Some(self)
        } else if self.hi <= 0 {
            Some(Self { lo: self.hi.checked_neg()?, hi: self.lo.checked_neg()? })
        } else {
            let hi = self.lo.checked_neg()?.max(self.hi.checked_neg()?).max(self.hi);
            Some(Self { lo: 0, hi })
        }
    }

    /// División por un divisor que **no** contiene cero: cocientes con
    /// redondeo hacia afuera por combinación de fronteras.
    pub fn div_outward(self, o: Self) -> Option<Self> {
        if o.contains_zero() {
            return None;
        }
        let mut lo = i128::MAX;
        let mut hi = i128::MIN;
        for &a in &[self.lo, self.hi] {
            for &b in &[o.lo, o.hi] {
                lo = lo.min(floor_div(a, b)?);
                hi = hi.max(ceil_div(a, b)?);
            }
        }
        Some(Self { lo, hi })
    }
}

/// `10^k` con chequeo de capacidad `i128` (válido hasta `k = 38`).
pub fn pow10(k: u32) -> Option<i128> {
    10i128.checked_pow(k)
}

/// Cantidad de dígitos decimales de `|v|` (`0` → `0`).
pub fn digits10(v: i128) -> u32 {
    let mut v = v.unsigned_abs();
    if v == 0 {
        return 0;
    }
    let mut d = 0u32;
    while v > 0 {
        d += 1;
        v /= 10;
    }
    d
}

/// Dígitos enteros de un valor con mantisa `m` a escala `scale` (RFC-0002 §3.2):
/// la parte entera cuenta mínimo 1 (p. ej. `0.001` → 1 dígito entero + 3 de escala).
pub fn int_digits_of(m: i128, scale: u8) -> u32 {
    let d = digits10(m);
    if d == 0 || d <= scale as u32 {
        1
    } else {
        d - scale as u32
    }
}

/// Dígitos totales `D` necesarios para representar el intervalo `[lo, hi]`
/// a la escala dada, respetando el presupuesto de 38. `None` = excede (E0102).
/// M17: raíz entera ⌊√n⌋ por búsqueda binaria en u128 (r² puede rozar
/// 2^127 — el u128 da margen sin ramas de overflow). n ≥ 0.
pub fn isqrt_i128(n: i128) -> i128 {
    if n < 2 {
        return n.max(0);
    }
    let nu = n as u128;
    let mut lo: u128 = 1;
    let mut hi: u128 = nu >> 1;
    while lo < hi {
        let mid = lo + (hi - lo + 1) / 2;
        if mid.checked_mul(mid).map(|q| q <= nu).unwrap_or(false) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo as i128
}

/// M17: redondeo del sqrt ENTERO de `n` (n = x·10^(2F) exacto). Sin empates:
/// √n ≥ r+½ ⟺ n ≥ r²+r+1 para n, r ENTEROS — la comparación entera ES la
/// demostración de que q es el sqrt correctamente redondeado (intervalo que
/// ENCIERRA: r² ≤ n < (r+1)²).
/// M19: b^e con detección de overflow (None = excede u128). El caller
/// trata None como "demasiado grande" — correcto para la búsqueda binaria
/// y para el umbral (si (r+1)ⁿ desborda, entonces > 2N seguro).
fn pow_u128_checked(b: u128, e: u32) -> Option<u128> {
    let mut r: u128 = 1;
    for _ in 0..e {
        r = r.checked_mul(b)?;
    }
    Some(r)
}

/// M19: ⌊n^(1/deg)⌋ por búsqueda binaria (deg ≥ 2); overflow = "demasiado
/// grande" (checked_pow, sin ramas de overflow).
pub fn kth_root_i128(n: i128, deg: u32) -> i128 {
    if n < 2 {
        return n.max(0);
    }
    let nu = n as u128;
    let mut lo: u128 = 1;
    let mut hi: u128 = nu;
    while lo < hi {
        let mid = lo + (hi - lo + 1) / 2;
        if pow_u128_checked(mid, deg).map(|q| q <= nu).unwrap_or(false) {
            lo = mid;
        } else {
            hi = mid - 1;
        }
    }
    lo as i128
}

/// M19: redondeo de la raíz N-ésima ENTERA de `n` (n = x·10^(nF) exacto).
/// GENERALIZACIÓN del umbral de M17 SIN empates de PARIDAD: rⁿ y (r+1)ⁿ
/// son POWERS de enteros consecutivos → paridad distinta → su suma es
/// IMPAR; 2N es PAR → 2N = rⁿ+(r+1)ⁿ es imposible. La comparación entera
/// 2N ≥ rⁿ+(r+1)ⁿ ES la demostración (intervalo que ENCIERRA:
/// rⁿ ≤ N < (r+1)ⁿ). Si (r+1)ⁿ (o la suma) desborda u128, entonces es
/// > 2N seguro → q = r.
pub fn kth_round_int(n: i128, deg: u32, mode: crate::rmode::RMode) -> i128 {
    use crate::rmode::RMode;
    let r = kth_root_i128(n, deg);
    let nu = n as u128;
    // rⁿ ≤ N < 2^127: el pow del floor SIEMPRE cabe (None es inalcanzable;
    // el fallback MAX degrada a "no exacto", correcto en Ceiling).
    let rp = pow_u128_checked(r as u128, deg).unwrap_or(u128::MAX);
    match mode {
        RMode::Floor | RMode::Truncate => r,
        RMode::Ceiling => {
            if rp == nu {
                r
            } else {
                r + 1
            }
        }
        RMode::HalfEven | RMode::HalfAway => {
            match pow_u128_checked(r as u128 + 1, deg) {
                // (r+1)ⁿ desborda → > 2N seguro → redondea al piso.
                None => r,
                Some(rp1) => match rp.checked_add(rp1) {
                    // la suma desborda → > 2N seguro → redondea al piso.
                    None => r,
                    Some(s) => match nu.checked_mul(2) {
                        // N < 10^38 por presupuesto → 2N cabe; el brazo
                        // None es defensivo (redondea al piso).
                        Some(dosn) => {
                            if dosn >= s {
                                r + 1
                            } else {
                                r
                            }
                        }
                        None => r,
                    },
                },
            }
        }
    }
}

pub fn sqrt_round_int(n: i128, mode: crate::rmode::RMode) -> i128 {
    use crate::rmode::RMode;
    let r = isqrt_i128(n);
    let nu = n as u128;
    let r2 = (r as u128).checked_mul(r as u128).unwrap_or(u128::MAX);
    match mode {
        RMode::Floor | RMode::Truncate => r,
        RMode::Ceiling => {
            if nu == r2 {
                r
            } else {
                r + 1
            }
        }
        RMode::HalfEven | RMode::HalfAway => {
            if nu >= r2 + r as u128 + 1 {
                r + 1
            } else {
                r
            }
        }
    }
}

/// M22: cociente racional num/den correctamente redondeado según `mode`
/// (den != 0, garantizado por el llamador). Es la pieza que hace el
/// intervalo de 'div MODE-AWARE (espejo de sqrt_round_int, M17): el
/// intervalo resultado es la IMAGEN del modo sobre los 4 combos — no la
/// unión [floor_lo, ceil_hi] de todos los modos, que era sound pero
/// indemostrable para techos (⌈0.01⌉ = 1 caía a ⌊0.01⌋ = 0).
pub fn div_round_int(num: i128, den: i128, mode: crate::rmode::RMode) -> Option<i128> {
    use crate::rmode::RMode;
    match mode {
        RMode::Floor => floor_div(num, den),
        RMode::Ceiling => ceil_div(num, den),
        RMode::Truncate => num.checked_div(den),
        RMode::HalfAway | RMode::HalfEven => {
            let q0 = num.checked_div(den)?;
            let rem = num.checked_sub(q0.checked_mul(den)?)?;
            if rem == 0 {
                return Some(q0);
            }
            // paso hacia el entero vecino en la dirección del resto
            let step: i128 = if (rem > 0) == (den > 0) { 1 } else { -1 };
            let doble = rem.checked_mul(2)?.checked_abs()?;
            let aden = den.checked_abs()?;
            match doble.cmp(&aden) {
                std::cmp::Ordering::Less => Some(q0),
                std::cmp::Ordering::Greater => q0.checked_add(step),
                std::cmp::Ordering::Equal => match mode {
                    RMode::HalfAway => q0.checked_add(step),
                    RMode::HalfEven => {
                        if q0 % 2 == 0 { Some(q0) } else { q0.checked_add(step) }
                    }
                    _ => None,
                },
            }
        }
    }
}

pub fn needed_digits(lo: i128, hi: i128, scale: u8) -> Option<u8> {
    let intd = int_digits_of(lo, scale).max(int_digits_of(hi, scale));
    let total = intd + scale as u32;
    if total > BUDGET_DIGITS {
        None
    } else {
        Some(total as u8)
    }
}

/// División entera con piso (hacia −∞), total salvo división por cero o overflow.
pub fn floor_div(a: i128, b: i128) -> Option<i128> {
    let q = a.checked_div(b)?;
    let r = a.checked_rem(b)?;
    if r != 0 && (r < 0) != (b < 0) {
        q.checked_sub(1)
    } else {
        Some(q)
    }
}

/// División entera con techo (hacia +∞).
pub fn ceil_div(a: i128, b: i128) -> Option<i128> {
    let na = a.checked_neg()?;
    floor_div(na, b)?.checked_neg()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn operaciones_monotonas_basicas() {
        let a = Interval { lo: 0, hi: 10 };
        let b = Interval { lo: -5, hi: 5 };
        assert_eq!(a.add(b), Some(Interval { lo: -5, hi: 15 }));
        assert_eq!(a.mul(b), Some(Interval { lo: -50, hi: 50 }));
        assert_eq!(b.mul(b), Some(Interval { lo: -25, hi: 25 }));
    }

    #[test]
    fn alineacion_de_escala_exacta() {
        let iv = Interval { lo: 1, hi: 1000 };
        assert_eq!(iv.align(3, 5), Some(Interval { lo: 100, hi: 100_000 }));
        assert_eq!(iv.align(5, 3), None); // solo ensancha
    }

    #[test]
    fn division_hacia_afuera() {
        // Mantisas a escala 2: 1.00/3.00 → cociente [0.33, 0.34] contiene a 0.333…
        let uno = Interval::point(100);
        let tres = Interval::point(3);
        assert_eq!(uno.div_outward(tres), Some(Interval { lo: 33, hi: 34 }));
        assert_eq!(uno.div_outward(Interval::zero()), None); // E0601 territory
    }

    #[test]
    fn acumulacion_escala_por_conteo() {
        let iv = Interval { lo: 1, hi: 10_000_000 }; // masa en mantisa F=3
        assert_eq!(iv.scale_by(1024), Some(Interval { lo: 1024, hi: 10_240_000_000 }));
    }

    #[test]
    fn digitos_necesarios() {
        // 10_240_000.000 a escala 3 → 11 dígitos (RFC-0003 §7, masa_total)
        assert_eq!(needed_digits(1024, 10_240_000_000, 3), Some(11));
        // 1_000_000.000000 a escala 6 → 13 dígitos
        assert_eq!(needed_digits(-1_000_000_000_000, 1_000_000_000_000, 6), Some(13));
        // excede el presupuesto de 38
        assert_eq!(needed_digits(0, i128::MAX, 7), None);
    }

    #[test]
    fn piso_y_techo() {
        assert_eq!(floor_div(-7, 2), Some(-4));
        assert_eq!(ceil_div(-7, 2), Some(-3));
        assert_eq!(floor_div(7, 2), Some(3));
        assert_eq!(ceil_div(7, 2), Some(4));
        assert_eq!(floor_div(6, 2), Some(3));
    }
}

/// Formato de un literal `m·10^-s` para el manifiesto (usado por `Expr::show`).
pub fn fmt_val_lit(m: i128, s: u8) -> String {
    if s == 0 {
        return m.to_string();
    }
    let neg = m < 0;
    let digits = m.unsigned_abs().to_string();
    let padded = if digits.len() <= s as usize {
        format!("0{}{}", "0".repeat(s as usize - digits.len()), digits)
    } else {
        digits
    };
    let (ip, fp) = padded.split_at(padded.len() - s as usize);
    format!("{}{}.{}", if neg { "-" } else { "" }, ip, fp)
}

// ─── M43: intervalos de PRIMERA CLASE ──────────────────────────────────────
// Kernels compartidos por el checker (estático), el intérprete (runtime) y
// el backend C (espejo): una sola definición de la semántica hacia afuera.

/// Suma exacta con escalas distintas → `(intervalo, escala)`. La escala del
/// resultado es `max(sa, sb)`; los operandos se alinean hacia arriba (§3.7,
/// exacto). `None` = desborde del presupuesto i128.
pub fn iv_add(a: Interval, sa: u8, b: Interval, sb: u8) -> Option<(Interval, u8)> {
    let s = sa.max(sb);
    Some((a.align(sa, s)?.add(b.align(sb, s)?)?, s))
}

/// Resta exacta: `[alo−bhi, ahi−blo]` a la escala común.
pub fn iv_sub(a: Interval, sa: u8, b: Interval, sb: u8) -> Option<(Interval, u8)> {
    let s = sa.max(sb);
    Some((a.align(sa, s)?.sub(b.align(sb, s)?)?, s))
}

/// Producto exacto: min/max de las cuatro fronteras; escala `sa + sb` (§3.4).
pub fn iv_mul(a: Interval, sa: u8, b: Interval, sb: u8) -> Option<(Interval, u8)> {
    Some((a.mul(b)?, sa.saturating_add(sb)))
}

/// Negación exacta: `[-hi, -lo]` (scale_by intercambia con k negativo).
pub fn iv_neg(a: Interval, sa: u8) -> Option<(Interval, u8)> {
    Some((a.scale_by(-1)?, sa))
}

/// División con redondeo hacia afuera a escala EXPLÍCITA `f` — la hermana
/// intervalar de `x'div(y, F, modo)`. `None` si el denominador contiene al
/// cero o hay desborde del presupuesto.
pub fn iv_div_out(a: Interval, sa: u8, b: Interval, sb: u8, f: u8) -> Option<Interval> {
    if b.contains_zero() {
        return None;
    }
    // q_m = a_m·10^(sb−sa+f) / b_m; si el turno es negativo, se escala el
    // denominador (el cociente de mantisas a escala f es el valor exacto
    // redondeado por piso/techo en cada combinación de fronteras).
    let shift = sb as i32 - sa as i32 + f as i32;
    let mut lo = i128::MAX;
    let mut hi = i128::MIN;
    for &ai in &[a.lo, a.hi] {
        for &bj in &[b.lo, b.hi] {
            let (qf, qc) = if shift >= 0 {
                let num = ai.checked_mul(pow10(shift as u32)?)?;
                (floor_div(num, bj)?, ceil_div(num, bj)?)
            } else {
                let den = bj.checked_mul(pow10((-shift) as u32)?)?;
                (floor_div(ai, den)?, ceil_div(ai, den)?)
            };
            lo = lo.min(qf);
            hi = hi.max(qc);
        }
    }
    Some(Interval { lo, hi })
}

/// Ancho exacto `hi − lo` a la escala del intervalo.
pub fn iv_width(a: Interval, sa: u8) -> Option<i128> {
    let _ = sa;
    a.hi.checked_sub(a.lo)
}

/// Membresía de un punto: `m` (mantisa a escala `ms`) ∈ `a`?
pub fn iv_contains_point(m: i128, ms: u8, a: Interval, sa: u8) -> Option<bool> {
    let s = sa.max(ms);
    let p = Interval::point(m).align(ms, s)?;
    let ia = a.align(sa, s)?;
    Some(ia.lo <= p.lo && p.hi <= ia.hi)
}

/// Contención de intervalo en intervalo tras alinear escalas.
pub fn iv_subset(a: Interval, sa: u8, b: Interval, sb: u8) -> Option<bool> {
    let s = sa.max(sb);
    let ia = a.align(sa, s)?;
    let ib = b.align(sb, s)?;
    Some(ib.lo <= ia.lo && ia.hi <= ib.hi)
}
