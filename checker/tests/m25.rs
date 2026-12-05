//! Batería M25: IDENTIDAD DE EXPRESIONES — el intervalo rastrea al mismo
//! identificador y jubila los workarounds 'abs sobre cuadrados.
//!
//! La limitación documentada desde M17 ("el intervalo del producto NO
//! rastrea identidad de expresiones") se cierra: cuando ambos operandos
//! son el MISMO identificador, el checker refina el intervalo con la
//! operación que ES (no el producto de fronteras, que incluye el combo
//! cruzado lo·hi — ese puede "parecer" negativo):
//!
//! * `x − x = 0` EXACTO — el intervalo se contrae al punto [0, 0];
//! * `x · x = x²` — la imagen de t ↦ t² sobre [lo, hi]: [lo², hi²]
//!   (lo ≥ 0), [hi², lo²] (hi ≤ 0) o [0, max(|lo|,|hi|)²] (straddle);
//! * `v ∘ v` — cuadrado elemento a elemento ≥ 0 (Hadamard);
//! * `dot(v, v) = Σv² ≥ 0` — la reducción de un cuadrado conserva lo ≥ 0
//!   (el conteo escala positivo).
//!
//! SHALLOW y sound: mismo nombre = misma variable en el ámbito; NO se
//! intenta igualdad estructural profunda (dot(v, w) con w idéntico en
//! forma NO se refina — el contraste de soundness es exacto: dot(v, v)
//! cabe en un contrato `where 0.0 ..`, dot(v, w) es E0501).
//!
//! PAYOFF REAL en la ROM: los cinco workarounds 'abs sobre cuadrados
//! quedan JUBILADOS — jacobi/jacobi_eigen (`(th·th)'abs`, `(t·t)'abs`
//! ×2 cada uno) y `raiz_media` (`dot(v, v)'abs` de M17) — sin mover un
//! bit de los GOLDEN (la suite M17/M20/M21 sigue verde).
//!
//! Frentes: A. oráculo (energia_no_negativa + raiz_media + cuadrado/
//! reflexiva + dot de la ROM), B. negativas de soundness, C. e2e gcc,
//! D. regresión del corpus.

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

const ANA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/analisis.aba");

// ─── A. Oráculo ──────────────────────────────────────────────────────────────

#[test]
fn m25_energia_no_negativa() {
    // La demo canónica: dot(v, v) = Σv² cabe en el CONTRATO no-negativo
    // (`where 0.0 .. 4000000000000.0`) — antes de M25 esto era E0501.
    // v = [3; −4; 1; 2] → 9 + 16 + 1 + 4 = 30.
    let ir = load_project(ANA).expect("proyecto analisis");
    let v = Val::mat(4, 1, vec![dec(3000000, 6), dec(-4000000, 6), dec(1000000, 6), dec(2000000, 6)]);
    let r = interp::Interp::run_entry(&ir, "energia_no_negativa", &[v]).expect("sin abort");
    assert_eq!(r.show(), "30.000000000000", "{}", r.show());
}

#[test]
fn m25_raiz_media_sin_abs() {
    // La función de M17 con el 'abs JUBILADO: dot(v, v) ≥ 0 demostrado por
    // identidad → 'div por rows ∈ [1, 4] → 'sqrt legal sin documentación.
    // √(30/4) = √7.5 = 2.738613 a escala 6.
    let ir = load_project(ANA).expect("proyecto analisis");
    let v = Val::mat(4, 1, vec![dec(3000000, 6), dec(-4000000, 6), dec(1000000, 6), dec(2000000, 6)]);
    let r = interp::Interp::run_entry(&ir, "raiz_media", &[v]).expect("sin abort");
    assert_eq!(r.show(), "Ok(2.738613)", "{}", r.show());
}

