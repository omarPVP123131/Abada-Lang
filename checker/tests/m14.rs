//! Batería M14: biblioteca matemática mínima — `dot`, `sum_axis` y la
//! matemática del universo Approx (`sqrt`/`exp`/`ln`/`sin`/`cos` + `'abs`).
//!
//! Deuda de spec (RFC-0003 §2 anunciaba `sum_axis`/`dot`/`map` como
//! builtins contextuales) + el hueco científico: el universo flotante no
//! tenía NI `abs`. Decisiones:
//!
//! * `dot(a, b)` = suma del Hadamard (desugared en el lower, SIN IR nuevo):
//!   dims idénticas exigidas (E0401), unidades multiplican ([m]·[m]→[m²]),
//!   exacto con conteo demostrado por cotas — el intervalo del producto
//!   CORRIGE la firma del llamador (el corpus lo documenta: Decimal<13,4>).
//! * `sum_axis(m, eje)`: eje 0 suma filas → vector fila 1×C; eje 1 suma
//!   columnas → columna R×1. El conteo de cada salida es la cota del dim
//!   colapsado (E0402 si no demostrable). IR `Ins::SumAxis` con helper C
//!   `aba_matsumaxis` (el índice de `mat_dims_expr` aprendió el brazo).
//! * Math Approx: `sqrt` exige exponentes PARES en la unidad ([m²]→[m] —
//!   ningún otro lenguaje lo verifica); `exp`/`ln`/`sin`/`cos` exigen el
//!   argumento dimensionless; el Exact no tiene transcendentes en v0.4
//!   (E9990 — atraviesa `approx()` explícito, R4). C vía `<math.h>`+libm.
//! * `'abs` flotante: preserva unidad y dims. `map` queda POSTERGADO
//!   explícito (funciones de primera clase).
//!
//! Frentes:
//! A. Exacto: dot con unidades, sum_axis por eje, rechazos de forma.
//! B. Approx: sqrt con unidad par/impar, transcendentes dimensionless,
//!    'abs flotante, math sobre Exact → E9990.
//! C. IR y C: listing, helper C, e2e gcc con libm (-lm).
//! D. Regresión: corpus completo.

use abada_checker::app::check;
use abada_checker::app::link;
use abada_checker::ir::backend_c;
use abada_checker::ir::interp::{self, Val};
use abada_checker::ir::lower::lower_module;
use abada_checker::syntax::parse_module;

const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");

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

const SONDA: &str = "\
module m14;
unit m;

export function dotm(a : Matrix<3, 1, Decimal<6, 2>[m]>, b : Matrix<3, 1, Decimal<6, 2>[m]>) -> Decimal<13, 4>[m^2] is
begin
    return dot(a, b);
end dotm;

export function fila_2() -> Decimal<4, 2> is
begin
    let a = [1.00, 2.00, 3.00; 4.00, 5.00, 6.00];
    return sum_axis(a, 1)[2, 1];
end fila_2;

export function col_3() -> Decimal<4, 2> is
begin
    let a = [1.00, 2.00, 3.00; 4.00, 5.00, 6.00];
    return sum_axis(a, 0)[1, 3];
end col_3;

export function raiz() -> Approx64[m] is
begin
    return sqrt(25.0f64[m^2]);
end raiz;

export function raiz2(x : Approx64[m^2]) -> Approx64[m] is
begin
    return sqrt(x);
end raiz2;

export function onda() -> Approx64 is
begin
    return sin(1.0f64) * sin(1.0f64) + cos(1.0f64) * cos(1.0f64);
end onda;

export function absoluto() -> Approx64[m] is
begin
    return (-3.5f64[m])'abs;
end absoluto;

export function col2(a : Matrix<2, 3, Decimal<6, 2>>) -> Decimal<7, 2> is
begin
    return sum_axis(a, 1)[2, 1];
end col2;
";

// ─── A. Exacto ──────────────────────────────────────────────────────────────

