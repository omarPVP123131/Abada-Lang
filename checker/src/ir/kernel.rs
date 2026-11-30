//! Núcleo aritmético exacto del runtime (M2): la semántica única que
//! comparten el intérprete de referencia y el backend C99 (RFC-0002 §3,
//! espejo exacto de `aba_divround`/`aba_print_dec` en el C emitido).
//!
//! Cero dependencias. Toda operación es total: devuelve `Ok` o `RtErr`
//! con el código E0xxx que corresponde. El redondeo sigue §3.5/§3.6:
//! un solo redondeo por operación, con el modo explícito en el fuente.

/// Modo de redondeo (RFC-0002 §3.5: `half_even | half_away | floor |
/// ceiling | truncate`). El checker lo valida como identificador; aquí
/// ya está resuelto.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RMode {
    HalfEven,
    HalfAway,
    Floor,
    Ceiling,
    Truncate,
}

impl RMode {
    pub fn from_id(s: &str) -> Option<Self> {
        match s {
            "half_even" => Some(Self::HalfEven),
            "half_away" => Some(Self::HalfAway),
            "floor" => Some(Self::Floor),
            "ceiling" => Some(Self::Ceiling),
            "truncate" => Some(Self::Truncate),
            _ => None,
        }
    }

    /// Índice entero para el enum C emitido.
    pub fn c_index(self) -> u8 {
        match self {
            Self::HalfEven => 0,
            Self::HalfAway => 1,
            Self::Floor => 2,
            Self::Ceiling => 3,
            Self::Truncate => 4,
        }
    }
}

/// Error de runtime del intérprete (NO es un `Result` del programa):
/// solo ocurre si el checker dejara pasar algo que en ejecución falla
/// (divisor cero real, índice fuera de rango, overflow de mantisa).
#[derive(Clone, Debug)]
pub struct RtErr {
    pub code: String,
    pub msg: String,
}

impl RtErr {
    pub fn new(code: &str, msg: impl Into<String>) -> Self {
        Self { code: code.to_string(), msg: msg.into() }
    }
}

impl std::fmt::Display for RtErr {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}: {}", self.code, self.msg)
    }
}

/// Valor decimal exacto del runtime: mantisa `m` a escala `s` (v = m·10^-s).
/// Las unidades se borran en runtime: el checker las demostró en compila.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DVal {
    pub m: i128,
    pub s: u8,
}

pub fn p10(k: u32) -> Option<i128> {
    10i128.checked_pow(k)
}

/// Ensancha exactamente `v` a escala `to` (padding de ceros). Jamás estrecha.
pub fn align(v: DVal, to: u8) -> Result<DVal, RtErr> {
    if to == v.s {
        return Ok(v);
    }
    if to < v.s {
        return Err(RtErr::new("E0203", "estrechamiento implícito en runtime"));
    }
    let p = p10((to - v.s) as u32).ok_or_else(|| RtErr::new("E0102", "overflow de escala"))?;
    let m = v.m.checked_mul(p).ok_or_else(|| RtErr::new("E0102", "overflow de mantisa al alinear"))?;
    Ok(DVal { m, s: to })
}

fn add_raw(a: DVal, b: DVal) -> Result<DVal, RtErr> {
    let s = a.s.max(b.s);
    let m = align(a, s)?.m.checked_add(align(b, s)?.m);
    match m {
        Some(m) => Ok(DVal { m, s }),
        None => Err(RtErr::new("E0102", "overflow de mantisa en suma")),
    }
}

pub fn add(a: DVal, b: DVal) -> Result<DVal, RtErr> {
    add_raw(a, b)
}

pub fn sub(a: DVal, b: DVal) -> Result<DVal, RtErr> {
    let neg = DVal { m: b.m.checked_neg().ok_or_else(|| RtErr::new("E0102", "overflow en resta"))?, s: b.s };
    add_raw(a, neg)
}

pub fn mul(a: DVal, b: DVal) -> Result<DVal, RtErr> {
    let s = a.s as u16 + b.s as u16;
    if s > 255 {
        return Err(RtErr::new("E0102", "escala de producto excede u8"));
    }
    let m = a.m.checked_mul(b.m).ok_or_else(|| RtErr::new("E0102", "overflow de mantisa en producto"))?;
    Ok(DVal { m, s: s as u8 })
}

