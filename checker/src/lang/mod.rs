//! Capa de LENGUAJE: el AST de Ábaco v0.3 como datos puros.
//!
//! M0 no tiene parser: el corpus (`src/corpus`) construye árboles a mano,
//! exactamente lo que hará el frontend de M1. El AST reutiliza las formas
//! canónicas del dominio (`DimExpr`) y guarda unidades como **listas de
//! términos simbólicos** que el entorno resuelve contra las declaraciones
//! `unit` (las derivadas se expanden en orden de declaración).

pub mod ast;
pub mod fmt;
