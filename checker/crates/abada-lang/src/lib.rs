//! `abada-lang` — el AST v0.3 como datos y su forma canónica.
//!
//! * [`ast`] — `Module`/`Stmt`/`Expr`/tipos: la representación del programa
//!   Ábada (con spans del lexer; solo derivan `Debug` — la igualdad
//!   estructural se hace sobre `{:?}` sin spans).
//! * [`fmt`] — el formateador CANÓNICO (M26): `fmt_module` re-emite el AST
//!   con una sola forma (paréntesis re-derivados por precedencia con
//!   niveles reales). INVARIANTE: parse∘fmt∘parse = parse + idempotencia —
//!   el formateador NO puede cambiar el significado.

pub mod ast;
pub mod deriv;
pub mod fmt;
