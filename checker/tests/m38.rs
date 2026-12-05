//! Batería M38: STD.FIT — el ajuste por mínimos cuadrados EXACTO.
//!
//! La tercera pieza de la lección mathlib para el físico: la recta de
//! calibración y = m·x + b sobre las SUMAS SUFICIENTES, con s por la
//! identidad de las sumas (SSE = Syy_c − Sxy_c²/Sxx_c — el camino sin
//! residuales encadenados) y las incertidumbres u_m = s/√Σ(x−x̄)² y
//! u_b = s·√(1/n + x̄²/Σd²) por errprop.
//!
//! Oráculos EXTERNOS (matemática, no host):
//!   * corpus 25/55/65/95 °C con R = (112, 123, 120, 141) Ω:
//!     m = 4000/10000 = 0.4000 · b = 1000000/10000 = 100.0000
//!     s = √(50/2) = 5.0000 · u_m = 5/√2500 = 0.1000
//!     u_b = 5·√(0.25 + 3600/2500) = 5·√1.69 = 6.5000 (√1.69 = 1.3)
//!     R(25 °C) = 0.4·25 + 100 = 110.00000 Ω con unidades verificadas
//!   * el ajuste degenerado (todas las x iguales) → Err(E0601)
//!   * el divisor del ajuste sin checked es E0601 (R3)
//!   * generalidad: corpus escalado ×2 → m = 0.2000 (b, s, u's invariantes)
//!
//! Frentes: A. la ROM, B. el workbench verifica, C. oráculos por CLI,
//! D. el negativo E0601, E. generalidad, F. las 8 ROM.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const CAL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/calibracion.aba");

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

fn dir_de(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("m38-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tmp");
    dir
}

// ─── A. La ROM ───────────────────────────────────────────────────────────────

#[test]
fn m38_stdfit_registrada_en_la_rom() {
    let names = abada_checker::app::stdlib::names();
    assert!(names.contains(&"std.fit"), "names: {:?}", names);
    let src = abada_checker::app::stdlib::lookup("std.fit").expect("lookup");
    assert!(src.contains("module std.fit;"));
    assert!(
        src.contains("pendiente") && src.contains("s_resid6") && src.contains("u_pendiente"),
        "la familia del ajuste está en la ROM"
    );
}

// ─── B. El workbench verifica ────────────────────────────────────────────────

