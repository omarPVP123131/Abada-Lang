//! Batería M24: RNG DETERMINISTA EXACTO — std.random + 'mod de forma exacta.
//!
//! La mitad RNG del pendiente "I/O de datos y RNG": azar REPRODUCIBLE en
//! aritmética exacta. `std.random` implementa el LCG clásico ANSI C
//! (x' = (1103515245·x + 12345) mod 2^31) con las pruebas EN EL TIPO:
//!
//! * Período COMPLETO 2^31 por Hull-Dobell (c = 12345 impar, coprimo con
//!   2^31; a − 1 = 1103515244 divisible por 4) — citado, no presumido.
//! * Sin punto fijo degenerado: x = 0 → c ≠ 0 (Park-Miller sí absorbería).
//! * El producto x·a alcanza 2.37×10^18 — Decimal<19, 0> lo DEMUESTRA.
//! * `'mod` con FORMA EXACTA (M24 en el checker, espejo del MODE-AWARE
//!   de M22): el intervalo de x 'mod(k) era [0, hi_m] — sound pero flojo
//!   por 1 ulp; ahora es [0, hi_m − 1] porque |r| < |m| es ESTRICTO.
//!   Con eso, dado = x 'mod(6) + 1 ∈ [1, 6], moneda ∈ [0, 1] y
//!   azar_pct ∈ [0, 99] quedan DEMOSTRADOS sin clamps.
//! * El where del retorno es el RANGO PROBADO, no el aspiracional:
//!   uniformo01 retorna `Decimal<8, 8> where 0.0 .. 0.99999999` — 1.0 no
//!   es representable (8 dígitos, 8 decimales) y un contrato flojo rompe
//!   la asignación en el cliente (E0501 con el intervalo del CONTRATO).
//! * Los where-tipos de la ROM no se usan en firmas de cliente (E9990,
//!   limitación documentada): el cliente declara los suyos — comparación
//!   ESTRUCTURAL (patrón Tasa de stdcliente).
//! * Honestidad sobre la calidad (documentada, no escondida): los bits
//!   bajos del LCG clásico alternan paridad en estados consecutivos —
//!   el oráculo lo MUESTRA: monedas(x1..x8) = 0,1,0,1,0,1,0,1.
//!
//! Frentes: A. oráculo (cliente aleatorio.aba + ROM directa, contra
//! python), B. negativa E0501, C. e2e gcc, D. regresión del corpus.

use abada_checker::app::check;
use abada_checker::app::env::Env;
use abada_checker::app::link;
use abada_checker::ir::interp::{self, Val};
use abada_checker::ir::lower::lower_module;

const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");

fn load_project(path: &str) -> Result<abada_checker::ir::IrModule, String> {
    let project = link::discover(path)?;
    let flat = link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, false);
    if !out.ok {
        return Err(out
            .diags
            .iter()
            .map(|d| d.render())
            .collect::<Vec<_>>()
            .join("\n"));
    }
    for d in &flat {
        let o = check::check_module(d);
        assert!(o.ok, "la dependencia {} debía verificar", d.name);
    }
    let env = check::project_env(&project.main, &flat).map_err(|d| d.render())?;
    let main_ir = lower_module(&project.main, &env)?;
    let mut dep_irs = Vec::new();
    for d in &flat {
        let e = Env::build(d).expect("entorno de la dependencia");
        dep_irs.push(lower_module(d, &e).expect("bajada de la dependencia"));
    }
    abada_checker::ir::link::link(main_ir, dep_irs)
}

fn dec(m: i128, s: u8) -> Val {
    Val::dec(m, s)
}

const ALE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/aleatorio.aba");

// ─── A. Oráculo (contra python: x' = (1103515245·x + 12345) mod 2^31) ────────

#[test]
fn m24_siguiente_desde_uno() {
    // x0 = 1 → x1 = 1103515245·1 + 12345 = 1103527590 (sin tocar el mod).
    let ir = load_project(ALE).expect("proyecto aleatorio");
    let r = interp::Interp::run_entry(&ir, "std.random.siguiente", &[dec(1, 0)]).expect("sin abort");
    assert_eq!(r.show(), "1103527590", "{}", r.show());
}

