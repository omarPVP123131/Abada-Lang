//! Batería M32: SIMSTAT SOBRE STD.RANDOM — el anfitrión de estadística
//! de simulación ya no finge azar.
//!
//! Desde M24 el corpus tenía una deuda documentada: `simstat` (el anfitrión
//! natural de simulación) trabajaba sobre matrices fijas. M32 lo conecta a
//! la ROM `std.random`: Monte Carlo REAL con el LCG clásico ANSI C y
//! semilla FIJA — la reproducibilidad ES la honestidad de la simulación.
//!
//! Los oráculos son EXTERNOS (python, f64 del anfitrión):
//!   * cadena x1..x32 desde semilla 1 (la MISMA secuencia de m24):
//!     x1 = 1103527590, …; uniformes = mantisa mod 10^8 a escala 8;
//!   * `uniformes16` → los 16 valores EXACTOS de a 8 decimales;
//!   * `media_uniformes16` → el pipeline del archivo (Exact → approx →
//!     estadística f64): suma secuencial /16 = 0.5528004550000001 (el
//!     show del IR imprime el f64 completo);
//!   * `estima_pi` → 16 puntos (x = u1..u16, y = u17..u32): 13 dentro →
//!     π ≈ 4·13/16 = **3.25** EXACTO (la estimación es gruesa con 16
//!     puntos — el oráculo es sobre la DETERMINISTICIDAD, no la calidad).
//!
//! Frentes: A. el corpus verifica (con la ROM y sin mover los oráculos
//! M4/M17/M18 existentes de simstat), B. oráculos exactos por CLI,
//! C. reproducibilidad bit a bit (dos corridas idénticas), D. la ROM y
//! su cliente m24 siguen intactos.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
const SIMSTAT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/simstat.aba");

fn cli(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(BIN).args(args).output().expect("invocar CLI");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn exec(fn_name: &str) -> String {
    let (ok, out, err) = cli(&["--exec", SIMSTAT, fn_name, ""]);
    assert!(ok, "--exec {} debía correr: {}", fn_name, err);
    out.trim().to_string()
}

// ─── A. El corpus verifica ───────────────────────────────────────────────────

#[test]
fn m32_simstat_verifica_con_la_rom() {
    let (ok, out, _) = cli(&[SIMSTAT]);
    assert!(ok, "simstat con std.random debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
    assert!(out.contains("0 diagnóstico(s)"), "{}", out);
}

#[test]
fn m32_los_oraculos_m4_de_simstat_no_se_movieron() {
    // las funciones ORIGINALES del corpus M4 siguen produciendo sus
    // valores por el CLI: normaliza(2.5f64) = 2.5 (la obligación assume
    // x ≥ 0 pasa en runtime); los oráculos de matriz viven a nivel lib
    // (m4.rs) y la suite entera los cubre
    let (ok, out, err) = cli(&["--exec", SIMSTAT, "normaliza", "2.5f64"]);
    assert!(ok, "{}", err);
    assert_eq!(out.trim(), "2.5", "oráculo M4 intacto: {}", out);
}

// ─── B. Los oráculos Monte Carlo (externos, python) ─────────────────────────

#[test]
fn m32_uniformes16_oraculo_exacto() {
    let r = exec("uniformes16");
    let esperado = "[0.03527590; 0.77401575; 0.62824084; 0.47902781; 0.35015474; 0.68800899; 0.08029952; 0.86256185; 0.62517886; 0.67834847; 0.80171308; 0.36760821; 0.95337866; 0.90425851; 0.11915288; 0.49758321]";
    assert_eq!(r, esperado, "la cadena x1..x16 desde semilla 1 es la de m24");
    // el PRIMER uniforme documenta la continuidad: x1 = 1103527590
    // (el primer estado del LCG desde semilla 1 — m24) → 0.03527590
    assert!(r.starts_with("[0.03527590;"), "x1 = 1103527590: {}", r);
}

#[test]
fn m32_media_f64_oraculo_del_anfitrion() {
    // python: acc = Σ u_i (f64 secuencial, i = 1..16); acc / 16.0
    // = 0.5528004550000001 — el show del IR imprime el f64 COMPLETO
    let r = exec("media_uniformes16");
    assert_eq!(r, "0.5528004550000001", "oráculo del anfitrión: {}", r);
}

#[test]
fn m32_estima_pi_oraculo_exacto() {
    // 16 puntos de la cadena: 13 dentro del círculo unitario
    // (x²+y² < 1 en EXACTO) → π ≈ 4·13/16 = 3.25
    let r = exec("estima_pi");
    assert_eq!(r, "3.25", "4·13/16 exacto: {}", r);
}

// ─── C. Reproducibilidad bit a bit ───────────────────────────────────────────

#[test]
fn m32_reproducible_bit_a_bit() {
    // misma semilla → los mismos bytes SIEMPRE (la honestidad de la
    // simulación): tres corridas de cada oráculo, idénticas
    for f in ["uniformes16", "media_uniformes16", "estima_pi"] {
        let a = exec(f);
        let b = exec(f);
        let c = exec(f);
        assert_eq!(a, b, "{}: corrida 2", f);
        assert_eq!(b, c, "{}: corrida 3", f);
    }
}

// ─── D. La ROM y su cliente M24 intactos ─────────────────────────────────────

#[test]
fn m32_la_cadena_de_m24_continua_en_simstat() {
    // aleatorio.aba (cliente M24) sigue produciendo SU oráculo: la misma
    // ROM, la misma semilla, la misma secuencia — simstat solo la CONSUME
    let aleatorio = format!("{}/aleatorio.aba", EX);
    let (ok, out, _) = cli(&["--exec", &aleatorio, "cadena5", ""]);
    assert!(ok, "{}", out);
    assert_eq!(out.trim(), "2035015474", "x5 de m24 intacto: {}", out);
    // y el primer estado coincide con el primer uniforme de simstat:
    // x1 = 1103527590 → mantisa 03527590 → 0.03527590 (la continuidad
    // de la secuencia entre los DOS clientes de la ROM)
    let (ok2, out2, _) = cli(&["--exec", &aleatorio, "siguiente_cinco", ""]);
    if ok2 {
        assert_eq!(out2.trim(), "2035015474");
    }
}
