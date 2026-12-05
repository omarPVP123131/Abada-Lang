//! Batería M37: STD.ERRPROP — propagación GUM por el modelo de medición.
//!
//! La parte 2 de la lección mathlib para el físico: las recetas de
//! sensibilidad cᵢ = ∂f/∂xᵢ de los modelos comunes (GUM §5.1.2), con las
//! contribuciones cᵢ·uᵢ combinadas en cuadratura EXACTA ('sqrt):
//!   * combinar_c2/c3 — el modelo general con cᵢ evaluadas en el punto
//!   * por_k — y = k·x → u_y = |k|·u_x
//!   * rel2 — y = x1·x2 (y x1/x2) → las relativas se combinan en cuadratura
//!   * potencia — y = x^n → u_y/y = |n|·u_x/x
//!
//! Oráculos EXTERNOS (matemática, no host):
//!   * contribuciones 3 y 4 → RSS = 5 (Pitágoras: el RSS ES una hipotenusa)
//!   * tres contribuciones unitarias → √3 = 1.7320508076 (10 decimales)
//!   * workbench del laboratorio (densidad.aba): ρ = 200/50 = 4.0000 g/cm³
//!     exacto; c_m = 0.02000, c_V = 0.08000 exactas; u_ρ = √(0.003² + 0.004²)
//!     = 0.005 EXACTO → la medición se reporta ρ = 4.0000 ± 0.0050 g/cm³.
//!   * el modelo con divisor paramétrico SIN checked es E0601 (R3).
//!
//! Frentes: A. la ROM, B. el workbench verifica, C. oráculos por CLI,
//! D. el negativo E0601, E. las 7 ROM.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const DENSIDAD: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/densidad.aba");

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
    let dir = std::env::temp_dir().join(format!("m37-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tmp");
    dir
}

// ─── A. La ROM ───────────────────────────────────────────────────────────────

#[test]
fn m37_stderprop_registrada_en_la_rom() {
    let names = abada_checker::app::stdlib::names();
    assert!(names.contains(&"std.errprop"), "names: {:?}", names);
    let src = abada_checker::app::stdlib::lookup("std.errprop").expect("lookup");
    assert!(src.contains("module std.errprop;"));
    assert!(src.contains("combinar_c2") && src.contains("por_k") && src.contains("rel2"));
}

// ─── B. El workbench verifica ────────────────────────────────────────────────

