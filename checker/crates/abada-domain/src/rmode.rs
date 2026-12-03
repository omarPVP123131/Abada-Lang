//! `rmode` — los modos de redondeo de Ábada (RFC-0002 §3.5).
//!
//! Semántica del DOMINIO: `'round(x, f, mode)` y `'div(a, b, f, mode)`
//! eligen cómo cae el último dígito. El checker lo valida como
//! identificador; aquí ya está resuelto. El IR lo consume por referencia
//! (`abada_ir::kernel` re-exporta) — el enum C emitido usa [`RMode::c_index`].

/// Modo de redondeo (RFC-0002 §3.5: `half_even | half_away | floor |
/// ceiling | truncate`).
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
