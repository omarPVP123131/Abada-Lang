//! `abada-app` — el pipeline de VERIFICACIÓN de Ábada (RFC-0001 §4).
//!
//! * [`env`]   — el entorno: resolución de unidades, tipos y firmas
//!   (`Env::build` desde un `Module`; `inject_external` inyecta las firmas
//!   exportadas de las dependencias, M6).
//! * [`infer`] — la inferencia de expresiones: combina las cuatro álgebras
//!   del dominio y produce firmas (`Sig`) con intervalos demostrados;
//!   identidad M25, 'mod de forma exacta M22/M24.
//! * [`assign`] — la regla de asignación §3.7 (unidades → universo →
//!   escala → rango) y las aserciones de anotación (R10/E0205).
//! * [`check`] — la orquestación: recorre módulos y funciones, acumula
//!   diagnósticos, el manifiesto de conversiones exactas y las obligaciones
//!   `assume` (M3/M4).
//! * [`link`]  — linking multi-módulo (M6): clausura de imports desde
//!   archivos hermanos + `vendor/` del paquete (M31, walk-up máx 4);
//!   `std.*` vive EMBEBIDO en el binario (ROM, [`stdlib`]).
//! * [`stdlib`] — la stdlib embebida (`include_str!`): money, si, stat,
//!   linalg, random.
//!
//! Puerto de extensión (inversión de dependencias): `infer` consume
//! intervalos vía las operaciones del dominio — reemplazar el motor por
//! aritmética afín o por un solver SMT para dims no cambia esta capa.

pub mod assign;
pub mod check;
pub mod env;
pub mod infer;
pub mod link;
pub mod stdlib;
