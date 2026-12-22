//! `abada-domain` — las CUATRO ÁLGEBRAS PURAS de Ábada + diagnósticos.
//!
//! La hoja del grafo de dependencias: nada de este crate depende del
//! lenguaje ni del pipeline — es matemática executable, sin I/O, sin
//! globales, determinista.
//!
//! * [`decimal`] — el decimal EXACTO: mantisa i128 (presupuesto de 38
//!   dígitos) + escala; suma/resta/mult/div-redondeada con 5 modos (§3).
//! * [`interval`] — la aritmética de intervalos demostrados (§4): cada
//!   expresión lleva [lo, hi] propagado; identidad M25 (x−x = 0).
//! * [`units`] — el álgebra dimensional: vectores de exponentes sobre
//!   unidades declaradas; unidades incompatibles → E0301 (§2).
//! * [`dims`] — Dimensiones lineales de matrices (§4.3): DimExpr con
//!   constantes y parámetros genéricos acotados.
//! * [`diag`] — el diagnóstico como OBJETO DE VALOR (§10): código estable
//!   E0xxx, span 1-based del lexer, contexto jerárquico, notas y ayuda.
//! * [`json`] — serialización JSON mínima (RFC 8259, cero dependencias):
//!   compartida por `--diag=json`, `--emit-json`, el LSP y el gestor de
//!   paquetes.
//! * [`rmode`] — los modos de redondeo (§3.5): semántica del dominio que
//!   el IR re-exporta (hallazgo del refactor M33: la capa pura dependía
//!   de la de bajada — el acoplamiento quedó al revés y a la vista).

pub mod decimal;
pub mod diag;
pub mod rmode;
pub mod dims;
pub mod interval;
pub mod json;
pub mod units;

/// RFC-0005 fase 1 — el dominio octagonal (la correlación comprada).
pub mod octagon;
