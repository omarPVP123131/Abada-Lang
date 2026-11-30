//! `abaco_checker` — cadena completa de Ábaco (`.aba`): checker M0/M1 + IR
//! SSA + intérprete de referencia + backend C99 (M2). Cero dependencias.
//!
//! Arquitectura limpia en capas:
//! * `domain` — las cuatro álgebras puras (unidades, intervalos, escalas, dims) + diagnósticos.
//! * `lang`   — el AST v0.3 como datos (con spans desde M1).
//! * `syntax` — frontend: lexer + parser recursivo descendente (EBNF RFC-0003 v0.3).
//! * `app`    — el pipeline de verificación: entorno → inferencia → asignación → orquestación.
//! * `ir`     — M2: bajada a SSA (`lower`), núcleo exacto compartido Rust/C (`kernel`),
//!              intérprete de referencia (`interp`) y backend C99 (`backend_c`).
//! * `corpus` — infraestructura de pruebas: módulos canónicos + mutaciones esperadas.

pub mod app;
pub mod corpus;
pub mod domain;
pub mod ir;
pub mod lang;
pub mod syntax;