#[test]
fn m25_cuadrado_y_reflexiva() {
    // Cliente temporal con los dos refinamientos escalares: x·x cabe en
    // un where no-negativo (imagen de t²) y x − x cabe en [0, 0].
    let dir = std::env::temp_dir().join(format!("aba_m25_ok_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("ok.aba");
    std::fs::write(
        &path,
        r#"module ok;

type NoNeg = Decimal<25, 12> where 0.0 .. 1000000000000.0;
type Cero = Decimal<15, 6> where 0.0 .. 0.0;

export function cuadrado(x : Decimal<12, 6>) -> NoNeg is
begin
    return x * x;
end cuadrado;

export function reflexiva(x : Decimal<12, 6>) -> Cero is
begin
    return x - x;
end reflexiva;
"#,
    )
    .expect("escribir cliente");
    let ir = load_project(path.to_str().expect("ruta")).expect("identidad verifica");
    let x = dec(-2500000, 6); // −2.5: el intervalo ESTRADDA el 0 (el caso que "parecía" negativo)
    let c = interp::Interp::run_entry(&ir, "cuadrado", &[x.clone()]).expect("sin abort");
    assert_eq!(c.show(), "6.250000000000", "{}", c.show());
    let r = interp::Interp::run_entry(&ir, "reflexiva", &[x]).expect("sin abort");
    assert_eq!(r.show(), "0.000000", "{}", r.show());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m25_hadamard_misma_matriz() {
    // El refinamiento del Hadamard por cliente: v ∘ v es el cuadrado
    // elemento a elemento ≥ 0 (dot es azúcar del lower, sin función en
    // el IR — la suma del Hadamard ES la ruta dot). sum(v .* v) = 30.
    let dir = std::env::temp_dir().join(format!("aba_m25_had_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("had.aba");
    std::fs::write(
        &path,
        r#"module had;

import std.stat.*;

type NoNeg = Decimal<25, 12> where 0.0 .. 4000000000000.0;

export function suma_cuadrados(v : Matrix<4, 1, Decimal<12, 6>>) -> NoNeg is
begin
    return sum(v .* v);
end suma_cuadrados;
"#,
    )
    .expect("escribir cliente");
    let ir = load_project(path.to_str().expect("ruta")).expect("hadamard verifica");
    let v = Val::mat(4, 1, vec![dec(3000000, 6), dec(-4000000, 6), dec(1000000, 6), dec(2000000, 6)]);
    let r = interp::Interp::run_entry(&ir, "suma_cuadrados", &[v]).expect("sin abort");
    assert_eq!(r.show(), "30.000000000000", "{}", r.show());
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── B. Negativas de soundness: la identidad NO se presume ───────────────────

fn check_negativa(tag: &str, src: &str, esperado: &str) -> String {
    // dir ÚNICO por test: los tests de un binario corren en paralelo y dos
    // escrituras al mismo neg.aba se pisan (leído a medio escribir = "fin
    // de archivo"). El CI lo destapó; local era suerte de scheduling.
    let dir = std::env::temp_dir().join(format!("aba_m25_neg_{}_{}", std::process::id(), tag));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("neg.aba");
    std::fs::write(&path, src).expect("escribir negativa");
    let project = link::discover(path.to_str().expect("ruta")).expect("clausura");
    let flat = link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, false);
    let rendered = out
        .diags
        .iter()
        .map(|d| d.render())
        .collect::<Vec<_>>()
        .join("\n");
    let _ = std::fs::remove_dir_all(&dir);
    assert!(!out.ok, "debía FALLAR el check: {}", rendered);
    assert!(
        rendered.contains(esperado),
        "esperaba {}: {}",
        esperado,
        rendered
    );
    rendered
}

#[test]
fn m25_negativa_dot_distintos() {
    // dot(v, w) con w idéntico en forma: la identidad NO se presume para
    // identificadores distintos — el contrato no-negativo lo RECHAZA.
    check_negativa(
        "producto_distintos",
        r#"module neg;

import std.stat.*;

type NoNeg = Decimal<25, 12> where 0.0 .. 4000000000000.0;

export function rompe(v : Matrix<4, 1, Decimal<12, 6>>, w : Matrix<4, 1, Decimal<12, 6>>) -> NoNeg is
begin
    return dot(v, w);
end rompe;
"#,
        "E0501",
    );
}

#[test]
fn m25_negativa_producto_distintos() {
    // x·y con y distinto: el producto de fronteras incluye lo·hi < 0 —
    // el where no-negativo lo rechaza (la identidad es del mismo nombre).
    check_negativa(
        "resta_distintos",
        r#"module neg;

type NoNeg = Decimal<25, 12> where 0.0 .. 1000000000000.0;

export function rompe(x : Decimal<12, 6>, y : Decimal<12, 6>) -> NoNeg is
begin
    return x * y;
end rompe;
"#,
        "E0501",
    );
}

#[test]
fn m25_negativa_resta_distintos() {
    // x − y con y distinto: NO es 0 — el contrato [0, 0] lo rechaza.
    check_negativa(
        "dot_distintos",
        r#"module neg;

type Cero = Decimal<15, 6> where 0.0 .. 0.0;

export function rompe(x : Decimal<12, 6>, y : Decimal<12, 6>) -> Cero is
begin
    return x - y;
end rompe;
"#,
        "E0501",
    );
}

// ─── C. e2e gcc (escala 12 plana + Result escala 6) ──────────────────────────

fn run_cli(args: &[&str]) -> (std::process::Output, String, String) {
    let out = std::process::Command::new(BIN).args(args).output().expect("invocar CLI");
    let so = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n").to_string();
    let se = String::from_utf8_lossy(&out.stderr).to_string();
    (out, so, se)
}

#[test]
fn m25_e2e_gcc() {
    let dir = std::env::temp_dir().join(format!("aba_m25_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let (out, _so, se) = run_cli(&["--emit-c", ANA, dir.to_str().expect("ruta")]);
    assert!(out.status.success(), "emit-c: {}", se);
    std::fs::write(
        dir.join("main.c"),
        r#"#include <stdio.h>
#include "analisis.h"
/* M25: energia_no_negativa retorna aba_i128 plano (escala 12);
   raiz_media es Result escalar (aba_res, escala 6). */
static void imp12(const char *tag, aba_i128 v) {
    aba_i128 a = v < 0 ? -v : v;
    printf("%s%s%lld.%012lld\n", tag, v < 0 ? "-" : "",
           (long long)(a / 1000000000000LL), (long long)(a % 1000000000000LL));
}
int main(void) {
    aba_i128 v[4] = {3000000, -4000000, 1000000, 2000000};
    imp12("energia=", abada_analisis_energia_no_negativa(v, 4, 1));
    aba_res r = abada_analisis_raiz_media(v, 4, 1);
    if (r.ok) printf("rms=%lld.%06lld\n", (long long)(r.m / 1000000), (long long)(r.m % 1000000));
    else printf("rms=Err(%d)\n", r.err);
    return 0;
}
"#,
    )
    .expect("driver");
    let bpath = dir.join("prog");
    let comp = std::process::Command::new("cc")
        .arg(dir.join("analisis.c"))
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
        "el C de M25 debe compilar y enlazar (-lm): {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = std::process::Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success(), "sin aborts: {}", String::from_utf8_lossy(&run.stderr));
    let so = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(
        so.trim(),
        "energia=30.000000000000\nrms=2.738613",
        "{}",
        so
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── D. Regresión ────────────────────────────────────────────────────────────

#[test]
fn m25_corpus_sigue_verde() {
    for f in [
        "analisis.aba",
        "aleatorio.aba",
        "iterativo.aba",
        "estadistica.aba",
        "eigen.aba",
        "mecanica.aba",
        "geo.aba",
        "simstat.aba",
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
