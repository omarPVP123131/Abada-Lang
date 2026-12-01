//! M7 — stdlib embebida en el binario (RFC-0002 §12, M7).
//!
//! `std.*` NO se busca en disco: los módulos de la stdlib viven DENTRO del
//! ejecutable vía `include_str!` (el binario sigue siendo único y sin
//! dependencias). Añadir un módulo nuevo = archivo en `checker/stdlib/` +
//! una fila en [`lookup`]. El descubridor (`app::link`) consulta este
//! registro cuando el import empieza por `std.`; un `std.*` que no esté
//! aquí es E0100.

/// `stdlib/money.aba` — funciones monetarias exactas (sin unidades: el
/// llamador compone las suyas; sin genéricos: limitación M6 documentada).
pub const MONEY: &str = include_str!("../../../stdlib/money.aba");

/// `stdlib/si.aba` — prefijos SI exactos (M9; el corpus M0 ya lo importaba).
pub const SI: &str = include_str!("../../../stdlib/si.aba");

/// `stdlib/stat.aba` — estadística exacta y flotante con genéricos (M9).
pub const STAT: &str = include_str!("../../../stdlib/stat.aba");

/// `stdlib/linalg.aba` — álgebra lineal exacta con `Result` (M16).
pub const LINALG: &str = include_str!("../../../stdlib/linalg.aba");

/// `stdlib/random.aba` — RNG determinista exacto, LCG clásico (M24).
pub const RANDOM: &str = include_str!("../../../stdlib/random.aba");

/// `stdlib/physics.aba` — constantes SI exactas + propagación GUM (M36).
pub const PHYSICS: &str = include_str!("../../../stdlib/physics.aba");

/// `stdlib/errprop.aba` — propagación GUM por el modelo de medición (M37).
pub const ERRPROP: &str = include_str!("../../../stdlib/errprop.aba");

/// `stdlib/fit.aba` — ajuste por mínimos cuadrados exacto (M38).
pub const FIT: &str = include_str!("../../../stdlib/fit.aba");

/// `stdlib/ode.aba` — integración RK4 con paso exacto (M39).
pub const ODE: &str = include_str!("../../../stdlib/ode.aba");

/// Registro de la stdlib embebida: nombre punteado → fuente `.aba`.
pub fn lookup(seg: &str) -> Option<&'static str> {
    match seg {
        "std.money" => Some(MONEY),
        "std.si" => Some(SI),
        "std.stat" => Some(STAT),
        "std.linalg" => Some(LINALG),
        "std.random" => Some(RANDOM),
        "std.physics" => Some(PHYSICS),
        "std.errprop" => Some(ERRPROP),
        "std.fit" => Some(FIT),
        "std.ode" => Some(ODE),
        _ => None,
    }
}

/// Nombres registrados (para diagnósticos y tests).
pub fn names() -> &'static [&'static str] {
    &["std.money", "std.si", "std.stat", "std.linalg", "std.random", "std.physics", "std.errprop", "std.fit", "std.ode"]
}
