//! M48 — el FORMATEADOR conserva la TRIVIA del lexer: `fmt_file` parsea y
//! re-emite la forma canónica CON los comentarios `--` en su posición
//! relativa (completos de línea antes de su ítem, al final de la línea
//! cuando comparten línea con una sentencia/decl de una línea).
//!
//! INVARIANTE (probado en m48): fmt(fmt(x)) == fmt(x) BYTE A BYTE y
//! parse(fmt_file(x)) == parse(x) — igualdad estructural: los comentarios
//! no cambian el significado, solo lo acompañan.

use abada_domain::diag::Diagnostic;
use abada_lang::fmt::{fmt_module_trivia, Nota};
use abada_syntax::lexer::lex_trivia;
use abada_syntax::parse_module;

pub fn fmt_file(text: &str) -> Result<String, Diagnostic> {
    let (toks, coms) = lex_trivia(text)?;
    debug_assert!(!toks.is_empty() || coms.is_empty());
    let m = parse_module(text)?;
    let notas: Vec<Nota> = coms
        .into_iter()
        .map(|c| Nota { line: c.line, col: c.col, text: c.text })
        .collect();
    Ok(fmt_module_trivia(&m, &notas))
}