pub fn neg(a: DVal) -> Result<DVal, RtErr> {
    let m = a.m.checked_neg().ok_or_else(|| RtErr::new("E0102", "overflow en negación"))?;
    Ok(DVal { m, s: a.s })
}

pub fn abs(a: DVal) -> Result<DVal, RtErr> {
    let m = a.m.checked_abs().ok_or_else(|| RtErr::new("E0102", "overflow en 'abs"))?;
    Ok(DVal { m, s: a.s })
}

pub fn pow(a: DVal, n: u32) -> Result<DVal, RtErr> {
    let mut acc = DVal { m: 1, s: 0 };
    for _ in 0..n {
        acc = mul(acc, a)?;
    }
    Ok(acc)
}

/// Divide `num / den` con el modo dado (§3.5). `den ≠ 0`.
/// Semántica espejo de `aba_divround` en C — no cambiar sin cambiar ambos.
pub fn div_round(num: i128, den: i128, mode: RMode) -> Result<i128, RtErr> {
    if den == 0 {
        return Err(RtErr::new("E0601", "división por cero en runtime"));
    }
    let negative = (num < 0) != (den < 0);
    let n = num.unsigned_abs();
    let d = den.unsigned_abs();
    let mut q = (n / d) as i128;
    let r = (n % d) as u128;
    let d = d as u128;
    let half = d / 2;
    let at_least_half = r > half || (r == half && d % 2 == 0); // 2r ≥ d sin overflow
    let beyond_half = r > half; // 2r > d sin overflow
    q = match mode {
        RMode::Truncate => q,
        RMode::HalfEven => {
            if beyond_half || (at_least_half && q % 2 == 1) {
                q + 1
            } else {
                q
            }
        }
        RMode::HalfAway => {
            if at_least_half {
                q + 1
            } else {
                q
            }
        }
        RMode::Floor => {
            if negative && r > 0 {
                q + 1
            } else {
                q
            }
        }
        RMode::Ceiling => {
            if !negative && r > 0 {
                q + 1
            } else {
                q
            }
        }
    };
    Ok(if negative { -q } else { q })
}

/// `'round(f, modo)`: reescala a `f` con un solo redondeo del modo dado (§3.6).
pub fn round_to(v: DVal, f: u8, mode: RMode) -> Result<DVal, RtErr> {
    if f == v.s {
        return Ok(v);
    }
    if f > v.s {
        return align(v, f);
    }
    let p = p10((v.s - f) as u32).ok_or_else(|| RtErr::new("E0102", "overflow de escala en 'round"))?;
    let m = div_round(v.m, p, mode)?;
    Ok(DVal { m, s: f })
}

/// `'div(y, F, modo)`: cociente a escala `F` con UN solo redondeo (§3.5).
/// `y` con mantisa 0 → E0601 (el checker debió demostrar 0 ∉ intervalo(y)
/// o envolver en `checked`; el runtime defiende la frontera).
pub fn div_to(a: DVal, b: DVal, f: u8, mode: RMode) -> Result<DVal, RtErr> {
    if b.m == 0 {
        return Err(RtErr::new("E0601", "divisor con mantisa 0 en runtime"));
    }
    // num = ma · 10^(F + sy − sa); den = my
    let e = f as i64 + b.s as i64 - a.s as i64;
    let (num, den) = if e >= 0 {
        let p = p10(e as u32).ok_or_else(|| RtErr::new("E0102", "overflow de escala en 'div"))?;
        (a.m.checked_mul(p).ok_or_else(|| RtErr::new("E0102", "overflow de mantisa en 'div"))?, b.m)
    } else {
        let p = p10((-e) as u32).ok_or_else(|| RtErr::new("E0102", "overflow de escala en 'div"))?;
        (a.m, b.m.checked_mul(p).ok_or_else(|| RtErr::new("E0102", "overflow de mantisa en 'div"))?)
    };
    let m = div_round(num, den, mode)?;
    Ok(DVal { m, s: f })
}

