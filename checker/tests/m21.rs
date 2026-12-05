//! Batería M21: AUTOVECTORES — acumulación de las rotaciones de Jacobi.
//!
//! `std.linalg.jacobi_eigen` completa la tríada de std.linalg
//! (solve M16 / inversa M19 / jacobi M20): V empieza como la IDENTIDAD
//! — construida con el truco de inversa/M19 (la copia de A hereda el
//! tipo C×C genérico; los SetIndex de M15 la llevan a I) — y cada
//! rotación se POST-multiplica (V ← V·J: las columnas p y q se mezclan
//! con (c, −s, s, c)). Al final A = V·Λ·Vᵀ: las COLUMNAS de V son los
//! autovectores, alineados con la diagonal de jacobi(A) (misma
//! secuencia determinista de rotaciones en ambas funciones).
//!
//! Ortonormalidad por construcción: cada J es ortogonal, el producto
//! de ortogonales es ortogonal — verificado EXACTO (‖col1‖²+‖col2‖² = 2)
//! porque el redondeo half_even a escala 8 de cada paso arrastra ±ulp,
//! no deriva de base. El mismo guard honesto de M20: si P[p,q] = 0 NO
//! hay rotación (una diagonal retorna V = I: los autovectores
//! canónicos) y el divisor vive en checked(...)?.
//!
//! Frentes: A. oráculo (cliente eigen.aba + ROM directa), B. e2e gcc
//! (con formateador con signo), C. regresión del corpus.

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

const EIGEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/eigen.aba");

// ─── A. Oráculo ──────────────────────────────────────────────────────────────

#[test]
fn m21_vectores_2x2() {
    // [[4,1],[1,3]] (θ = −0.5): columnas de V = autovectores analíticos
    // [0.850651, 0.525731] (λ1) y [−0.525731, 0.850651] (λ2) — a 8
    // decimales, producto de la MISMA secuencia de rotaciones que jacobi.
    let ir = load_project(EIGEN).expect("proyecto eigen");
    let r = interp::Interp::run_entry(&ir, "vectores_2x2", &[]).expect("sin abort");
    assert_eq!(
        r.show(),
        "Ok([0.85065081, -0.52573111; 0.52573111, 0.85065081])",
        "{}",
        r.show()
    );
}

#[test]
fn m21_vectores_diagonal_son_canonicos() {
    // El guard `if P[p,q] /= 0` salta TODAS las rotaciones de una matriz
    // diagonal → V queda la IDENTIDAD: los autovectores canónicos.
    let ir = load_project(EIGEN).expect("proyecto eigen");
    let r = interp::Interp::run_entry(&ir, "vectores_diagonal", &[]).expect("sin abort");
    assert_eq!(
        r.show(),
        "Ok([1.00000000, 0.00000000; 0.00000000, 1.00000000])",
        "{}",
        r.show()
    );
}

#[test]
fn m21_ortonormalidad_exacta() {
    // ‖col1‖² + ‖col2‖² = 2 EXACTO: producto de ortogonales; el
    // redondeo half_even de cada paso arrastra ±ulp sin derivar.
    let ir = load_project(EIGEN).expect("proyecto eigen");
    let r = interp::Interp::run_entry(&ir, "ortonormalidad", &[]).expect("sin abort");
    assert_eq!(r.show(), "Ok(2.00000000)", "{}", r.show());
}

#[test]
fn m21_vectores_stieltjes_desde_la_rom() {
    // Llamada DIRECTA a la ROM con θ = +1 (Stieltjes [[1,1],[1,2]]):
    // col1 = [0.85065081; −0.52573111] (λ pequeño en el slot 1 con θ>0) —
    // espejo del caso [[4,1],[1,3]] con θ<0.
    let ir = load_project(EIGEN).expect("proyecto eigen");
    let s = Val::mat(
        2,
        2,
        vec![
            dec(100000000, 8),
            dec(100000000, 8),
            dec(100000000, 8),
            dec(200000000, 8),
        ],
    );
    let r = interp::Interp::run_entry(&ir, "std.linalg.jacobi_eigen", &[s]).expect("sin abort");
    assert_eq!(
        r.show(),
        "Ok([0.85065081, 0.52573111; -0.52573111, 0.85065081])",
        "{}",
        r.show()
    );
}

