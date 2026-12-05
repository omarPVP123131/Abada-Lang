//! Batería M23: DOMINANCIA DIAGONAL DEMOSTRADA — la división sin checked.
//!
//! `std.linalg` completó el álgebra resolutiva con el ESPEJO de solve:
//! cuando el TIPO demuestra que el divisor excluye al 0, la división es
//! 'div PLANA — sin Result, sin rescate. La demostración viaja por las
//! cotas where (M4) sobre la PARTICIÓN D + F del sistema:
//!
//! * `DiagDomo = Decimal<12, 4> where 10.0000 .. 100.0000` — d ≥ 10 > 0;
//! * `FueraDomo = Decimal<12, 4> where -1.0000 .. 1.0000` — |f| ≤ 1;
//! * C ≤ 8 ⇒ Σ_j |f_ij| ≤ 8 < 10 ≤ d_i — dominancia estricta DEMOSTRADA
//!   POR INTERVALOS: la hipótesis del teorema de Gauss-Seidel para
//!   dominantes estrictas (convergencia, factor ≤ 0.7 por pasada).
//!
//! Tres hallazgos del hito: (1) la cota where del elemento SOBREVIVE al
//! acceso (diag[i, 1] llega con inferido [10.0000 .. 100.0000] — el
//! contraste es quirúrgico: el MISMO 'div con divisor plano es E0601);
//! (2) el barrido CONTRAE el intervalo de x — (b_max + 8·|x|)/10 < |x|
//! declarado (10 > 8) — el tipo del retorno es el PUNTO FIJO: la pasada
//! no puede divergir; (3) los límites de bucle exigen genéricos Dim
//! (E0402 con un escalar where-typed) — un driver k-sweeps es imposible
//! y el DESPLIEGUE explícito de barridos es el patrón honesto para la
//! evolución de datos entre pasadas (cada pasada, intervalo demostrable
//! en una vuelta).
//!
//! Frentes: A. oráculo (cliente iterativo.aba + ROM directa + borde
//! C = 8), B. negativas (E0601 contraste + E0501 where), C. e2e gcc,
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

const ITER: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/iterativo.aba");

// ─── A. Oráculo ──────────────────────────────────────────────────────────────

#[test]
fn m23_barrido_1() {
    // Un barrido desde x0 = 0, EXACTO a mano: x1 = 10/30 = 0.333333,
    // x2 = (20 − 0.5·x1)/40 = 0.495833, x3 = (30 + 0.5·x1 − 0.25·x2)/50
    // = 0.600854 — cada 'div sin checked (el tipo demostró el divisor).
    let ir = load_project(ITER).expect("proyecto iterativo");
    let r = interp::Interp::run_entry(&ir, "barrido_1", &[]).expect("sin abort");
    assert_eq!(
        r.show(),
        "[0.333333; 0.495833; 0.600854]",
        "{}",
        r.show()
    );
}

#[test]
fn m23_barrido_3_desplegado() {
    // Tres barridos DESPLEGADOS (sin bucle sobre evolución de datos):
    // la sucesión converge al x* del sistema (contracción ≤ 0.025 aquí).
    let ir = load_project(ITER).expect("proyecto iterativo");
    let r = interp::Interp::run_entry(&ir, "barrido_3", &[]).expect("sin abort");
    assert_eq!(
        r.show(),
        "[0.330201; 0.488362; 0.600860]",
        "{}",
        r.show()
    );
}

#[test]
fn m23_rom_directa_3x3() {
    // Llamada DIRECTA a la ROM con la partición del cliente: el genérico
    // liga C = 3 y los tipos locales del cliente satisfacen ESTRUCTURAL-
    // MENTE los where-tipos de la ROM (patrón Tasa de stdcliente).
    let ir = load_project(ITER).expect("proyecto iterativo");
    let diag = Val::mat(3, 1, vec![dec(300000, 4), dec(400000, 4), dec(500000, 4)]);
    let fuera = Val::mat(
        3,
        3,
        vec![
            dec(0, 4),
            dec(5000, 4),
            dec(-2500, 4),
            dec(5000, 4),
            dec(0, 4),
            dec(5000, 4),
            dec(-5000, 4),
            dec(2500, 4),
            dec(0, 4),
        ],
    );
    let b = Val::mat(3, 1, vec![dec(100000, 4), dec(200000, 4), dec(300000, 4)]);
    let x0 = Val::mat(3, 1, vec![dec(0, 6), dec(0, 6), dec(0, 6)]);
    let r = interp::Interp::run_entry(&ir, "std.linalg.barrido_gs", &[diag, fuera, b, x0])
        .expect("sin abort");
    assert_eq!(r.show(), "[0.333333; 0.495833; 0.600854]", "{}", r.show());
}

#[test]
fn m23_borde_dominancia_c8() {
    // El BORDE del contrato: C = 8 con d = 10 y TODOS los f = 1 —
    // Σ_j |f_ij| = 8 < 10 = d_i (dominancia estricta por UN dígito).
    // Barrido desde 0: x_i = 0.1·0.9^(i−1) — la contracción visible en
    // el iterado mismo: [0.1; 0.09; 0.081; 0.0729; 0.06561; 0.059049;
    // 0.053144; 0.047830] (los dos últimos redondean a escala 6).
    let ir = load_project(ITER).expect("proyecto iterativo");
    let diag = Val::mat(8, 1, vec![dec(100000, 4); 8]);
    let fuera = Val::mat(8, 8, vec![dec(10000, 4); 64]);
    let b = Val::mat(8, 1, vec![dec(10000, 4); 8]);
    let x0 = Val::mat(8, 1, vec![dec(0, 6); 8]);
    let r = interp::Interp::run_entry(&ir, "std.linalg.barrido_gs", &[diag, fuera, b, x0])
        .expect("sin abort");
    assert_eq!(
        r.show(),
        "[0.100000; 0.090000; 0.081000; 0.072900; 0.065610; 0.059049; 0.053144; 0.047830]",
        "{}",
        r.show()
    );
}

