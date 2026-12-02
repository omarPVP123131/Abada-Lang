//! `abaco-tools` — la capa de HERRAMIENTAS sobre el checker verificado.
//!
//! * [`lsp`]    — el servidor de lenguaje (M27–M29): JSON-RPC 2.0 sobre
//!   stdio SIN dependencias; publishDiagnostics (E0xxx con rango), la
//!   forma canónica M26 como servicio (formatting), símbolos, hover con
//!   firma INFERIDA, completions, definition, highlight y re-publicación
//!   por cambios en disco.
//! * [`pkg`]    — el gestor de paquetes (O-6, M31): `abaco.pkg` +
//!   `vendor/` content-addressed (FNV-1a 64) + `abaco.lock` determinista.
//! * [`corpus`] — infraestructura de pruebas: módulos canónicos construidos
//!   a mano + mutaciones esperadas (M0).

pub mod corpus;
pub mod fmt;
pub mod lsp;
pub mod pkg;
