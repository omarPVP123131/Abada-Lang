//! Batería M43: INTERVALOS DE PRIMERA CLASE (v0.6.1) — la joya del
//! checker sale del solver y se vuelve un VALOR del lenguaje.
//!
//! `examples/intervalo.aba` (25º cliente) ejercita la superficie completa:
//!   construcción `a..b`       → aritmética hacia afuera con kernels i128
//!   + − * escalares/mixtos    → escalas alineadas por ensanchamiento exacto
//!   `r1'div(r2, F)`           → cociente hacia afuera con escala EXPLÍCITA
//!   `in`                      → membresía de punto y contención de rangos
//!   'lo / 'hi / 'width        → proyecciones exactas
//!   retorno `-> intervalo`    → el valor CRUZA la firma (CLI imprime lo..hi)
//!   E0803/E0804/E0805         → la familia negativa con código, span y ayuda
//!   E0301                     → los intervalos M43 son adimensionales
//!
//! Oráculos: TODOS exactos por construcción (iv_add/iv_sub/iv_mul/
//! iv_div_out/iv_contains_point/iv_subset de abada-domain::interval).
//!
//! Frentes: A. el workbench verifica, B. los oráculos exactos por sección,
//! C. la familia negativa (estática con span + runtime E0803).

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const IV: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/intervalo.aba");

fn cli(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(BIN).args(args).output().expect("invocar CLI");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn exec(file: &str, fn_name: &str, inputs: &str) -> String {
    let (ok, out, err) = cli(&["--exec", file, fn_name, inputs]);
    assert!(ok, "--exec {} debía correr: {}{}", fn_name, out, err);
    out.trim().to_string()
}

/// Corpus negativo como literales (patrón m41): archivo temporal por caso.
fn neg(name: &str, src: &str) -> (bool, String) {
    let dir = std::env::temp_dir().join("abada-m43-neg");
    std::fs::create_dir_all(&dir).expect("tmpdir");
    let path = dir.join(format!("{}.aba", name));
    std::fs::write(&path, src).expect("escribir corpus negativo");
    let (ok, out, _) = cli(&[path.to_str().expect("ruta")]);
    (ok, out)
}

// ─── A. El workbench verifica ─────────────────────────────────────────────────

#[test]
fn m43_el_intervalo_verifica() {
    let (ok, out, _) = cli(&[IV]);
    assert!(ok, "intervalo.aba debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
    assert!(out.contains("0 diagnóstico(s)"), "{}", out);
    // la superficie completa está presente en el archivo
    let src = std::fs::read_to_string(IV).expect("intervalo.aba");
    for aguja in ["a..b", "'div(10..20, 2)", "'width", "'lo", "'hi", " in ", "-> intervalo"] {
        assert!(src.contains(aguja), "falta la construcción {}", aguja);
    }
}

// ─── B. Oráculos exactos por sección ──────────────────────────────────────────

#[test]
fn m43_suma_y_resta_hacia_afuera() {
    // [1,2]+[10,20] = [11,22] · [10,20]−[1,2] = [8,19]
    assert_eq!(exec(IV, "suma_hi", "[]"), "22");
    assert_eq!(exec(IV, "resta_lo", "[]"), "8");
}

#[test]
fn m43_producto_con_signos() {
    // [2,3]·[10,20] = [20,60] (ancho 40) · [−2,−1]·[3,5] = [−10,−3]
    assert_eq!(exec(IV, "mul_width", "[]"), "40");
    assert_eq!(exec(IV, "mul_neg_lo", "[]"), "-10");
}

#[test]
fn m43_division_con_escala_explicita_es_exacta() {
    // [1,2]/[10,20] a escala 2 = [0.05, 0.20] — sin redondeo, por construcción
    assert_eq!(exec(IV, "div_lo", "[]"), "0.05");
    assert_eq!(exec(IV, "div_hi", "[]"), "0.20");
}

#[test]
fn m43_escalas_mixtas_y_escalar() {
    // [1,2]+[0.50,1.00] = [1.50,3.00] (ancho 1.50) · 2·[1,3] = [2,6]
    assert_eq!(exec(IV, "mixto_width", "[]"), "1.50");
    assert_eq!(exec(IV, "escalar_hi", "[]"), "6");
}

#[test]
fn m43_gravedad_cuadrada() {
    // g ∈ [9.79, 9.81] → g² = [95.8441, 96.2361], ancho 0.3920
    assert_eq!(exec(IV, "g2_width", "[]"), "0.3920");
}

#[test]
fn m43_membresia_y_contencion() {
    assert_eq!(exec(IV, "dentro", "[]"), "true");
    assert_eq!(exec(IV, "fuera", "[]"), "false");
    assert_eq!(exec(IV, "contenido", "[]"), "true");
}

#[test]
fn m43_proyecciones_exactas() {
    assert_eq!(exec(IV, "lo_de", "[]"), "2");
    assert_eq!(exec(IV, "hi_de", "[]"), "3");
}

#[test]
fn m43_el_intervalo_cruza_la_firma() {
    // -> intervalo como retorno: la CLI imprime lo..hi canónico
    assert_eq!(exec(IV, "rango", "[]"), "11..22");
}

#[test]
fn m43_construccion_dinamica_valida() {
    // [1,4]: el ancho es 3 — la construcción con valores pasa el runtime
    assert_eq!(exec(IV, "ancho_dinamico", "[1, 4]"), "3");
}

// ─── C. La familia negativa: código + span + ayuda ────────────────────────────

#[test]
fn m43_lo_mayor_que_hi_es_e0803_estatico() {
    let src = "module n1;\nexport function f () -> Decimal<2, 0>\nis\nbegin\n    return (5..2)'hi;\nend f;\n";
    let (ok, out) = neg("e0803", src);
    assert!(!ok, "5..2 debía fallar en compile");
    assert!(out.contains("E0803"), "{}", out);
    assert!(out.contains("-->"), "sin span: {}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m43_denominador_con_cero_es_e0804_estatico() {
    let src = "module n2;\nexport function f () -> Decimal<5, 3>\nis\nbegin\n    return ((1..2)'div(-1..1, 3))'lo;\nend f;\n";
    let (ok, out) = neg("e0804", src);
    assert!(!ok, "el denominador que cruza el 0 debía fallar");
    assert!(out.contains("E0804"), "{}", out);
    assert!(out.contains("-->"), "sin span: {}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m43_division_sin_escala_es_e0805() {
    let src = "module n3;\nexport function f () -> Decimal<5, 2>\nis\nbegin\n    return ((1..2) / (3..4))'lo;\nend f;\n";
    let (ok, out) = neg("e0805", src);
    assert!(!ok, "`/` sobre intervalos debía exigir 'div(r2, F)");
    assert!(out.contains("E0805"), "{}", out);
    assert!(out.contains("-->"), "sin span: {}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m43_los_intervalos_son_adimensionales_e0301() {
    let src = "module n4;\nimport std.si.*;\nexport function f () -> Decimal<2, 0>\nis\nbegin\n    return (1[m]..2[m])'hi;\nend f;\n";
    let (ok, out) = neg("e0301", src);
    assert!(!ok, "extremos con unidades debían fallar");
    assert!(out.contains("E0301"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m43_lo_mayor_hi_en_runtime_e0803() {
    // la construcción con VALORES se valida en runtime: [5,2] es imposible
    let (ok, out, err) = cli(&["--exec", IV, "ancho_dinamico", "[5, 2]"]);
    assert!(!ok, "ancho_dinamico(5, 2) debía abortar");
    let todo = format!("{}{}", out, err);
    assert!(todo.contains("E0803"), "{}", todo);
}