#[test]
fn m38_calibracion_verifica_con_la_rom() {
    let (ok, out, _) = cli(&[CAL]);
    assert!(ok, "calibracion.aba debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
    assert!(out.contains("0 diagnóstico(s)"), "{}", out);
}

// ─── C. Oráculos exactos por CLI ─────────────────────────────────────────────

#[test]
fn m38_ajuste_pendiente() {
    // m = (4·30760 − 240·496)/(4·16900 − 240²) = 4000/10000 = 0.4000
    assert_eq!(exec(CAL, "m_ajuste", ""), "Ok(0.4000)");
}

#[test]
fn m38_ajuste_intercepto() {
    // b = (496·16900 − 240·30760)/(4·16900 − 240²) = 1000000/10000 = 100.0000
    assert_eq!(exec(CAL, "b_ajuste", ""), "Ok(100.0000)");
}

#[test]
fn m38_ajuste_s_por_la_identidad_de_sumas() {
    // SSE = Syy_c − Sxy_c²/Sxx_c = 450 − 1000²/2500 = 50 → s = √(50/2) = 5.0000
    assert_eq!(exec(CAL, "s_ajuste", ""), "Ok(5.0000)");
}

#[test]
fn m38_ajuste_dispersión_en_x() {
    // Σ(xᵢ−x̄)² con x̄ = 60.0: (−35)²+(−5)²+5²+35² = 2500.00 (√ = 50.0000)
    assert_eq!(exec(CAL, "scat_c", ""), "2500.00");
}

#[test]
fn m38_ajuste_u_pendiente() {
    // u_m = s/√scat = 5.0000/50.0000 = 0.1000
    assert_eq!(exec(CAL, "u_m_ajuste", ""), "Ok(0.1000)");
}

#[test]
fn m38_ajuste_u_intercepto() {
    // u_b = s·√(1/4 + 60²/2500) = 5·√1.69 = 5·1.3 = 6.5000 EXACTO
    assert_eq!(exec(CAL, "u_b_ajuste", ""), "Ok(6.5000)");
}

#[test]
fn m38_ecuacion_calibrada_en_unidades() {
    // R(T) = m·T + b con unidades adosadas y verificadas
    // ([ohmpc]·[celsius] = [omega]): R(25 °C) = 0.4·25 + 100 = 110.00000 Ω
    assert_eq!(exec(CAL, "R_25", ""), "Ok(110.00000)");
}

#[test]
fn m38_ajuste_degenerado_es_err() {
    // x = (10, 10, 10, 10) → n·Sxx − Sx² = 1600 − 1600 = 0 → Err(E0601):
    // el ajuste degenerado es un VALOR Err, nunca un número inventado.
    assert_eq!(exec(CAL, "caso_degenerado", ""), "Err(E0601)");
}

// ─── D. El negativo: R3 se aplica al divisor del ajuste ──────────────────────

#[test]
fn m38_e0601_divisor_del_ajuste_sin_checked() {
    // dividir por den = n·Sxx − Sx² PARAMÉTRICO sin checked: E0601 (el
    // intervalo contiene al 0) — el modelo honesto lo convierte en Result.
    let dir = dir_de("neg");
    let src = "module neg;\nexport function roto (n : Decimal<2,0>, Sxx : Decimal<10,2>, Sx : Decimal<8,1>) -> Decimal<12,2> is\nbegin\n    let den = n * Sxx - Sx * Sx;\n    return 100.0000 'div(den, 4, half_even);\nend roto;\n";
    let path = dir.join("neg.aba");
    std::fs::write(&path, src).expect("neg");
    let (ok, out, _) = cli(&[path.to_str().expect("ruta")]);
    assert!(!ok, "div por el den del ajuste sin checked debía fallar: {}", out);
    assert!(out.contains("E0601"), "{}", out);
    assert!(out.contains("contiene al 0"), "{}", out);
    assert!(out.contains("checked"), "la ayuda apunta a checked: {}", out);
}

// ─── E. Generalidad: el corpus escalado ×2 ───────────────────────────────────

#[test]
fn m38_rom_generalidad_corpus_escalado() {
    // x' = 2x: Sx = 480.0, Sxx = 67600.00, Sxy = 61520.00 → m' = m/2
    // = 0.2000 EXACTO (b, s y las u's son invariantes bajo la escala).
    let dir = dir_de("esc");
    let src = "module t;\nimport std.fit.*;\nexport function p2 () -> Result<Decimal<21, 4>> is\nbegin\n    return pendiente(4, 61520.00, 480.0, 496.0, 67600.00);\nend p2;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    assert_eq!(exec(path.to_str().expect("ruta"), "p2", ""), "Ok(0.2000)");
}

// ─── F. La familia ROM (la cardinalidad la fija la batería vigente) ──────────

#[test]
fn m38_fit_en_la_familia_rom() {
    // Patrón histórico m4/m5: la familia CRECE (m39 añade std.ode) — aquí
    // solo pertenencia y autoconsistencia; la cardinalidad exacta la fija
    // la batería del hito vigente (m39_las_nueve_rom).
    let names = abada_checker::app::stdlib::names();
    assert!(names.contains(&"std.fit"), "names: {:?}", names);
    for n in names {
        let src = abada_checker::app::stdlib::lookup(n).expect(n);
        assert!(src.contains(&format!("module {};", n)), "{} autoconsistente", n);
    }
}
