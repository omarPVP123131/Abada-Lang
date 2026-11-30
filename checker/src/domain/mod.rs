//! Capa de DOMINIO: las cuatro álgebras del compilador de Ábaco (RFC-0002).
//!
//! Reglas de la capa:
//! * Pureza: solo funciones totales sobre tipos de valor; sin I/O, sin AST, sin estado global.
//! * Totalidad: las operaciones que pueden fallar devuelven `Result` con errores del dominio
//!   (`AlgebraErr`); jamás hacen `panic!` ni `unwrap` sobre entradas.
//! * Independencia: esta capa no conoce el AST ni el pipeline; es consumible por cualquier frontend.
//!
//! Módulos:
//! * [`units`]    — álgebra de vectores de exponentes de unidades (RFC-0002 §5).
//! * [`interval`] — intervalos cerrados exactos sobre mantisas i128 (RFC-0002 §4; M0 usa
//!                  intervalos clásicos; el puerto para aritmética afín queda en `app`).
//! * [`decimal`]  — álgebra de escalas `Decimal<D,F>` (RFC-0002 §3).
//! * [`dims`]     — formas canónicas lineales de dimensiones, QF-LIA (RFC-0002 §2.1).
//! * [`diag`]     — diagnósticos como objetos de valor (códigos E0xxx, RFC-0002 Ap. B).

pub mod decimal;
pub mod diag;
pub mod json;
pub mod dims;
pub mod interval;
pub mod units;