#[test]
fn m37_densidad_verifica_con_la_rom() {
    let (ok, out, _) = cli(&[DENSIDAD]);
    assert!(ok, "densidad.aba debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
    assert!(out.contains("0 diagnóstico(s)"), "{}", out);
}

// ─── C. Oráculos exactos por CLI ─────────────────────────────────────────────

#[test]
fn m37_gum_pitagoras_de_contribuciones() {
    // combinar_c2 recibe (c, u) pares: (3,1) y (4,1) → contribuciones 3 y 4
    // → sqrt(9 + 16) = 5 EXACTO — el RSS es una hipotenusa.
    let dir = dir_de("pit");
    let src = "module t;\nimport std.errprop.*;\nexport function pit () -> Decimal<20, 10> is\nbegin\n    return combinar_c2(3.00000, 1.00000, 4.00000, 1.00000);\nend pit;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    assert_eq!(exec(path.to_str().expect("ruta"), "pit", ""), "5.0000000000");
}

#[test]
fn m37_gum_raiz_de_tres() {
    // tres contribuciones unitarias → √3 = 1.7320508076 a 10 decimales
    // (el 'sqrt EXACTO correctamente redondeado del kernel M17)
    let dir = dir_de("r3");
    let src = "module t;\nimport std.errprop.*;\nexport function r3 () -> Decimal<20, 10> is\nbegin\n    return combinar_c3(1.00000, 1.00000, 1.00000, 1.00000, 1.00000, 1.00000);\nend r3;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    assert_eq!(exec(path.to_str().expect("ruta"), "r3", ""), "1.7320508076");
}

#[test]
fn m37_modelo_por_k() {
    // y = k·x → u_y = |k|·u_x: por_k(0.00250, 2.00000) = 0.0050000000
    let dir = dir_de("pk");
    let src = "module t;\nimport std.errprop.*;\nexport function pk () -> Decimal<18, 10> is\nbegin\n    return por_k(0.00250, 2.00000);\nend pk;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    assert_eq!(exec(path.to_str().expect("ruta"), "pk", ""), "0.0050000000");
}

#[test]
fn m37_modelo_relativas() {
    // y = x1·x2 → u_y/y = sqrt(ur1² + ur2²): rel2(3, 4) = 5 (Pitágoras otra vez)
    let dir = dir_de("rel");
    let src = "module t;\nimport std.errprop.*;\nexport function rp () -> Decimal<10, 6> is\nbegin\n    return rel2(3.00000, 4.00000);\nend rp;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    assert_eq!(exec(path.to_str().expect("ruta"), "rp", ""), "5.000000");
}

#[test]
fn m37_modelo_potencia() {
    // y = x^n → u_y/y = |n|·u_x/x: potencia(0.01000, 2) = 0.02000
    let dir = dir_de("pw");
    let src = "module t;\nimport std.errprop.*;\nexport function pw () -> Decimal<10, 5> is\nbegin\n    return potencia(0.01000, 2);\nend pw;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    assert_eq!(exec(path.to_str().expect("ruta"), "pw", ""), "0.02000");
}

#[test]
fn m37_densidad_workbench_oraculos_exactos() {
    // EL WORKBENCH DEL LABORATORIO, todo exacto:
    //   ρ = 200.0000 g / 50.0000 cm³ = 4.0000 g/cm³
    //   c_m = 1/V = 0.02000 · c_V = m/V² = 0.08000 (GUM §5.1.2, evaluadas)
    //   u_ρ = sqrt((0.02000·0.15000)² + (0.08000·0.05000)²) = √(9e-6+16e-6)
    //       = √(25e-6) = 0.005 EXACTO → ρ = 4.0000 ± 0.0050 g/cm³
    assert_eq!(exec(DENSIDAD, "rho_medida", ""), "4.0000");
    assert_eq!(exec(DENSIDAD, "c_m", ""), "0.02000");
    assert_eq!(exec(DENSIDAD, "c_V", ""), "0.08000");
    assert_eq!(exec(DENSIDAD, "u_rho", ""), "0.0050000000");
}

// ─── D. El negativo: R3 se aplica al modelo ──────────────────────────────────

#[test]
fn m37_e0601_divisor_parametrico_sin_checked() {
    // c_m = 1/V con V PARAMÉTRICO y sin checked: E0601 (la posibilidad de
    // V = 0 se convierte en Result — el modelo del corpus lo hace bien)
    let dir = dir_de("neg");
    let src = "module neg;\nunit cm3;\ntype V = Decimal<8, 4>[cm3] where 0.0000 .. 9999.9999;\nexport function roto (V : V) -> Decimal<8, 4> is\nbegin\n    return 1.00000'div(V, 5, half_even);\nend roto;\n";
    let path = dir.join("neg.aba");
    std::fs::write(&path, src).expect("neg");
    let (ok, out, _) = cli(&[path.to_str().expect("ruta")]);
    assert!(!ok, "div por param sin checked debía fallar: {}", out);
    assert!(out.contains("E0601"), "{}", out);
    assert!(out.contains("contiene al 0"), "{}", out);
    assert!(out.contains("checked"), "la ayuda apunta a checked: {}", out);
}

// ─── E. La familia ROM (la cardinalidad la fija la batería vigente) ─────────

#[test]
fn m37_errprop_en_la_familia_rom() {
    // Patrón histórico m4/m5: la familia CRECE (m38 añade std.fit) — aquí
    // solo pertenencia y autoconsistencia; la cardinalidad exacta la fija
    // la batería del hito vigente (m38_las_ocho_rom).
    let names = abada_checker::app::stdlib::names();
    assert!(names.contains(&"std.errprop"), "names: {:?}", names);
    for n in names {
        let src = abada_checker::app::stdlib::lookup(n).expect(n);
        assert!(src.contains(&format!("module {};", n)), "{} autoconsistente", n);
    }
}