#[test]
fn m24_cadena5() {
    // Cinco pasos desplegados desde 1: x5 = 2035015474 (python).
    let ir = load_project(ALE).expect("proyecto aleatorio");
    let r = interp::Interp::run_entry(&ir, "cadena5", &[]).expect("sin abort");
    assert_eq!(r.show(), "2035015474", "{}", r.show());
}

#[test]
fn m24_dados_5() {
    // dado(x_i) = x_i mod 6 + 1 sobre x1..x5 = [1; 4; 5; 2; 5].
    // La paridad alterna (x1 par → {1,3,5}; x2 impar → {2,4,6}...).
    let ir = load_project(ALE).expect("proyecto aleatorio");
    let r = interp::Interp::run_entry(&ir, "dados_5", &[]).expect("sin abort");
    assert_eq!(r.show(), "[1; 4; 5; 2; 5]", "{}", r.show());
}

#[test]
fn m24_monedas_8_alternancia_visible() {
    // moneda(x_i) = x_i mod 2 sobre x1..x8 = [0; 1; 0; 1; 0; 1; 0; 1] —
    // la alternancia perfecta de los bits bajos, VISIBLE en el oráculo
    // (la honestidad documentada de la cabecera de std.random).
    let ir = load_project(ALE).expect("proyecto aleatorio");
    let r = interp::Interp::run_entry(&ir, "monedas_8", &[]).expect("sin abort");
    assert_eq!(r.show(), "[0; 1; 0; 1; 0; 1; 0; 1]", "{}", r.show());
}

#[test]
fn m24_conteo_caras() {
    // La suma de ocho monedas ∈ [0, 8] DEMOSTRADO por intervalos; el
    // valor real es 4 (cuatro estados impares en la cadena).
    let ir = load_project(ALE).expect("proyecto aleatorio");
    let r = interp::Interp::run_entry(&ir, "conteo_caras", &[]).expect("sin abort");
    assert_eq!(r.show(), "4", "{}", r.show());
}

#[test]
fn m24_media_uniformes() {
    // Media de ocho uniformos01 encadenados: la suma exacta es
    // 3.89758540 → 3.89758540/8 = 0.487198175 EXACTO → half_even a
    // escala 8 = 0.48719818 (el 5 del empate sube al 8 par).
    let ir = load_project(ALE).expect("proyecto aleatorio");
    let r = interp::Interp::run_entry(&ir, "media_uniformes", &[]).expect("sin abort");
    assert_eq!(r.show(), "0.48719818", "{}", r.show());
}

#[test]
fn m24_porcentaje() {
    // azar_pct(x3) = 662824084 mod 100 = 84.
    let ir = load_project(ALE).expect("proyecto aleatorio");
    let r = interp::Interp::run_entry(&ir, "porcentaje", &[]).expect("sin abort");
    assert_eq!(r.show(), "84", "{}", r.show());
}

#[test]
fn m24_semilla_normaliza() {
    // semilla(20261127) = 20261127 mod 2^31 — una fecha cae dentro del
    // dominio sin cambio; el Ada mod con divisor positivo devuelve ≥ 0
    // incluso para x < 0 (M13).
    let ir = load_project(ALE).expect("proyecto aleatorio");
    let r = interp::Interp::run_entry(&ir, "siembra", &[]).expect("sin abort");
    assert_eq!(r.show(), "20261127", "{}", r.show());
}

#[test]
fn m24_mod_forma_exacta_desde_la_rom() {
    // La forma EXACTA del 'mod, probada desde la ROM: dado(x1) con
    // x1 = 1103527590: 1103527590 mod 6 = 0 → dado = 1. El intervalo
    // de x 'mod(6) es [0, 5] (no [0, 6]) — sin eso, el where 1..6
    // del retorno no demostraría.
    let ir = load_project(ALE).expect("proyecto aleatorio");
    let r = interp::Interp::run_entry(&ir, "std.random.dado", &[dec(1103527590, 0)]).expect("sin abort");
    assert_eq!(r.show(), "1", "{}", r.show());
}

// ─── B. Negativa: el where manda en la llamada ───────────────────────────────

