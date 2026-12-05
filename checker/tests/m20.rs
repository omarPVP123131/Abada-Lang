//! Batería M20: AUTOVALORES de matrices simétricas por Jacobi CÍCLICO.
//!
//! El candidato M20 del marquee, construido con el inventario completo
//! del prototipo:
//!
//! * bucles con cotas (M3/M11) sobre TODOS los pares p<q × 8 barridos
//!   fijos (cíclico, sin convergencia temprana ni presupuesto oculto);
//! * escritura en sitio `M[i,j] := x` (M15) + copia por valor (M16);
//! * la rotación con la raíz EXACTA 'sqrt (M17): t = signo(θ)/(|θ|+
//!   √(θ²+1)), c = 1/√(t²+1) — half_even a escala 8 en cada paso;
//!   el intervalo de th² exige 'abs (el producto NO rastrea identidad
//!   de expresiones — la limitación honesta documentada en M17);
//! * guard `if P[p,q] /= 0` salta pares ya diagonalizados (una matriz
//!   DIAGONAL pasa INTACTA) y la división de riesgo va en checked(...)?;
//! * coeficiente P3-Mul (M19) en 2.0·x.
//!
//! Retorno: P = Jᵀ·A·J DIAGONALIZADA completa — la diagonal SON los
//! autovalores y el fuera-de-diagonal residual ES la estimación de
//! convergencia (visible, no escondida). Exige A simétrica.
//!
//! Frentes: A. oráculo jacobi (cliente eigen.aba), B. e2e gcc,
//! C. regresión del corpus.

use abada_checker::app::check;
use abada_checker::app::env::Env;
use abada_checker::app::link;
use abada_checker::ir::interp::{self, Val};
use abada_checker::ir::lower::lower_module;

const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
/// Binario del checker (CLI real para --emit-c).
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

// ─── A. Oráculo jacobi ───────────────────────────────────────────────────────

#[test]
fn m20_jacobi_2x2() {
    // [[4,1],[1,3]]: λ = (7±√5)/2 = 4.61803399 / 2.38196601 — los últimos
    // dígitos llevan el redondeo honesto de 8 barridos half_even (±1 ulp).
    // El fuera-de-diagonal queda EXACTAMENTE cero (la rotación lo anula).
    let ir = load_project(EIGEN).expect("proyecto eigen");
    let r = interp::Interp::run_entry(&ir, "lambda_2x2", &[]).expect("sin abort");
    assert_eq!(
        r.show(),
        "Ok([4.61803398, 0.00000000; 0.00000000, 2.38196602])",
        "{}",
        r.show()
    );
}

#[test]
fn m20_jacobi_diagonal_intacta() {
    // El guard `if P[p,q] /= 0` salta TODOS los pares de una matriz
    // diagonal: los autovalores son la diagonal, sin perturbación —
    // la rama de rotación (con su checked-divisor) NUNCA se ejecuta.
    let ir = load_project(EIGEN).expect("proyecto eigen");
    let r = interp::Interp::run_entry(&ir, "lambda_diagonal", &[]).expect("sin abort");
    assert_eq!(
        r.show(),
        "Ok([2.00000000, 0.00000000; 0.00000000, 3.00000000])",
        "{}",
        r.show()
    );
}

#[test]
fn m20_jacobi_3x3() {
    // Bloque acoplado [[2, 0.5]; [0.5, 3]] + valor aislado 6:
    // λ = (5±√2)/2 = 3.20710678 / 1.79289322 y 6.00000000.
    let ir = load_project(EIGEN).expect("proyecto eigen");
    let r = interp::Interp::run_entry(&ir, "lambda_3x3", &[]).expect("sin abort");
    assert_eq!(
        r.show(),
        "Ok([1.79289322, 0.00000000, 0.00000000; 0.00000000, 3.20710678, 0.00000000; 0.00000000, 0.00000000, 6.00000000])",
        "{}",
        r.show()
    );
}

