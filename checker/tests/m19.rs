//! Batería M19: raíz N-ésima EXACTA + INVERSA en std.linalg + fix P3-Mul.
//!
//! Dos joyas del marquee:
//!
//! * `x'nroot(n, F, modo)` — la GENERALIZACIÓN del umbral de M17 SIN
//!   empates de PARIDAD: rⁿ y (r+1)ⁿ son powers de enteros consecutivos
//!   (paridad distinta) → su suma es IMPAR; 2N es PAR → 2N = rⁿ+(r+1)ⁿ
//!   es IMPOSIBLE. La comparación entera 2N ≥ rⁿ+(r+1)ⁿ ES la
//!   demostración (intervalo que ENCIERRA: rⁿ ≤ N < (r+1)ⁿ). Overflow:
//!   si (r+1)ⁿ (o la suma) desborda u128, entonces > 2N seguro → piso.
//!   Unidad: exponentes MÚLTIPLOS de n → cocientes ([m⁶] n=3 → [m²]).
//! * `std.linalg.inversa` — Gauss-Jordan sobre [A | I] con el pivote en
//!   checked (singular → Err(E0601), NUNCA abort); identidad construida
//!   sobre copia (M16) puesta a cero elemento a elemento (M15).
//!   Cruce de caminos: x = A⁻¹·f == solve(A, f) — dos caminos, UNA
//!   respuesta.
//! * REGRESIÓN P3-Mul (descubierta por el cliente): en Mul/Div el
//!   literal es un COEFICIENTE adimensional — 2.0 · x[m] = 2·x con
//!   unidad [m], NO [m²]. adopt_flex solo aplica a Add/Sub/comparaciones.
//!
//! Frentes:
//! A. 'nroot: exactos/irracionales, modos, matrices, unidades, errores.
//! B. inversa: conocida, singular, cruce con solve, período (M17).
//! C. e2e gcc: lado_cubo + por_inversa bit a bit con el oráculo.
//! D. Regresión: corpus de ejemplos.

use abada_checker::app::check;
use abada_checker::app::env::Env;
use abada_checker::app::link;
use abada_checker::ir::backend_c;
use abada_checker::ir::interp::{self, Val};
use abada_checker::ir::lower::lower_module;
use abada_checker::syntax::parse_module;

const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");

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

fn dec(m: i128, s: u8) -> Val {
    Val::dec(m, s)
}

const RAIZ: &str = "\
module m19a;

unit m;

export function cubica() -> Decimal<8, 6> is
begin
    var x : Decimal<8, 6> = 27.000000;
    return x'nroot(3, 6, half_even);
end cubica;

export function dos_cubico() -> Decimal<8, 6> is
begin
    var x : Decimal<8, 6> = 2.000000;
    return x'nroot(3, 6, half_even);
end dos_cubico;

export function pisos_cubicos() -> Decimal<8, 4> is
begin
    var x : Decimal<8, 4> = 2.0000;
    return x'nroot(3, 4, floor);
end pisos_cubicos;

export function techos_cubicos() -> Decimal<8, 4> is
begin
    var x : Decimal<8, 4> = 2.0000;
    return x'nroot(3, 4, ceiling);
end techos_cubicos;

export function matriz_cubica() -> Matrix<2, 1, Decimal<8, 6>> is
begin
    var M : Matrix<2, 1, Decimal<8, 6>> = [8.000000; 27.000000];
    return M'nroot(3, 6, half_even);
end matriz_cubica;

-- unidad: [m^6] con n=3 → [m^2]
export function area() -> Decimal<9, 6>[m^2] is
begin
    var v : Decimal<9, 6>[m^6] = 125.000000[m^6];
    return v'nroot(3, 6, half_even);
end area;

-- cuarta raíz: 16 → 2 exacto
export function cuarta() -> Decimal<8, 6> is
begin
    var x : Decimal<8, 6> = 16.000000;
    return x'nroot(4, 6, half_even);
end cuarta;
";

