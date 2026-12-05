//! Batería M18: math flotante COMPLETA + `--emit-json` + `--bench`.
//!
//! El marquee de la EVALUACIÓN: tan/asin/acos (1 argumento, Ins::MathFn
//! which 6–8) y atan2/pow/hypot (DOS argumentos, IR nuevo `Ins::MathFn2`
//! which 9–11). Reglas del checker (RFC-0002 v0.3.15):
//!
//! * Todo lo transcedental es Approx (E9990 sobre Exact — R4 honesto).
//! * Unidades: atan2/pow/sin exigen argumentos dimensionless (el radián
//!   es adimensional en SI); hypot exige catetos HOMOGÉNEOS y comparte
//!   su unidad ([m]·hypot(3[m],4[m]) = 5[m]) — E0301 en lo demás.
//! * Ancho: F32 solo si AMBOS argumentos son F32 (la mezcla promociona
//!   a f64); el resultado de 2 argumentos toma el MÁXIMO de los anchos.
//! * Frontera del oráculo: `--exec` pasa literales Exact a un parámetro
//!   Approx como su f64 MÁS CERCANO (el mismo redondeo de approx()).
//! * `--emit-json` estructura el SSA (espejo del listing, sin semántica
//!   nueva); `--bench` mide ns/iter del oráculo sin estadística falsa.
//!
//! Vector cruz de universos: pow(7.5, 0.5) flotante vs 'sqrt EXACTA
//! (M17) sobre el RMS de [1,2,3,4] — dos universos, UNA respuesta.

use abada_checker::ir::backend_c;
use abada_checker::ir::interp::{self, Val};
use abada_checker::ir::lower::lower_module;
use abada_checker::{app::check, ir::listing, syntax::parse_module};

const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
/// Binario del checker (CLI real: --exec/--emit-json/--bench).
const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");

fn load_project(path: &str) -> Result<abada_checker::ir::IrModule, String> {
    let project = abada_checker::app::link::discover(path)?;
    let flat = abada_checker::app::link::flatten(&project.deps);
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
        let e = abada_checker::app::env::Env::build(d).expect("entorno de la dependencia");
        dep_irs.push(lower_module(d, &e).expect("bajada de la dependencia"));
    }
    abada_checker::ir::link::link(main_ir, dep_irs)
}