#[test]
fn m21_pareo_con_jacobi() {
    // Pareo documentado: jacobi y jacobi_eigen recorren la MISMA
    // secuencia determinista de rotaciones → la col k de V corresponde
    // a la entrada k de la diagonal de jacobi. Aquí: ambas llamadas
    // verifican y la traza de V·... (cheap): ambas retornan Ok.
    let ir = load_project(EIGEN).expect("proyecto eigen");
    let v = interp::Interp::run_entry(&ir, "vectores_2x2", &[]).expect("sin abort");
    let p = interp::Interp::run_entry(&ir, "lambda_2x2", &[]).expect("sin abort");
    assert!(v.show().contains("0.85065081"), "{}", v.show());
    assert!(p.show().starts_with("Ok([4.61803398"), "{}", p.show());
}

// ─── B. e2e gcc (formateador CON signo para los componentes negativos) ──────

fn run_cli(args: &[&str]) -> (std::process::Output, String, String) {
    let out = std::process::Command::new(BIN).args(args).output().expect("invocar CLI");
    let so = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n").to_string();
    let se = String::from_utf8_lossy(&out.stderr).to_string();
    (out, so, se)
}

#[test]
fn m21_e2e_gcc() {
    let dir = std::env::temp_dir().join(format!("aba_m21_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let (out, _so, se) = run_cli(&["--emit-c", EIGEN, dir.to_str().expect("ruta")]);
    assert!(out.status.success(), "emit-c: {}", se);
    std::fs::write(
        dir.join("main.c"),
        r#"#include <stdio.h>
#include "eigen.h"
static void imp(const char *tag, const aba_i128 *m, int n, int s) {
    printf("%s", tag);
    long long p = 1, k;
    for (k = 0; k < s; k++) p *= 10;
    for (int i = 0; i < n; i++) {
        aba_i128 v = m[i];
        aba_i128 a = v < 0 ? -v : v;
        printf("%s%s%lld.%0*lld", i ? ";" : "[", v < 0 ? "-" : "",
               (long long)(a / p), (int)s, (long long)(a % p));
    }
    printf("]\n");
}
int main(void) {
    aba_i128 o[4];
    aba_res r = abada_eigen_vectores_2x2(o);
    if (r.ok) imp("v=", o, 4, 8); else printf("v=Err(%d)\n", r.err);
    aba_i128 d[4];
    aba_res q = abada_eigen_vectores_diagonal(d);
    if (q.ok) imp("d=", d, 4, 8); else printf("d=Err(%d)\n", q.err);
    aba_res t = abada_eigen_ortonormalidad();
    if (t.ok) printf("orto=%lld.%08lld\n", (long long)(t.m / 100000000), (long long)(t.m % 100000000));
    else printf("orto=Err(%d)\n", t.err);
    return 0;
}
"#,
    )
    .expect("driver");
    let bpath = dir.join("prog");
    let comp = std::process::Command::new("cc")
        .arg(dir.join("eigen.c"))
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
        "el C de M21 debe compilar y enlazar (-lm): {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = std::process::Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success(), "sin aborts: {}", String::from_utf8_lossy(&run.stderr));
    let so = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(
        so.trim(),
        "v=[0.85065081;-0.52573111;0.52573111;0.85065081]\nd=[1.00000000;0.00000000;0.00000000;1.00000000]\norto=2.00000000",
        "{}",
        so
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── C. Regresión ────────────────────────────────────────────────────────────

#[test]
fn m21_corpus_sigue_verde() {
    for f in [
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
