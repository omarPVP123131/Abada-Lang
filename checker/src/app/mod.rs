//! Capa de APLICACIÓN: el pipeline del checker (RFC-0001 §4, bloque 2).
//!
//! * [`env`]   — entorno: resolución de unidades, tipos y firmas de funciones.
//! * [`infer`] — inferencia de expresiones: combina las cuatro álgebras del
//!               dominio y produce firmas (`Sig`) con intervalos demostrados.
//! * [`assign`] — regla de asignación §3.7 (unidades → universo → escala → rango)
//!                y aserciones de anotación (R10/E0205).
//! * [`check`] — orquestación: recorre módulos y funciones, acumula diagnósticos
//!               y el manifiesto de conversiones exactas registradas.
//! * [`link`]  — M6: descubrimiento de proyectos multi-módulo (clausura de
//!               imports desde archivos hermanos).
//! * [`lsp`]   — M27: servidor de lenguaje LSP sobre stdio (JSON-RPC 2.0):
//!               diagnósticos publicados + forma canónica M26 + símbolos.
//! * [`pkg`]   — M31: gestor de paquetes (O-6): manifiesto + vendor
//!               content-addressed + lock determinista.
//! * [`stdlib`] — M7: la stdlib embebida en el binario (`std.*` vive en el
//!               ejecutable, como una ROM; no se busca en disco).
//!
//! Puerto de extensión (inversión de dependencias): `infer` consume intervalos
//! vía las operaciones del dominio; reemplazar el motor clásico por aritmética
//! afín (v0.2 del prototipo) o por un solver SMT para dims (flag `--solver=smt`)
//! no cambia esta capa — solo la implementación del dominio.

pub mod assign;
pub mod check;
pub mod env;
pub mod infer;
pub mod link;
pub mod lsp;
pub mod pkg;
pub mod stdlib;
