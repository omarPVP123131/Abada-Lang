//! `abada-syntax` — el frontend: lexer + parser recursivo descendente
//! contra la EBNF de RFC-0003.
//!
//! * [`lexer`] — tokens con spans (línea:columna 1-based), comentarios
//!   `--`, literales decimales exactos con `_`, operadores multi-carácter.
//! * [`parser`] — precedencia climbing (§5): expr → or → and → cmp (no
//!   assoc) → add → mul → pow → unary → postfix → primary; genéricos de
//!   función DESPUÉS del nombre (`function f<C : Dim in 1..10>`); produce
//!   el mismo AST que el corpus M0 construye a mano + spans reales.
//!
//! Contrato de capa: depende de `abada-lang` (AST) y `abada-domain`
//! (spans, diagnósticos) — JAMÁS del pipeline de verificación.

pub mod lexer;
pub mod parser;

use abada_domain::diag::Diagnostic;

/// Punto de entrada: fuente `.aba` → módulo (AST con spans).
/// Aborta en el primer error de sintaxis con diagnóstico E0900 y span.
pub fn parse_module(src: &str) -> Result<abada_lang::ast::Module, Diagnostic> {
    let tokens = lexer::lex(src)?;
    parser::Parser::new(tokens).parse_module()
}