// ─── A. 'nroot exacto ────────────────────────────────────────────────────────

#[test]
fn m19_nroot_exacto_y_modos() {
    let ir = ir_of(RAIZ);
    // ∛27 = 3 exacto; ∛2 = 1.25992104… → half_even a 6: 1.259921.
    let r = interp::Interp::run_entry(&ir, "cubica", &[]).unwrap();
    assert_eq!(r.show(), "3.000000", "{}", r.show());
    let r = interp::Interp::run_entry(&ir, "dos_cubico", &[]).unwrap();
    assert_eq!(r.show(), "1.259921", "{}", r.show());
    // Modos: floor 1.2599, ceiling 1.2600.
    let r = interp::Interp::run_entry(&ir, "pisos_cubicos", &[]).unwrap();
    assert_eq!(r.show(), "1.2599", "{}", r.show());
    let r = interp::Interp::run_entry(&ir, "techos_cubicos", &[]).unwrap();
    assert_eq!(r.show(), "1.2600", "{}", r.show());
    // Cuarta raíz exacta: 16^(1/4) = 2.
    let r = interp::Interp::run_entry(&ir, "cuarta", &[]).unwrap();
    assert_eq!(r.show(), "2.000000", "{}", r.show());
}

#[test]
fn m19_nroot_matriz_y_unidades() {
    let ir = ir_of(RAIZ);
    // Elemento a elemento: [8; 27] → [2; 3].
    let r = interp::Interp::run_entry(&ir, "matriz_cubica", &[]).unwrap();
    assert_eq!(r.show(), "[2.000000; 3.000000]", "{}", r.show());
    // Unidad [m^6] con n=3 → [m^2]: 125 → 5.
    let r = interp::Interp::run_entry(&ir, "area", &[]).unwrap();
    assert_eq!(r.show(), "5.000000", "{}", r.show());
}

#[test]
fn m19_nroot_negativo_e0602() {
    let e = render_errores(
        "module m;\n\
         function neg() -> Decimal<8, 6> is\n\
         begin\n\
         \x20   var x : Decimal<8, 6> = -27.000000;\n\
         \x20   return x'nroot(3, 6, half_even);\n\
         end neg;\n",
    );
    assert!(e.contains("E0602"), "precondición x ≥ 0: {}", e);
}

#[test]
fn m19_nroot_escala_e0203() {
    // nF = 6 < escala(x) = 7: la raíz correctamente redondeada exige nF ≥ s.
    let e = render_errores(
        "module m;\n\
         function esc() -> Decimal<8, 2> is\n\
         begin\n\
         \x20   var x : Decimal<8, 7> = 2.0000000;\n\
         \x20   return x'nroot(3, 2, half_even);\n\
         end esc;\n",
    );
    assert!(e.contains("E0203"), "escala insuficiente: {}", e);
    assert!(e.contains("nF (= 6)"), "{}", e);
}

#[test]
fn m19_nroot_grado_e9990() {
    // El grado es una raíz: n = 1 es la identidad, no una raíz.
    let e = render_errores(
        "module m;\n\
         function g1() -> Decimal<8, 6> is\n\
         begin\n\
         \x20   var x : Decimal<8, 6> = 27.000000;\n\
         \x20   return x'nroot(1, 6, half_even);\n\
         end g1;\n",
    );
    assert!(e.contains("E9990"), "grado n ≥ 2: {}", e);
    assert!(e.contains("grado"), "{}", e);
}

#[test]
fn m19_nroot_unidad_impar_e0402() {
    // [m^5] con n=3 → exponentes fraccionarios (E0402).
    let e = render_errores(
        "module m;\n\
         unit m;\n\
         function imp() -> Decimal<9, 6> is\n\
         begin\n\
         \x20   var v : Decimal<9, 6>[m^5] = 8.000000[m^5];\n\
         \x20   return v'nroot(3, 6, half_even);\n\
         end imp;\n",
    );
    assert!(e.contains("E0402"), "exponentes múltiplos de n: {}", e);
    assert!(e.contains("MÚLTIPLOS"), "{}", e);
}