/// `'sqrt(F, modo)` (M17): raíz EXACTA correctamente redondeada. N =
/// x·10^(2F) (exige 2F ≥ escala(x) — si no, E0203); r = ⌊√N⌋; el umbral
/// entero N ≥ r²+r+1 decide el redondeo sin empates (la demostración del
/// intervalo que ENCIERRA: r² ≤ N < (r+1)²). x < 0 → E0602.
pub fn sqrt_to(v: DVal, f: u8, mode: RMode) -> Result<DVal, RtErr> {
    if v.m < 0 {
        return Err(RtErr::new("E0602", "raíz de negativo en runtime"));
    }
    if (v.s as i64) > 2 * f as i64 {
        return Err(RtErr::new(
            "E0203",
            "escala destino insuficiente: la raíz exacta exige 2F ≥ escala(x)",
        ));
    }
    let n = align(v, 2 * f)?.m;
    let q = crate::domain::interval::sqrt_round_int(n, mode);
    Ok(DVal { m: q, s: f })
}

/// M19: raíz N-ésima exacta (`'nroot(deg, F, modo)`) — N = x·10^(deg·F),
/// q = la raíz correctamente redondeada (umbral por PARIDAD, sin empates:
/// rⁿ y (r+1)ⁿ consecutivos → 2N ≠ rⁿ+(r+1)ⁿ).
pub fn nroot_to(v: DVal, deg: u8, f: u8, mode: RMode) -> Result<DVal, RtErr> {
    if v.m < 0 {
        return Err(RtErr::new("E0602", "raíz de negativo en runtime"));
    }
    if (v.s as i64) > deg as i64 * f as i64 {
        return Err(RtErr::new(
            "E0203",
            "escala destino insuficiente: la raíz N-ésima exige nF ≥ escala(x)",
        ));
    }
    // El presupuesto de dígitos garantiza nF ≤ 38 + escala(x) ≤ 76 < 255:
    // el objetivo de alineación SIEMPRE cabe en el byte de escala del IR.
    let nf = (deg as u16) * (f as u16);
    let n = align(v, nf as u8)?.m;
    let q = crate::domain::interval::kth_round_int(n, deg as u32, mode);
    Ok(DVal { m: q, s: f })
}

/// `'mod(m)`: módulo Ada (RFC-0002 §3.9, M13) — r = x − m·⌊x/m⌋ con el
/// signo del divisor, exacto a la escala común. m = 0 → E0601 (el checker
/// debió demostrar 0 ∉ intervalo(m) o envolver en `checked`).
pub fn mod_to(a: DVal, b: DVal) -> Result<DVal, RtErr> {
    if b.m == 0 {
        return Err(RtErr::new("E0601", "módulo con divisor 0 en runtime"));
    }
    let s = a.s.max(b.s);
    let ma = align(a, s)?;
    let mb = align(b, s)?;
    let q = crate::domain::interval::floor_div(ma.m, mb.m)
        .ok_or_else(|| RtErr::new("E0102", "overflow en el cociente de 'mod"))?;
    let r = ma
        .m
        .checked_sub(mb.m.checked_mul(q).ok_or_else(|| RtErr::new("E0102", "overflow de mantisa en 'mod"))?)
        .ok_or_else(|| RtErr::new("E0102", "overflow de mantisa en 'mod"))?;
    Ok(DVal { m: r, s })
}

/// Comparación exacta: alinea a la escala máxima y compara mantisas.
/// Devuelve `None` si hay overflow de alineación (E0102 en el llamador).
pub fn cmp(a: DVal, b: DVal) -> Option<std::cmp::Ordering> {
    let s = a.s.max(b.s);
    let (ma, mb) = if a.s == s && b.s == s {
        (a.m, b.m)
    } else {
        let pa = p10((s - a.s) as u32)?;
        let pb = p10((s - b.s) as u32)?;
        (a.m.checked_mul(pa)?, b.m.checked_mul(pb)?)
    };
    Some(ma.cmp(&mb))
}

