//! Batería M22: PERCENTILES Y MODA — estadística de orden en std.stat.
//!
//! `std.stat` completa la estadística de orden de M17: `ordena` (selección
//! privada, espejo de mediana) alimenta dos funciones nuevas:
//!
//! * `percentil(v, p)` — nearest-rank ⌈p·n/100⌉. La demostración del índice
//!   es PURA y vivió TRES lecciones: (1) min/max por identidad 'abs no es
//!   demostrable por intervalos independientes (el propagador pierde la
//!   correlación entre sumando y |diferencia|) — el contrato vive en la
//!   COTA DEL TIPO (`type RangoPct = Decimal<2, 0> where 1 .. 99`, M4):
//!   llamar con p fuera de [1, 99] es E0501 en la LLAMADA; (2) el intervalo
//!   de 'div ERA MODE-BLIND ([⌊lo⌋, ⌈hi⌉] de TODOS los modos — sound pero
//!   no prueba techos: ⌈0.01⌉ = 1 caía a ⌊0.01⌋ = 0) — el checker ahora
//!   es MODE-AWARE (espejo de 'sqrt M17: la imagen del modo sobre cada
//!   combo, exacta) y el techo queda demostrado sin identidad de rescate;
//!   (3) el alcance lineal v0.1 limita las dims a 64 (E0402 con C ≤ 65).
//! * `moda(v)` — la racha más larga del ordenado, posición primera/última
//!   por escaneo j (asignaciones φ-mergeables, sin contadores: M15). El
//!   guard `if i > 1` era un bug latente (saltaba la racha de S[1]: con
//!   todos distintos retornaba el 2º menor) — eliminado. En empates
//!   retorna el PRIMER valor modal (el menor). El escaneo compara Dec↔Dec,
//!   pero `if i > 1` mezclaba la var de loop Int con el literal Dec y
//!   reveló que el runtime explotaba en TODA aritmética/comparación
//!   mixta Int↔Dec — el intérprete ahora promueve el entero a
//!   Decimal<0, 0> (subconjunto; el unificador ya aceptaba la mezcla).
//!
//! Frentes: A. oráculo (cliente estadistica.aba + ROM directa), B. negativa
//! E0501 (el tipo manda), C. e2e gcc, D. regresión del corpus.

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

const EST: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/estadistica.aba");

// ─── A. Oráculo ──────────────────────────────────────────────────────────────

#[test]
fn m22_p25_nearest_rank() {
    // ⌈25·5/100⌉ = ⌈1.25⌉ = 2 → S[2] = 2 (el ordenado [1;2;2;3;4]).
    let ir = load_project(EST).expect("proyecto estadistica");
    let r = interp::Interp::run_entry(&ir, "p25", &[]).expect("sin abort");
    assert_eq!(r.show(), "2.000000", "{}", r.show());
}

#[test]
fn m22_p50_redondea_arriba() {
    // ⌈50·5/100⌉ = ⌈2.5⌉ = 3 → S[3] = 2: el nearest-rank SIEMPRE toma techo.
    let ir = load_project(EST).expect("proyecto estadistica");
    let r = interp::Interp::run_entry(&ir, "p50", &[]).expect("sin abort");
    assert_eq!(r.show(), "2.000000", "{}", r.show());
}

#[test]
fn m22_p99_toca_el_extremo() {
    // ⌈99·5/100⌉ = ⌈4.95⌉ = 5 → S[5] = 4: el máximo del ordenado.
    let ir = load_project(EST).expect("proyecto estadistica");
    let r = interp::Interp::run_entry(&ir, "p99", &[]).expect("sin abort");
    assert_eq!(r.show(), "4.000000", "{}", r.show());
}

#[test]
fn m22_p1_es_el_minimo() {
    // ⌈1·5/100⌉ = ⌈0.05⌉ = 1 → S[1] = 1: el mínimo del ordenado. El techo
    // de 0.05 es 1 — el caso que el intervalo mode-blind hundía a ⌊0.05⌋ = 0.
    let ir = load_project(EST).expect("proyecto estadistica");
    let r = interp::Interp::run_entry(&ir, "p1", &[]).expect("sin abort");
    assert_eq!(r.show(), "1.000000", "{}", r.show());
}

#[test]
fn m22_moda_de_la_muestra() {
    // [3;1;2;4;2] ordenado [1;2;2;3;4]: la racha de 2 (largo 2) gana.
    let ir = load_project(EST).expect("proyecto estadistica");
    let r = interp::Interp::run_entry(&ir, "la_moda", &[]).expect("sin abort");
    assert_eq!(r.show(), "2.000000", "{}", r.show());
}

#[test]
fn m22_moda_todos_distintos_da_el_menor() {
    // [9;5;7] sin rachas repetidas: el PRIMER valor modal es el MENOR (5).
    // El guard `if i > 1` eliminado saltaba S[1] y retornaba 7.
    let ir = load_project(EST).expect("proyecto estadistica");
    let r = interp::Interp::run_entry(&ir, "moda_todos_distintos", &[]).expect("sin abort");
    assert_eq!(r.show(), "5.000000", "{}", r.show());
}

#[test]
fn m22_moda_singular() {
    // C = 1: la única racha es S[1]; sin guard también es correcto.
    let ir = load_project(EST).expect("proyecto estadistica");
    let r = interp::Interp::run_entry(&ir, "moda_singular", &[]).expect("sin abort");
    assert_eq!(r.show(), "42.000000", "{}", r.show());
}