#[test]
fn m24_negativa_e0501_estado() {
    // siguiente(−1): el argumento −1 viola Estado (where 0 .. 2^31−1) —
    // E0501 EN LA LLAMADA (el tipo manda, M22/M23).
    let dir = std::env::temp_dir().join(format!("aba_m24_neg_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("neg.aba");
    std::fs::write(
        &path,
        r#"module neg;

import std.random.*;

type Estado = Decimal<10, 0> where 0 .. 2147483647;

export function rompe() -> Estado is
begin
    var s : Estado = 1;
    s := siguiente(-1);
    return s;
end rompe;
"#,
    )
    .expect("escribir negativa");
    let project = link::discover(path.to_str().expect("ruta")).expect("clausura");
    let flat = link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, false);
    assert!(!out.ok, "siguiente(-1) debía FALLAR el check");
    let rendered = out
        .diags
        .iter()
        .map(|d| d.render())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rendered.contains("E0501"), "esperaba E0501: {}", rendered);
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── C. e2e gcc (estados/dados exactos, escala 0 y 1) ────────────────────────

fn run_cli(args: &[&str]) -> (std::process::Output, String, String) {
    let out = std::process::Command::new(BIN).args(args).output().expect("invocar CLI");
    let so = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n").to_string();
    let se = String::from_utf8_lossy(&out.stderr).to_string();
    (out, so, se)
}

#[test]
fn m24_e2e_gcc() {
    let dir = std::env::temp_dir().join(format!("aba_m24_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let (out, _so, se) = run_cli(&["--emit-c", ALE, dir.to_str().expect("ruta")]);
    assert!(out.status.success(), "emit-c: {}", se);
    std::fs::write(
        dir.join("main.c"),
        r#"#include <stdio.h>
#include "aleatorio.h"
/* M24: cadena5/conteo_caras retornan aba_i128 plano; las matrices void out. */
static void impmat(const char *tag, const aba_i128 *m, int n, int s) {
    printf("%s[", tag);
    long long p = 1, k;
    for (k = 0; k < s; k++) p *= 10;
    for (int i = 0; i < n; i++) {
        aba_i128 v = m[i];
        aba_i128 a = v < 0 ? -v : v;
        if (s == 0)
            printf("%s%s%lld", i ? ";" : "", v < 0 ? "-" : "", (long long)a);
        else
            printf("%s%s%lld.%0*lld", i ? ";" : "", v < 0 ? "-" : "",
                   (long long)(a / p), (int)s, (long long)(a % p));
    }
    printf("]\n");
}
int main(void) {
    printf("x5=%lld\n", (long long)abada_aleatorio_cadena5());
    aba_i128 d[5];
    abada_aleatorio_dados_5(d);
    impmat("dados=", d, 5, 0);
    aba_i128 m[8];
    abada_aleatorio_monedas_8(m);
    impmat("monedas=", m, 8, 0);
    printf("caras=%lld\n", (long long)abada_aleatorio_conteo_caras());
    return 0;
}
"#,
    )
    .expect("driver");
    let bpath = dir.join("prog");
    let comp = std::process::Command::new("cc")
        .arg(dir.join("aleatorio.c"))
        .arg(dir.join("main.c"))
        .arg("-I")
        .arg(&dir)
        .arg("-lm")
        .arg("-o")
        .arg(&bpath)
        .output()
        .expect("invocar cc");
    assert!(
        comp.status.success(),
        "el C de M24 debe compilar y enlazar (-lm): {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = std::process::Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success(), "sin aborts: {}", String::from_utf8_lossy(&run.stderr));
    let so = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(
        so.trim(),
        "x5=2035015474\ndados=[1;4;5;2;5]\nmonedas=[0;1;0;1;0;1;0;1]\ncaras=4",
        "{}",
        so
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── D. Regresión ────────────────────────────────────────────────────────────

#[test]
fn m24_corpus_sigue_verde() {
    for f in [
        "aleatorio.aba",
        "iterativo.aba",
        "estadistica.aba",
        "eigen.aba",
        "mecanica.aba",
        "geo.aba",
        "simstat.aba",
        "analisis.aba",
        "stdcliente.aba",
        "cliente.aba",
        "dinamica.aba",
        "facturacion.aba",
        "patrones.aba",
        "presupuesto.aba",
        "statslib.aba",
    ] {
        let p = format!("{}/{}", EX, f);
        let project = link::discover(&p).expect("clausura");
        let flat = link::flatten(&project.deps);
        let out = check::check_project(&project.main, &flat, false);
        assert!(
            out.ok,
            "{} debía verificar: {:?}",
            f,
            out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
        );
    }
}