/// Formato canónico compartido con el C emitido (`aba_print_dec`):
/// sin exponente, sin ceros sobrantes a la izquierda, punto según escala.
pub fn fmt_dec(m: i128, s: u8) -> String {
    if s == 0 {
        return m.to_string();
    }
    let neg = m < 0;
    let digits = m.unsigned_abs().to_string();
    let padded = if digits.len() <= s as usize {
        format!("0{}{}", "0".repeat(s as usize - digits.len()), digits)
    } else {
        digits.clone()
    };
    let (ip, fp) = padded.split_at(padded.len() - s as usize);
    format!("{}{}.{}", if neg { "-" } else { "" }, ip, fp)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(m: i128, s: u8) -> DVal {
        DVal { m, s }
    }

    #[test]
    fn alineacion_y_suma_exacta() {
        assert_eq!(add(d(100, 2), d(1, 0)).unwrap(), d(200, 2));
        assert_eq!(sub(d(1, 0), d(25, 2)).unwrap(), d(75, 2));
        assert!(align(d(1, 2), 1).is_err()); // estrechar jamás
    }

    #[test]
    fn producto_escala_suma() {
        assert_eq!(mul(d(250, 2), d(16, 2)).unwrap(), d(4000, 4)); // 2.50 × 0.16 = 0.4000
    }

    #[test]
    fn modos_de_redondeo() {
        use RMode::*;
        assert_eq!(div_round(5, 2, HalfEven).unwrap(), 2); // 2.5 → 2 (par)
        assert_eq!(div_round(3, 2, HalfEven).unwrap(), 2); // 1.5 → 2 (impar sube)
        assert_eq!(div_round(-3, 2, HalfEven).unwrap(), -2);
        assert_eq!(div_round(5, 2, HalfAway).unwrap(), 3);
        assert_eq!(div_round(-3, 2, Floor).unwrap(), -2);
        assert_eq!(div_round(-3, 2, Ceiling).unwrap(), -1);
        assert_eq!(div_round(-3, 2, Truncate).unwrap(), -1);
        assert_eq!(div_round(7, 2, HalfEven).unwrap(), 4); // 3.5 → 4 (par)
    }

    #[test]
    fn empates_reales_del_corpus() {
        // 12.750 × 9.807 = 125.039250 → 'round(4, half_even) → 125.0392 (empate a par)
        let p = mul(d(12750, 3), d(9807, 3)).unwrap();
        assert_eq!(p, d(125039250, 6));
        assert_eq!(round_to(p, 4, RMode::HalfEven).unwrap(), d(1250392, 4));
        // 0.150 × 9.807 = 1.471050 → empate con cociente par → 1.4710
        let p2 = mul(d(150, 3), d(9807, 3)).unwrap();
        assert_eq!(round_to(p2, 4, RMode::HalfEven).unwrap(), d(14710, 4));
        // 7.125 × 9.807 = 69.874875 → 69.8749 (rem 75 > 50 sube)
        let p3 = mul(d(7125, 3), d(9807, 3)).unwrap();
        assert_eq!(round_to(p3, 4, RMode::HalfEven).unwrap(), d(698749, 4));
    }

    #[test]
    fn division_con_modo() {
        // 0.03 / 2.00 a escala 2 half_even: 0.015 → empate, impar sube → 0.02
        assert_eq!(div_to(d(3, 2), d(200, 2), 2, RMode::HalfEven).unwrap(), d(2, 2));
        // 101.00 / 2.00 → 50.50 exacto
        assert_eq!(div_to(d(10100, 2), d(200, 2), 2, RMode::HalfEven).unwrap(), d(5050, 2));
        // divisor cero: E0601 siempre en runtime
        assert_eq!(div_to(d(1, 0), d(0, 2), 2, RMode::HalfEven).unwrap_err().code, "E0601");
    }

    #[test]
    fn formato_canonico() {
        assert_eq!(fmt_dec(5800, 2), "58.00");
        assert_eq!(fmt_dec(-5, 3), "-0.005");
        assert_eq!(fmt_dec(0, 2), "0.00");
        assert_eq!(fmt_dec(42, 0), "42");
        assert_eq!(fmt_dec(150, 2), "1.50");
        assert_eq!(fmt_dec(-98070, 4), "-9.8070");
    }

    #[test]
    fn comparacion_alineada() {
        use std::cmp::Ordering::*;
        assert_eq!(cmp(d(1, 2), d(100, 4)), Some(Equal));
        assert_eq!(cmp(d(99999, 4), d(10, 0)), Some(Less));
        assert_eq!(cmp(d(-1, 2), d(0, 0)), Some(Less));
    }
}