// ─── B. Negativas: el tipo manda (y su ausencia también) ─────────────────────

#[test]
fn m23_negativa_e0601_divisor_plano() {
    // CONTRASTE quirúrgico del hito: el MISMO 'div con divisor PLANO
    // (sin where) es E0601 — el llamador no demostró nada. La única
    // diferencia entre verificar y fallar es el TIPO del divisor.
    let dir = std::env::temp_dir().join(format!("aba_m23_neg1_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("neg1.aba");
    std::fs::write(
        &path,
        r#"module neg1;

import std.linalg.*;

export function rompe(x : Decimal<12, 4>, d : Decimal<12, 4>) -> Decimal<14, 6> is
begin
    return x 'div(d, 6, half_even);
end rompe;
"#,
    )
    .expect("escribir negativa");
    let project = link::discover(path.to_str().expect("ruta")).expect("clausura");
    let flat = link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, false);
    assert!(!out.ok, "'div con divisor plano debía FALLAR el check");
    let rendered = out
        .diags
        .iter()
        .map(|d| d.render())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rendered.contains("E0601"), "esperaba E0601: {}", rendered);
    assert!(
        rendered.contains("contiene al 0"),
        "el diagnóstico debía nombrar el intervalo que contiene al 0: {}",
        rendered
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m23_negativa_e0501_violacion_where() {
    // La cota where del contratante también manda: construir la matriz
    // del sistema con d = 5 (< 10) es E0501 en el LITERAL del cliente —
    // jamás llega a la división (la demostración falla ANTES).
    let dir = std::env::temp_dir().join(format!("aba_m23_neg2_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let path = dir.join("neg2.aba");
    std::fs::write(
        &path,
        r#"module neg2;

import std.linalg.*;

type DiagDomo = Decimal<12, 4> where 10.0000 .. 100.0000;
type FueraDomo = Decimal<12, 4> where -1.0000 .. 1.0000;

export function rompe() -> Matrix<3, 1, Decimal<14, 6>> is
begin
    var diag : Matrix<3, 1, DiagDomo> = [5.0000; 40.0000; 50.0000];
    var fuera : Matrix<3, 3, FueraDomo> = [0.0000, 0.5000, -0.2500; 0.5000, 0.0000, 0.5000; -0.5000, 0.2500, 0.0000];
    var b : Matrix<3, 1, Decimal<12, 4>> = [10.0000; 20.0000; 30.0000];
    var x0 : Matrix<3, 1, Decimal<14, 6>> = [0.000000; 0.000000; 0.000000];
    return barrido_gs(diag, fuera, b, x0);
end rompe;
"#,
    )
    .expect("escribir negativa");
    let project = link::discover(path.to_str().expect("ruta")).expect("clausura");
    let flat = link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, false);
    assert!(!out.ok, "d = 5 < 10 debía FALLAR el check");
    let rendered = out
        .diags
        .iter()
        .map(|d| d.render())
        .collect::<Vec<_>>()
        .join("\n");
    assert!(rendered.contains("E0501"), "esperaba E0501: {}", rendered);
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── C. e2e gcc (matrices exactas a escala 6, con signo) ─────────────────────

fn run_cli(args: &[&str]) -> (std::process::Output, String, String) {
    let out = std::process::Command::new(BIN).args(args).output().expect("invocar CLI");
    let so = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n").to_string();
    let se = String::from_utf8_lossy(&out.stderr).to_string();
    (out, so, se)
}

#[test]
fn m23_e2e_gcc() {
    let dir = std::env::temp_dir().join(format!("aba_m23_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let (out, _so, se) = run_cli(&["--emit-c", ITER, dir.to_str().expect("ruta")]);
    assert!(out.status.success(), "emit-c: {}", se);
    std::fs::write(
        dir.join("main.c"),
        r#"#include <stdio.h>
#include "iterativo.h"
/* M23: las fns con retorno Matrix emiten void f(aba_i128 *out). */
static void imp(const char *tag, const aba_i128 *m, int n) {
    printf("%s[", tag);
    for (int i = 0; i < n; i++) {
        aba_i128 v = m[i];
        aba_i128 a = v < 0 ? -v : v;
        printf("%s%s%lld.%06lld", i ? ";" : "", v < 0 ? "-" : "",
               (long long)(a / 1000000), (long long)(a % 1000000));
    }
    printf("]\n");
}
int main(void) {
    aba_i128 x1[3];
    aba_i128 x3[3];
    abada_iterativo_barrido_1(x1);
    abada_iterativo_barrido_3(x3);
    imp("x1=", x1, 3);
    imp("x3=", x3, 3);
    return 0;
}
"#,
    )
    .expect("driver");
    let bpath = dir.join("prog");
    let comp = std::process::Command::new("cc")
        .arg(dir.join("iterativo.c"))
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
        "el C de M23 debe compilar y enlazar (-lm): {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = std::process::Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success(), "sin aborts: {}", String::from_utf8_lossy(&run.stderr));
    let so = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(
        so.trim(),
        "x1=[0.333333;0.495833;0.600854]\nx3=[0.330201;0.488362;0.600860]",
        "{}",
        so
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── D. Regresión ────────────────────────────────────────────────────────────

#[test]
fn m23_corpus_sigue_verde() {
    for f in [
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