#[test]
fn m19_paridad_sin_empates() {
    // El umbral por PARIDAD decide el redondeo SIN empates: rⁿ y (r+1)ⁿ
    // consecutivos → suma impar; 2N par. ∛2·10^18: r = 1259921 y la
    // comparación 2N ≥ r³+(r+1)³ decide 1.259921 (verificado arriba);
    // aquí el caso LÍMITE: (1.259921)³ < 2·10^18 < (1259921+1)³.
    let ir = ir_of(RAIZ);
    // El valor ya está verificado en m19_nroot_exacto_y_modos; aquí se
    // documenta que el camino es la COMPARACIÓN (no flotantes).
    let r = interp::Interp::run_entry(&ir, "dos_cubico", &[]).unwrap();
    assert_eq!(r.show(), "1.259921", "{}", r.show());
}

// ─── B. inversa (std.linalg) + cruce con solve ──────────────────────────────

fn mat_a() -> Val {
    // A = [[2, 1]; [1, 3]] (escala 6, row-major).
    Val::mat(2, 2, vec![dec(2000000, 6), dec(1000000, 6), dec(1000000, 6), dec(3000000, 6)])
}

fn mat_f() -> Val {
    // f = [3; 5] (columna).
    Val::mat(2, 1, vec![dec(3000000, 6), dec(5000000, 6)])
}

const MEC: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/mecanica.aba");

#[test]
fn m19_inversa_cruce_con_solve() {
    let ir = load_project(MEC).expect("proyecto mecanica");
    // x = A⁻¹·f por la INVERSA (M19)...
    let inv = interp::Interp::run_entry(&ir, "por_inversa", &[mat_a(), mat_f()]).expect("sin abort");
    assert_eq!(inv.show(), "Ok([0.800000; 1.400000])", "{}", inv.show());
    // ...y por la gaussiana DIRECTA de M16: DOS caminos, UNA respuesta.
    let sol = interp::Interp::run_entry(&ir, "por_solve", &[mat_a(), mat_f()]).expect("sin abort");
    assert_eq!(sol.show(), "Ok([0.800000; 1.400000])", "{}", sol.show());
}

#[test]
fn m19_inversa_singular_es_err() {
    let ir = load_project(MEC).expect("proyecto mecanica");
    // [[1, 2]; [2, 4]] es singular: el pivote cae a 0 → Err(E0601), NUNCA abort.
    let sing = Val::mat(2, 2, vec![dec(1000000, 6), dec(2000000, 6), dec(2000000, 6), dec(4000000, 6)]);
    let r = interp::Interp::run_entry(&ir, "por_inversa", &[sing, mat_f()]).expect("sin abort");
    assert_eq!(r.show(), "Err(E0601)", "{}", r.show());
}

#[test]
fn m19_lado_cubo_y_periodo() {
    let ir = load_project(MEC).expect("proyecto mecanica");
    // ∛8 = 2 exacto; ∛2 = 1.259921 (unidades [m³]→[m] por el checker).
    let r = interp::Interp::run_entry(&ir, "lado_cubo", &[dec(8000000, 6)]).expect("sin abort");
    assert_eq!(r.show(), "2.000000", "{}", r.show());
    let r = interp::Interp::run_entry(&ir, "lado_cubo", &[dec(2000000, 6)]).expect("sin abort");
    assert_eq!(r.show(), "1.259921", "{}", r.show());
    // Cara: ∛8² = 4.
    let r = interp::Interp::run_entry(&ir, "cara_cubo", &[dec(8000000, 6)]).expect("sin abort");
    assert_eq!(r.show(), "4.000000", "{}", r.show());
    // Período: 2π·√(1/9.8) con 'sqrt (M17, caso n=2) sobre [s²] → [s].
    let r = interp::Interp::run_entry(&ir, "periodo", &[dec(102041, 6)]).expect("sin abort");
    assert_eq!(r.show(), "2.007094", "{}", r.show());
}

