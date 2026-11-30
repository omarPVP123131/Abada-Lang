//! Capa de SINTAXIS (frontend M1): lexer + parser recursivo descendente
//! contra la EBNF de RFC-0003 v0.3.
//!
//! * [`lexer`]  — tokens con spans (línea:columna 1-based), comentarios `--`,
//!                literales decimales exactos con `_`, operadores multi-carácter.
//! * [`parser`] — descenso recursivo con precedencia climbing (§5); produce el
//!                mismo AST que el corpus M0 construye a mano + spans reales.
//!
//! Contrato de capa: `syntax` depende de `lang` (AST) y `domain::diag` (spans,
//! diagnósticos) — jamás de `app`. El binario orquesta: fuente → parse → check.

pub mod lexer;
pub mod parser;

use crate::domain::diag::Diagnostic;

/// Punto de entrada: fuente `.aba` → módulo (AST con spans).
/// Aborta en el primer error de sintaxis con diagnóstico E0900 y span.
pub fn parse_module(src: &str) -> Result<crate::lang::ast::Module, Diagnostic> {
    let tokens = lexer::lex(src)?;
    parser::Parser::new(tokens).parse_module()
}
