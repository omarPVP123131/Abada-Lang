//! `abada_checker` — el binario ÚNICO de Ábada y su FACADE.
//!
//! El workspace está organizado en crates por capa (dependencias
//! unidireccionales, hoja → raíz):
//!
//! ```text
//!   abada-domain     las cuatro álgebras puras + diagnósticos + JSON
//!      ↑
//!   abada-lang       AST + forma canónica (fmt)
//!      ↑
//!   abada-syntax     lexer + parser (EBNF RFC-0003)
//!      ↑
//!   abada-app        pipeline de verificación (env → infer → assign → check)
//!      ↑              ↑
//!   abada-ir        abada-tools
//!   IR SSA, intérprete,   LSP (M27–29), paquetes (O-6), corpus
//!   backend C99
//!      ↑              ↑
//!   abada_checker (este crate: facade + CLI `abada_checker`)
//! ```
//!
//! El facade RE-EXPORTA cada crate bajo su nombre histórico
//! (`abada_checker::domain::…`, `::lang`, `::syntax`, `::app`, `::ir`,
//! `::tools`) — la API pública y los 33 archivos de tests de aceptación
//! (m0…m32) NO cambian. El CLI orquesta: fuente → parse → check → IR →
//! interp/backend, más los modos `--fmt`, `lsp`, `pkg`, `--emit-*`,
//! `--bench`, `--manifest`, `--prove`, `--opt`.
//!
//! CERO DEPENDENCIAS EXTERNAS — por diseño (RFC M0): toda la cadena
//! compila con la biblioteca estándar.

pub use abada_app as app;
pub use abada_domain as domain;
pub use abada_ir as ir;
pub use abada_lang as lang;
pub use abada_syntax as syntax;
pub use abada_tools as tools;