// ─── C. REGRESIÓN P3-Mul: el literal es COEFICIENTE en Mul ──────────────────

#[test]
fn m19_mul_literal_coeficiente() {
    // 2.0 · x[m] = 2·x con unidad [m] — NO [m²] (la adopción P3 solo
    // aplica a Add/Sub/comparaciones; RFC-0002 §3.4).
    let ir = ir_of(
        "module m19b;\n\
         unit m;\n\
         function doble(x : Decimal<8, 2>[m]) -> Decimal<9, 2>[m] is\n\
         begin\n\
         \x20   return (2.0 * x)'round(2, half_even);\n\
         end doble;\n",
    );
    let r = interp::Interp::run_entry(&ir, "doble", &[dec(2150, 2)]).expect("sin abort");
    assert_eq!(r.show(), "43.00", "{}", r.show());
    // Espejo: x[m] * 2.0 → [m] también.
    let ir = ir_of(
        "module m19c;\n\
         unit m;\n\
         function doble(x : Decimal<8, 2>[m]) -> Decimal<9, 2>[m] is\n\
         begin\n\
         \x20   return (x * 2.0)'round(2, half_even);\n\
         end doble;\n",
    );
    let r = interp::Interp::run_entry(&ir, "doble", &[dec(2150, 2)]).expect("sin abort");
    assert_eq!(r.show(), "43.00", "{}", r.show());
}

// ─── D. e2e gcc ──────────────────────────────────────────────────────────────

#[test]
fn m19_e2e_gcc() {
    let ir = load_project(MEC).expect("proyecto mecanica");
    let c = backend_c::emit_module(&ir);
    let h = backend_c::emit_header(&ir).expect("header");
    let dir = std::env::temp_dir().join(format!("aba_m19_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("mecanica.c"), &c).expect("C");
    std::fs::write(dir.join("mecanica.h"), h).expect("H");
    std::fs::write(
        dir.join("main.c"),
        r#"#include <stdio.h>
#include "mecanica.h"
int main(void) {
    aba_i128 lado = abada_mecanica_lado_cubo(8000000); /* 8.000000[m^3], s=6 */
    printf("lado=%lld.%06lld\n", (long long)(lado / 1000000), (long long)(lado % 1000000));
    /* A = [[2,1];[1,3]], f = [3;5] (todo escala 6) */
    static const aba_i128 A[4] = {2000000, 1000000, 1000000, 3000000};
    static const aba_i128 f[2] = {3000000, 5000000};
    aba_i128 out[2];
    aba_res r = abada_mecanica_por_inversa(A, 2, 2, f, 2, 1, out);
    if (r.ok) printf("x=%lld.%06lld;%lld.%06lld\n",
        (long long)(out[0] / 1000000), (long long)(out[0] % 1000000),
        (long long)(out[1] / 1000000), (long long)(out[1] % 1000000));
    else printf("x=Err(%d)\n", r.err);
    /* singular: [[1,2];[2,4]] */
    static const aba_i128 S[4] = {1000000, 2000000, 2000000, 4000000};
    aba_res q = abada_mecanica_por_inversa(S, 2, 2, f, 2, 1, out);
    printf("sing=%s\n", q.ok ? "ok" : "err");
    return 0;
}
"#,
    )
    .expect("driver");
    let bpath = dir.join("prog");
    let comp = std::process::Command::new("cc")
        .arg(dir.join("mecanica.c"))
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
        "el C de M19 debe compilar y enlazar (-lm): {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = std::process::Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success(), "sin aborts: {}", String::from_utf8_lossy(&run.stderr));
    let so = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(
        so.trim(),
        "lado=2.000000\nx=0.800000;1.400000\nsing=err",
        "{}",
        so
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── E. Regresión ────────────────────────────────────────────────────────────

#[test]
fn m19_corpus_sigue_verde() {
    for f in ["mecanica.aba", "geo.aba", "simstat.aba", "analisis.aba", "stdcliente.aba"] {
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