#[test]
fn m22_percentil_desde_la_rom() {
    // Llamada DIRECTA a la ROM: v = [10;20;30;40;50], p = 50:
    // ⌈50·5/100⌉ = ⌈2.5⌉ = 3 → S[3] = 30. El genérico liga C = 5 por
    // unificación y el contrato RangoPct acepta 50 ∈ [1, 99].
    let ir = load_project(EST).expect("proyecto estadistica");
    let v = Val::mat(
        5,
        1,
        vec![
            dec(10000000, 6),
            dec(20000000, 6),
            dec(30000000, 6),
            dec(40000000, 6),
            dec(50000000, 6),
        ],
    );
    let r = interp::Interp::run_entry(&ir, "std.stat.percentil", &[v, dec(50, 0)]).expect("sin abort");
    assert_eq!(r.show(), "30.000000", "{}", r.show());
}

#[test]
fn m22_moda_empate_da_el_menor() {
    // Llamada DIRECTA a la ROM con empate: [7;7;2;9;9] ordenado
    // [2;7;7;9;9] — rachas de 7 y 9 (ambas largo 2): el PRIMER modal es 7.
    let ir = load_project(EST).expect("proyecto estadistica");
    let v = Val::mat(
        5,
        1,
        vec![
            dec(7000000, 6),
            dec(7000000, 6),
            dec(2000000, 6),
            dec(9000000, 6),
            dec(9000000, 6),
        ],
    );
    let r = interp::Interp::run_entry(&ir, "std.stat.moda", &[v]).expect("sin abort");
    assert_eq!(r.show(), "7.000000", "{}", r.show());
}

// ─── B. Negativa: el tipo manda (E0501 en la llamada) ────────────────────────

#[test]
fn m22_negativa_percentil_0_es_e0501() {
    // percentil(v, 0) viola el contrato RangoPct (where 1 .. 99): el
    // checker lo RECHAZA en la LLAMADA con E0501 — la demostración vive
    // en el tipo, no en clamps de runtime. El módulo entero no verifica.
    let dir = std::env::temp_dir().join(format!("aba_m22_neg_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("neg.aba");
    std::fs::write(
        &path,
        r#"module neg;

import std.stat.*;

export function p_cero() -> Decimal<12, 6> is
begin
    var v : Matrix<5, 1, Decimal<12, 6>> = [3.000000; 1.000000; 2.000000; 4.000000; 2.000000];
    return percentil(v, 0);
end p_cero;
"#,
    )
    .expect("escribir negativa");
    let project = link::discover(path.to_str().expect("ruta")).expect("clausura");
    let flat = link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, false);
    assert!(!out.ok, "percentil(v, 0) debía FALLAR el check");
    let rendered = out
        .diags
        .iter()
        .map(|d| d.render())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rendered.contains("E0501"), "esperaba E0501: {}", rendered);
    assert!(
        rendered.contains("p_cero"),
        "el span debía apuntar a la llamada: {}",
        rendered
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── C. e2e gcc (escalares exactos a 6 decimales) ────────────────────────────

fn run_cli(args: &[&str]) -> (std::process::Output, String, String) {
    let out = std::process::Command::new(BIN).args(args).output().expect("invocar CLI");
    let so = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n").to_string();
    let se = String::from_utf8_lossy(&out.stderr).to_string();
    (out, so, se)
}

#[test]
fn m22_e2e_gcc() {
    let dir = std::env::temp_dir().join(format!("aba_m22_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let (out, _so, se) = run_cli(&["--emit-c", EST, dir.to_str().expect("ruta")]);
    assert!(out.status.success(), "emit-c: {}", se);
    std::fs::write(
        dir.join("main.c"),
        r#"#include <stdio.h>
#include "estadistica.h"
/* M22: las fns EXACTAS sin Result retornan aba_i128 plano (escala 6). */
static void imp(const char *tag, aba_i128 v) {
    aba_i128 a = v < 0 ? -v : v;
    printf("%s%s%lld.%06lld\n", tag, v < 0 ? "-" : "",
           (long long)(a / 1000000), (long long)(a % 1000000));
}
int main(void) {
    imp("p25=", abada_estadistica_p25());
    imp("p50=", abada_estadistica_p50());
    imp("p99=", abada_estadistica_p99());
    imp("p1=", abada_estadistica_p1());
    imp("moda=", abada_estadistica_la_moda());
    imp("dist=", abada_estadistica_moda_todos_distintos());
    imp("sing=", abada_estadistica_moda_singular());
    return 0;
}
"#,
    )
    .expect("driver");
    let bpath = dir.join("prog");
    let comp = std::process::Command::new("cc")
        .arg(dir.join("estadistica.c"))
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
        "el C de M22 debe compilar y enlazar (-lm): {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = std::process::Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success(), "sin aborts: {}", String::from_utf8_lossy(&run.stderr));
    let so = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(
        so.trim(),
        "p25=2.000000\np50=2.000000\np99=4.000000\np1=1.000000\nmoda=2.000000\ndist=5.000000\nsing=42.000000",
        "{}",
        so
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── D. Regresión ────────────────────────────────────────────────────────────

#[test]
fn m22_corpus_sigue_verde() {
    for f in [
        "estadistica.aba",
        "eigen.aba",
        "mecanica.aba",
        "geo.aba",
        "simstat.aba",
        "analisis.aba",
        "stdcliente.aba",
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