#[test]
fn m20_traza_preservada() {
    // Invariante de la similitud ortogonal: λ1+λ2 = a11+a22 = 7 EXACTO
    // (cada rotación de Jacobi es un cambio de base isométrico).
    let ir = load_project(EIGEN).expect("proyecto eigen");
    let r = interp::Interp::run_entry(&ir, "traza_preservada", &[]).expect("sin abort");
    assert_eq!(r.show(), "Ok(7.00000000)", "{}", r.show());
}

#[test]
fn m20_jacobi_directo_rom() {
    // Llamada DIRECTA a la ROM genérica (jacobi<C>) con una 2×2 de la
    // escalera de Stieltjes: λ = (3±√5)/2 → 0.38196601 / 2.61803399
    // (θ = +0.5 > 0 → el λ GRANDE cae en el slot q=2 — el orden depende
    // del signo de θ, a diferencia del caso [[4,1],[1,3]] con θ<0).
    let ir = load_project(EIGEN).expect("proyecto eigen");
    let a = Val::mat(
        2,
        2,
        vec![
            dec(100000000, 8),
            dec(100000000, 8),
            dec(100000000, 8),
            dec(200000000, 8),
        ],
    );
    let r = interp::Interp::run_entry(&ir, "std.linalg.jacobi", &[a]).expect("sin abort");
    assert_eq!(
        r.show(),
        "Ok([0.38196602, 0.00000000; 0.00000000, 2.61803398])",
        "{}",
        r.show()
    );
}

// ─── B. e2e gcc ──────────────────────────────────────────────────────────────

#[test]
fn m20_e2e_gcc() {
    // Emisión C vía CLI (--emit-c con outdir ya creado — no crea dirs) y
    // compilación con -lm; ABI ResMat: aba_res f(aba_i128 * out).
    let dir = std::env::temp_dir().join(format!("aba_m20_c_{}", std::process::id()));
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
        long long ent = (long long)(v / p), frac = (long long)(v % p);
        if (frac < 0) frac = -frac;
        printf("%s%lld.%0*lld", i ? ";" : "[", ent, (int)s, frac);
    }
    printf("]\n");
}
int main(void) {
    aba_i128 o[4];
    aba_res r = abada_eigen_lambda_2x2(o);
    if (r.ok) imp("l2=", o, 4, 8); else printf("l2=Err(%d)\n", r.err);
    aba_i128 d[4];
    aba_res q = abada_eigen_lambda_diagonal(d);
    if (q.ok) imp("diag=", d, 4, 8); else printf("diag=Err(%d)\n", q.err);
    aba_res t = abada_eigen_traza_preservada();
    if (t.ok) printf("traza=%lld.%08lld\n", (long long)(t.m / 100000000), (long long)(t.m % 100000000));
    else printf("traza=Err(%d)\n", t.err);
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
        "el C de M20 debe compilar y enlazar (-lm): {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = std::process::Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success(), "sin aborts: {}", String::from_utf8_lossy(&run.stderr));
    let so = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(
        so.trim(),
        "l2=[4.61803398;0.00000000;0.00000000;2.38196602]\ndiag=[2.00000000;0.00000000;0.00000000;3.00000000]\ntraza=7.00000000",
        "{}",
        so
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── C. Regresión ────────────────────────────────────────────────────────────

#[test]
fn m20_corpus_sigue_verde() {
    for f in [
        "eigen.aba",
        "mecanica.aba",
        "geo.aba",
        "simstat.aba",
        "analisis.aba",
        "stdcliente.aba",
        "lcliente.aba_placeholder",
    ] {
        if f.ends_with("_placeholder") {
            continue; // los humos /tmp no persisten — solo clientes reales
        }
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

fn run_cli(args: &[&str]) -> (std::process::Output, String, String) {
    let out = std::process::Command::new(BIN).args(args).output().expect("invocar CLI");
    let so = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n").to_string();
    let se = String::from_utf8_lossy(&out.stderr).to_string();
    (out, so, se)
}
