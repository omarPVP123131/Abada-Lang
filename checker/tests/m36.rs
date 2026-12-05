//! Batería M36: STD.PHYSICS — la lección mathlib para el físico.
//!
//! Constantes DEFINIDORAS del SI (2019) EXACTAS por definición como
//! Decimal (c, e, k_B, N_A) + h en yJ·s (su escala 42 en J·s excede el
//! presupuesto Decimal<38> — se escala y se DOCUMENTA, no se finge) +
//! constantes medidas CODATA con incertidumbre REPORTADA (nominal e
//! incertidumbre por separado) + propagación GUM por raíz de suma de
//! cuadrados con 'sqrt exacto.
//!
//! Oráculos EXTERNOS (física, no host):
//!   * c = 299792458 m/s — definición SI.
//!   * c² = 89875517873681764 — cuadrado exacto de 299792458
//!     (299792458² = 8.9875517873681764×10¹⁶); la energía es LINEAL
//!     en m: E(2 kg) = 2×E(1 kg) = 179751035747363528.
//!   * combinar2(3, 4) = 5 — Pitágoras: sqrt(9+16) = 5 EXACTO.
//!   * combinar4(0.5, 1.2, 0.8, 0.3) = sqrt(2.42) = 1.555635 (6 dec.,
//!     half_even — la raíz de 2.42 es 1.5556349191… → 1.555635).
//!   * N_A·e (faraday) = E0102: los TIPOS declarados suman 24+28 = 52
//!     dígitos > 38 — la frontera conservadora del presupuesto es el
//!     diagnóstico (la mantisa real de 34 cabría; el tipo no miente).
//!
//! Frentes: A. la ROM registrada, B. el corpus verifica, C. oráculos
//! exactos por CLI, D. el negativo E0102 de la frontera, E. humo del
//! stdlib (los 6 módulos).

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const FISICA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/fisica.aba");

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

// ─── A. La ROM ───────────────────────────────────────────────────────────────

#[test]
fn m36_stdphysics_registrada_en_la_rom() {
    let names = abada_checker::app::stdlib::names();
    assert!(names.contains(&"std.physics"), "names: {:?}", names);
    let src = abada_checker::app::stdlib::lookup("std.physics").expect("lookup");
    assert!(src.contains("module std.physics;"), "el fuente es el módulo correcto");
    assert!(src.contains("299792458"), "c exacta en la ROM");
    assert!(src.contains("6.02214076"), "N_A en la ROM");
}

// ─── B. El corpus verifica ───────────────────────────────────────────────────

#[test]
fn m36_fisica_verifica_con_la_rom() {
    let (ok, out, _) = cli(&[FISICA]);
    assert!(ok, "fisica.aba con std.physics debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
    assert!(out.contains("0 diagnóstico(s)"), "{}", out);
}

// ─── C. Oráculos exactos por CLI ─────────────────────────────────────────────

#[test]
fn m36_c_verificacion_cruzada_rom_vs_local() {
    // la constante CON unidad del cliente y la de la ROM son LA MISMA cifra
    assert_eq!(exec(FISICA, "c_coincide", ""), "true", "c() = 299792458 exacto");
}

#[test]
fn m36_energia_reposo_oraculo_exacto_y_lineal() {
    // c² = 89875517873681764 (definición SI; cuadrado exacto)
    assert_eq!(exec(FISICA, "energia_reposo", "1"), "89875517873681764");
    // la energía es LINEAL en m: E(2) = 2·E(1) — la exactitud escala
    assert_eq!(exec(FISICA, "energia_reposo", "2"), "179751035747363528");
}

#[test]
fn m36_gum_pitagoras_exacto() {
    // sqrt(3² + 4²) = sqrt(25) = 5 EXACTO — el oráculo de Pitágoras
    assert_eq!(exec(FISICA, "pitagoras_incertidumbre", ""), "5.000000");
}

#[test]
fn m36_gum_medicion_real() {
    // sqrt(0.5² + 1.2² + 0.8² + 0.3²) = sqrt(2.42) = 1.5556349191… → 1.555635
    assert_eq!(exec(FISICA, "medicion_real", ""), "1.555635");
}

#[test]
fn m36_codata_g_con_incertidumbre_reportada() {
    // G = 6.67430(15)e-11: la cifra del estándar EXACTA como cifra declarada
    assert_eq!(exec(FISICA, "g_nominal_corpus", ""), "0.0000000667430000");
    assert_eq!(exec(FISICA, "g_incertidumbre_corpus", ""), "0.0000000000000015");
}

// ─── D. La frontera conservadora: N_A·e es E0102 ─────────────────────────────

#[test]
fn m36_faraday_excede_presupuesto_es_e0102() {
    // Los TIPOS declarados de N_A (24) y e (28) suman 52 > 38: la mantisa
    // REAL del producto (34) cabría, pero el tipo no miente — el checker
    // exige estrechar intermedios explícitamente (E0102 con ayuda).
    let dir = std::env::temp_dir().join(format!("m36-neg-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tmp");
    let src = "module neg;\nimport std.physics.*;\nexport function faraday () -> Decimal<38, 0> is\nbegin\n    return n_avogadro() * e_carga();\nend faraday;\n";
    let path = dir.join("neg.aba");
    std::fs::write(&path, src).expect("neg");
    let (ok, out, _) = cli(&[path.to_str().expect("ruta")]);
    assert!(!ok, "N_A×e debía exceder el presupuesto: {}", out);
    assert!(out.contains("E0102"), "{}", out);
    assert!(out.contains("52"), "el detalle trae la suma de presupuestos: {}", out);
    assert!(out.contains("'round"), "la ayuda apunta al estrechamiento: {}", out);
}

// ─── E. La ROM completa sigue intacta ────────────────────────────────────────

#[test]
fn m36_los_seis_modulos_de_la_rom() {
    // M37: la ROM CRECIÓ a 7 módulos (std.errprop se suma); el test exige
    // que la familia M36 siga entera dentro de la ROM actual.
    let names = abada_checker::app::stdlib::names();
    for base in ["std.money", "std.si", "std.stat", "std.linalg", "std.random", "std.physics"] {
        assert!(names.contains(&base), "la familia M36 debía seguir: {:?}", names);
    }
    for n in names {
        let src = abada_checker::app::stdlib::lookup(n).expect(n);
        assert!(src.contains(&format!("module {};", n)), "{} autoconsistente", n);
    }
}