fn cc_disponible() -> bool {
    std::process::Command::new("cc")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn m14_dot_exacto_con_unidades() {
    // [1.00,2.00,3.00]ᵀ·[4.00,5.00,6.00]ᵀ = 4+10+18 = 32.0000 en [m²].
    let ir = ir_of(SONDA);
    let a = Val::mat(3, 1, vec![Val::dec(100, 2), Val::dec(200, 2), Val::dec(300, 2)]);
    let b = Val::mat(3, 1, vec![Val::dec(400, 2), Val::dec(500, 2), Val::dec(600, 2)]);
    let r = interp::Interp::run_entry(&ir, "dotm", &[a, b]).unwrap();
    assert_eq!(r.show(), "32.0000");
}

#[test]
fn m14_dot_shape_distinta_e0401() {
    let e = render_errores(
        "module m;\nfunction f(a : Matrix<3, 1, Decimal<6, 2>>, b : Matrix<1, 3, Decimal<6, 2>>) -> Decimal<13, 4> is\nbegin\n    return dot(a, b);\nend f;\n",
    );
    assert!(e.contains("E0401"), "{}", e);
    assert!(e.contains("elemento a elemento"), "{}", e);
}

#[test]
fn m14_sum_axis_ambos_ejes() {
    // eje 1 → columna [6; 15] → elemento [2,1] = 15.00.
    // eje 0 → fila [5, 7, 9] → elemento [1,3] = 9.00.
    let ir = ir_of(SONDA);
    let r = interp::Interp::run_entry(&ir, "fila_2", &[]).unwrap();
    assert_eq!(r.show(), "15.00");
    let r = interp::Interp::run_entry(&ir, "col_3", &[]).unwrap();
    assert_eq!(r.show(), "9.00");
    // Paramétrica: el driver C arma la matriz 2×3 y el índice [2,1] es 15.00.
    let m = Val::mat(
        2,
        3,
        vec![
            Val::dec(100, 2),
            Val::dec(200, 2),
            Val::dec(300, 2),
            Val::dec(400, 2),
            Val::dec(500, 2),
            Val::dec(600, 2),
        ],
    );
    let r = interp::Interp::run_entry(&ir, "col2", &[m]).unwrap();
    assert_eq!(r.show(), "15.00");
}

// ─── B. Approx ──────────────────────────────────────────────────────────────

#[test]
fn m14_sqrt_unidad_par() {
    // sqrt(25.0[m²]) = 5 [m] — el checker DIVIDE los exponentes de la unidad.
    let ir = ir_of(SONDA);
    let r = interp::Interp::run_entry(&ir, "raiz", &[]).unwrap();
    assert_eq!(r.show(), "5");
    let r = interp::Interp::run_entry(&ir, "raiz2", &[Val::Real64(2.25)]).unwrap();
    let v: f64 = r.show().parse().expect("f64");
    assert!((v - 1.5).abs() < 1e-12, "sqrt(2.25) = 1.5, obtuve {}", v);
}

#[test]
fn m14_identidad_trigonometrica() {
    // sin²x + cos²x ≈ 1 (el orden de reducción flotante es el documentado).
    let ir = ir_of(SONDA);
    let r = interp::Interp::run_entry(&ir, "onda", &[]).unwrap();
    let v: f64 = r.show().parse().expect("f64");
    assert!((v - 1.0).abs() < 1e-12, "sin²+cos² = 1, obtuve {}", v);
}

#[test]
fn m14_abs_flotante_preserva_unidad() {
    let ir = ir_of(SONDA);
    let r = interp::Interp::run_entry(&ir, "absoluto", &[]).unwrap();
    assert_eq!(r.show(), "3.5");
}

#[test]
fn m14_sqrt_exponente_impar_e0402() {
    let e = render_errores(
        "module m;\nunit m;\nfunction f(x : Approx64[m]) -> Approx64 is\nbegin\n    return sqrt(x);\nend f;\n",
    );
    assert!(e.contains("E0402"), "{}", e);
    assert!(e.contains("exponentes PARES"), "{}", e);
}

#[test]
fn m14_exp_exige_dimensionless_e0301() {
    let e = render_errores(
        "module m;\nunit s;\nfunction f(x : Approx64[s]) -> Approx64 is\nbegin\n    return exp(x);\nend f;\n",
    );
    assert!(e.contains("E0301"), "{}", e);
    assert!(e.contains("dimensionless"), "{}", e);
}

#[test]
fn m14_math_sobre_exacto_e9990() {
    // El Exact no tiene transcendentes en v0.4: atraviesa approx() explícito.
    let e = render_errores(
        "module m;\nfunction f() -> Decimal<2, 0> is\nbegin\n    return sqrt(16);\nend f;\n",
    );
    assert!(e.contains("E9990"), "{}", e);
    assert!(e.contains("universo Approx"), "{}", e);
}

// ─── C. IR y C ──────────────────────────────────────────────────────────────

#[test]
fn m14_listing_muestra_lo_nuevo() {
    let ir = ir_of(SONDA);
    let l = abada_checker::ir::listing(&ir);
    assert!(l.contains("sum_axis("), "sum_axis en listing: {}", l);
    assert!(l.contains("sqrt("), "sqrt en listing: {}", l);
    // dot es azúcar: Hadamard + Sum en el IR (sin instrucción nueva).
    assert!(l.contains(".*"), "Hadamard del dot en listing: {}", l);
    assert!(l.contains(" = sum("), "reducción del dot en listing: {}", l);
}

#[test]
fn m14_e2e_gcc_con_libm() {
    if !cc_disponible() {
        eprintln!("cc no disponible: m14_e2e_gcc_con_libm omitida (el corpus oráculo ya verificó la semántica)");
        return;
    }
    // El C usa <math.h> → el anfitrión enlaza -lm (documentado).
    let ir = ir_of(SONDA);
    let dir = std::env::temp_dir().join(format!("aba_m14_e2e_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("m14.c"), backend_c::emit_module(&ir)).expect("c");
    std::fs::write(dir.join("m14.h"), backend_c::emit_header(&ir).expect("header")).expect("h");
    std::fs::write(
        dir.join("driver.c"),
        "#include <stdio.h>\n\
         #include \"m14.h\"\n\
         int main(void) {\n\
             static const aba_i128 da[3] = {100, 200, 300};\n\
             static const aba_i128 db[3] = {400, 500, 600};\n\
             printf(\"dot=%lld\\n\", (long long)abada_m14_dotm(da, 3, 1, db, 3, 1));\n\
             static const aba_i128 dm[6] = {100, 200, 300, 400, 500, 600};\n\
             printf(\"col2=%lld\\n\", (long long)abada_m14_col2(dm, 2, 3));\n\
             printf(\"raiz=%g\\n\", abada_m14_raiz2(25.0));\n\
             return 0;\n\
         }\n",
    )
    .expect("driver");
    let bin = dir.join("m14");
    let comp = std::process::Command::new("cc")
        .arg(dir.join("m14.c"))
        .arg(dir.join("driver.c"))
        .arg("-I")
        .arg(&dir)
        .arg("-lm")
        .arg("-o")
        .arg(&bin)
        .output()
        .expect("invocar cc");
    assert!(
        comp.status.success(),
        "el C con dot/sum_axis/math debe compilar y enlazar (con -lm): {}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let run = std::process::Command::new(&bin).output().expect("correr");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n"),
        "dot=320000\ncol2=1500\nraiz=5\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── D. Regresión ───────────────────────────────────────────────────────────

#[test]
fn m14_corpus_completo_sigue_verde() {
    let casos = [
        "dinamica.aba",
        "facturacion.aba",
        "patrones.aba",
        "presupuesto.aba",
        "simstat.aba",
        "statslib.aba",
        "cliente.aba",
        "stdcliente.aba",
    ];
    for c in casos {
        let path = format!("{}/{}", EX, c);
        let project = link::discover(&path).unwrap_or_else(|e| panic!("{}: {}", c, e));
        let flat = link::flatten(&project.deps);
        let out = check::check_project(&project.main, &flat, false);
        assert!(
            out.ok,
            "{} debía seguir verificando: {:?}",
            c,
            out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
        );
    }
}