fn ir_of(src: &str) -> abada_checker::ir::IrModule {
    let m = parse_module(src).expect("parse");
    let out = check::check_project(&m, &[], false);
    assert!(
        out.ok,
        "el módulo debía verificar: {:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
    let env = check::project_env(&m, &[]).expect("entorno del proyecto");
    lower_module(&m, &env).expect("IR")
}

fn render_errores(src: &str) -> String {
    let m = parse_module(src).expect("el parse debe pasar para fallar después");
    let out = check::check_project(&m, &[], false);
    assert!(!out.ok, "la verificación debía fallar para: {}", src);
    out.diags.iter().map(|d| d.render()).collect::<Vec<_>>().join("\n")
}

fn run_cli(args: &[&str]) -> (std::process::Output, String, String) {
    let out = std::process::Command::new(BIN).args(args).output().expect("invocar CLI");
    let so = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n").to_string();
    let se = String::from_utf8_lossy(&out.stderr).to_string();
    (out, so, se)
}

const GEO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/geo.aba");

// ─── A. Oráculo: math flotante completa (cliente geo.aba) ────────────────────

#[test]
fn m18_math_oraculo_geo() {
    let ir = load_project(GEO).expect("proyecto geo");
    // hypot homogénea: hypot(3[m], 4[m]) = 5[m].
    let r = interp::Interp::run_entry(
        &ir,
        "distancia_2d",
        &[Val::Real64(3.0), Val::Real64(4.0)],
    )
    .expect("sin abort");
    assert_eq!(r.show(), "Ok(5.000000)", "{}", r.show());
    // Identidad pitagórica estabilizada: hypot(r·sin, r·cos) vuelve a r.
    let r = interp::Interp::run_entry(
        &ir,
        "radio_trigonometrico",
        &[Val::Real64(0.523599), Val::Real64(2.0)],
    )
    .expect("sin abort");
    assert_eq!(r.show(), "Ok(2.000000)", "{}", r.show());
    // atan2(1, 1) = π/4 → 0.785398 (half_even).
    let r = interp::Interp::run_entry(
        &ir,
        "azimut",
        &[Val::Real64(1.0), Val::Real64(1.0)],
    )
    .expect("sin abort");
    assert_eq!(r.show(), "Ok(0.785398)", "{}", r.show());
    // CRUZ DE UNIVERSOS: pow(7.5, 0.5) flotante = 'sqrt EXACTA (M17).
    let r = interp::Interp::run_entry(&ir, "raiz_flotante", &[Val::Real64(7.5)])
        .expect("sin abort");
    assert_eq!(r.show(), "Ok(2.738613)", "{}", r.show());
    // asin(0.5) = π/6 → 0.523599; sin·asin idempotentes.
    let r = interp::Interp::run_entry(&ir, "arco_seno", &[Val::Real64(0.5)])
        .expect("sin abort");
    assert_eq!(r.show(), "Ok(0.523599)", "{}", r.show());
    // tan(atan2(1,1)) vuelve a 1: la inexactitud (~1e-16) queda por debajo
    // del octavo decimal — el error EXISTE aunque el redondeo lo esconda.
    let r = interp::Interp::run_entry(&ir, "tangente_de_cuarto", &[]).expect("sin abort");
    assert_eq!(r.show(), "Ok(1.00000000)", "{}", r.show());
    let r = interp::Interp::run_entry(&ir, "cuarto", &[]).expect("sin abort");
    assert_eq!(r.show(), "Ok(0.785398)", "{}", r.show());
}

#[test]
fn m18_frontera_exacto_a_flotante() {
    // La frontera del oráculo: literales Exact entran a un parámetro
    // Approx64 como su f64 MÁS CERCANO (mismo redondeo que approx()).
    let ir = load_project(GEO).expect("proyecto geo");
    let r = interp::Interp::run_entry(
        &ir,
        "distancia_2d",
        &[Val::dec(3000000, 6), Val::dec(4000000, 6)],
    )
    .expect("sin abort");
    assert_eq!(r.show(), "Ok(5.000000)", "{}", r.show());
}

#[test]
fn m18_camino_f32() {
    // F32 solo si AMBOS argumentos son F32; el resultado es Real32.
    let ir = ir_of(
        "module m18b;\n\
         function h32(a : Approx32, b : Approx32) -> Approx32 is\n\
         begin\n\
         \x20   return hypot(a, b);\n\
         end h32;\n",
    );
    let r = interp::Interp::run_entry(&ir, "h32", &[Val::Real32(3.0), Val::Real32(4.0)])
        .expect("sin abort");
    match r {
        Val::Real32(x) => assert!((x - 5.0).abs() < 1e-6, "{}", x),
        otro => panic!("se esperaba Real32, hubo {:?}", otro),
    }
}

#[test]
fn m18_listing_nombres() {
    // El listing muestra el nombre de la función (math_name 0–11).
    let ir = ir_of(
        "module m18c;\n\
         function todo(a : Approx64, b : Approx64) -> Approx64 is\n\
         begin\n\
         \x20   let t = tan(a);\n\
         \x20   let s = asin(a);\n\
         \x20   let c = acos(a);\n\
         \x20   let q = atan2(a, b);\n\
         \x20   let p = pow(a, b);\n\
         \x20   let h = hypot(a, b);\n\
         \x20   return h + t + s + c + q + p;\n\
         end todo;\n",
    );
    let l = listing(&ir);
    for nombre in ["tan(", "asin(", "acos(", "atan2(", "pow(", "hypot("] {
        assert!(l.contains(nombre), "listing sin {}: {}", nombre, l);
    }
}

// ─── B. Reglas del checker ───────────────────────────────────────────────────

#[test]
fn m18_hypot_unidades_homogeneas() {
    // Catetos [m] y [s] → E0301 (hypot exige unidades IGUALES).
    let e = render_errores(
        "module m;\n\
         unit m; unit s;\n\
         function h(a : Approx64[m], b : Approx64[s]) -> Approx64[m] is\n\
         begin\n\
         \x20   return hypot(a, b);\n\
         end h;\n",
    );
    assert!(e.contains("E0301"), "hypot heterogénea: {}", e);
    assert!(e.contains("IGUALES"), "{}", e);
}

#[test]
fn m18_transcendentales_exigen_dimensionless() {
    // pow con base [m]: las unidades no atraviesan la transcedental.
    let e = render_errores(
        "module m;\n\
         unit m;\n\
         function p(a : Approx64[m], b : Approx64) -> Approx64 is\n\
         begin\n\
         \x20   return pow(a, b);\n\
         end p;\n",
    );
    assert!(e.contains("E0301"), "pow con unidad: {}", e);
    // atan2 con ángulos "con unidad": el radián es adimensional en SI.
    let e = render_errores(
        "module m;\n\
         unit m;\n\
         function a2(dy : Approx64[m], dx : Approx64[m]) -> Approx64 is\n\
         begin\n\
         \x20   return atan2(dy, dx);\n\
         end a2;\n",
    );
    assert!(e.contains("E0301"), "atan2 con unidad: {}", e);
    // tan hereda la norma de sin/cos (infer_math de M14).
    let e = render_errores(
        "module m;\n\
         unit m;\n\
         function t(a : Approx64[m]) -> Approx64 is\n\
         begin\n\
         \x20   return tan(a);\n\
         end t;\n",
    );
    assert!(e.contains("E0301"), "tan con unidad: {}", e);
}

#[test]
fn m18_exacto_no_tiene_transcendentes() {
    // R4: el Exact no tiene transcendentes — approx() explícito.
    let e = render_errores(
        "module m;\n\
         function e(x : Decimal<8, 6>) -> Approx64 is\n\
         begin\n\
         \x20   return hypot(x, x);\n\
         end e;\n",
    );
    assert!(e.contains("E9990"), "Exact en hypot: {}", e);
    assert!(e.contains("universo Approx"), "{}", e);
}

#[test]
fn m18_matrices_rechazadas() {
    // MathFn2 es escalar: una matriz flotante no entra (defensa honesta).
    let e = render_errores(
        "module m;\n\
         function g(M : Matrix<2, 2, Approx64>) -> Approx64 is\n\
         begin\n\
         \x20   return hypot(M, M);\n\
         end g;\n",
    );
    assert!(e.contains("E9990"), "matriz en hypot: {}", e);
    assert!(e.contains("solo escalares"), "{}", e);
}

#[test]
fn m18_aridad_exacta() {
    // pow con 1 argumento → E9990 "exige exactamente 2 argumentos".
    let e = render_errores(
        "module m;\n\
         function p(a : Approx64) -> Approx64 is\n\
         begin\n\
         \x20   return pow(a);\n\
         end p;\n",
    );
    assert!(e.contains("E9990"), "pow con 1 argumento: {}", e);
    assert!(e.contains("2 argumentos"), "{}", e);
}

// ─── C. CLI: --exec / --emit-json / --bench ──────────────────────────────────

#[test]
fn m18_cli_exec_frontera_flotante() {
    // El harness pasa literales decimales: la frontera los convierte.
    let (out, so, se) = run_cli(&["--exec", GEO, "distancia_2d", "[3.000000, 4.000000]"]);
    assert!(out.status.success(), "stderr: {}", se);
    assert_eq!(so.trim(), "Ok(5.000000)", "{}", so);
}

#[test]
fn m18_cli_emit_json() {
    // El JSON estructura el SSA: módulo + funciones + bloques. Sin parser
    // externo (el crate es sin dependencias): verificación estructural —
    // llaves balanceadas, comillas parejas, 7 funciones con export.
    let (out, so, se) = run_cli(&["--emit-json", GEO]);
    assert!(out.status.success(), "stderr: {}", se);
    let j = so.trim();
    assert!(j.starts_with('{') && j.ends_with('}'), "no es objeto: {}", &j[..40]);
    assert_eq!(j.matches('{').count(), j.matches('}').count(), "llaves desbalanceadas");
    assert_eq!(j.matches('"').count() % 2, 0, "comillas impares");
    assert!(j.contains("\"module\": \"geo\""), "{}", &j[..120]);
    assert_eq!(j.matches("\"export\":").count(), 7, "7 funciones export");
    assert!(j.contains("\"phis\"") && j.contains("\"ins\"") && j.contains("\"term\""));
    // Las instrucciones viajan como texto de listing (math con nombre).
    assert!(j.contains("hypot(") && j.contains("atan2(") && j.contains("pow("), "{}", j);
}

#[test]
fn m18_cli_bench() {
    // ns/iter del oráculo, función sin argumentos, N explícito.
    let (out, so, se) = run_cli(&["--bench", GEO, "cuarto", "50"]);
    assert!(out.status.success(), "stderr: {}", se);
    assert!(so.contains("cuarto: 50 iteraciones"), "{}", so);
    assert!(so.contains("ns/iter"), "{}", so);
    // Función con parámetros → rechazo honesto.
    let (out, _so, se) = run_cli(&["--bench", GEO, "azimut", "50"]);
    assert!(!out.status.success(), "azimut toma parámetros");
    assert!(se.contains("sin argumentos"), "{}", se);
}

// ─── D. e2e gcc (bit a bit con libm) ─────────────────────────────────────────

#[test]
fn m18_e2e_gcc() {
    let ir = load_project(GEO).expect("proyecto geo");
    let c = backend_c::emit_module(&ir);
    let h = backend_c::emit_header(&ir).expect("header");
    let dir = std::env::temp_dir().join(format!("aba_m18_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("geo.c"), &c).expect("C");
    std::fs::write(dir.join("geo.h"), h).expect("H");
    std::fs::write(
        dir.join("main.c"),
        r#"#include <stdio.h>
#include "geo.h"
int main(void) {
    aba_res r = abada_geo_distancia_2d(3.0, 4.0);
    if (r.ok) printf("dist=%lld.%06lld\n", (long long)(r.m / 1000000), (long long)(r.m % 1000000));
    else printf("dist=Err(%d)\n", r.err);
    aba_res q = abada_geo_raiz_flotante(7.5);
    if (q.ok) printf("raiz=%lld.%06lld\n", (long long)(q.m / 1000000), (long long)(q.m % 1000000));
    else printf("raiz=Err(%d)\n", q.err);
    aba_res a = abada_geo_azimut(1.0, 1.0);
    if (a.ok) printf("azimut=%lld.%06lld\n", (long long)(a.m / 1000000), (long long)(a.m % 1000000));
    else printf("azimut=Err(%d)\n", a.err);
    aba_res z = abada_geo_cuarto();
    if (z.ok) printf("cuarto=%lld.%06lld\n", (long long)(z.m / 1000000), (long long)(z.m % 1000000));
    else printf("cuarto=Err(%d)\n", z.err);
    return 0;
}
"#,
    )
    .expect("driver");
    let bpath = dir.join("prog");
    let comp = std::process::Command::new("cc")
        .arg(dir.join("geo.c"))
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
        "el C de M18 debe compilar y enlazar (-lm): {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = std::process::Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success(), "sin aborts: {}", String::from_utf8_lossy(&run.stderr));
    let so = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(
        so.trim(),
        "dist=5.000000\nraiz=2.738613\nazimut=0.785398\ncuarto=0.785398",
        "{}",
        so
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── E. Regresión ────────────────────────────────────────────────────────────

#[test]
fn m18_corpus_sigue_verde() {
    for f in ["geo.aba", "simstat.aba", "analisis.aba", "stdcliente.aba"] {
        let p = format!("{}/{}", EX, f);
        let project = abada_checker::app::link::discover(&p).expect("clausura");
        let flat = abada_checker::app::link::flatten(&project.deps);
        let out = check::check_project(&project.main, &flat, false);
        assert!(
            out.ok,
            "{} debía verificar: {:?}",
            f,
            out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
        );
    }
}
