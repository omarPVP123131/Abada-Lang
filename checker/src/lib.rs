//! `abaco_checker` — el binario ÚNICO de Ábaco y su FACADE.
//!
//! El workspace está organizado en crates por capa (dependencias
//! unidireccionales, hoja → raíz):
//!
//! ```text
//!   abaco-domain     las cuatro álgebras puras + diagnósticos + JSON
//!      ↑
//!   abaco-lang       AST + forma canónica (fmt)
//!      ↑
//!   abaco-syntax     lexer + parser (EBNF RFC-0003)
//!      ↑
//!   abaco-app        pipeline de verificación (env → infer → assign → check)
//!      ↑              ↑
//!   abaco-ir        abaco-tools
//!   IR SSA, intérprete,   LSP (M27–29), paquetes (O-6), corpus
//!   backend C99
//!      ↑              ↑
//!   abaco_checker (este crate: facade + CLI `abaco_checker`)
//! ```
//!
//! El facade RE-EXPORTA cada crate bajo su nombre histórico
//! (`abaco_checker::domain::…`, `::lang`, `::syntax`, `::app`, `::ir`,
//! `::tools`) — la API pública y los 33 archivos de tests de aceptación
//! (m0…m32) NO cambian. El CLI orquesta: fuente → parse → check → IR →
//! interp/backend, más los modos `--fmt`, `lsp`, `pkg`, `--emit-*`,
//! `--bench`, `--manifest`, `--prove`, `--opt`.
//!
//! CERO DEPENDENCIAS EXTERNAS — por diseño (RFC M0): toda la cadena
//! compila con la biblioteca estándar.

pub use abaco_app as app;
pub use abaco_domain as domain;
pub use abaco_ir as ir;
pub use abaco_lang as lang;
pub use abaco_syntax as syntax;
pub use abaco_tools as tools;
