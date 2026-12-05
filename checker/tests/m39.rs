//! Batería M39: STD.ODE — integración RK4 con paso EXACTO.
//!
//! La cuarta pieza de la lección mathlib para el físico: Runge-Kutta
//! clásico de 4 etapas sobre Decimal, con la política de redondeos
//! declarados por paso ('div(2, 12) por medio paso, 'round(12) de la
//! combinación Σk, 'div(6, 12) del cociente) y el dominio del estado
//! en checked (Err(E0501) honesto). Modelos canónicos porque el
//! lenguaje v0.5 no tiene funciones como valores:
//!   * decaimiento y' = −k·y → y₁ = y₀·P(z) EXACTO (polinomio grado 4)
//!   * enfriamiento y' = −k(y−T) → T + (y₀−T)·P(z)
//!   * proyectil y' = v, v' = −g → CINEMÁTICA EXACTA
//!   * armónico y' = v, v' = −ω²y → RK4 NO es exacto: error documentado
//!
//! Dos reglas del presupuesto que los negativos DEMUESTRAN:
//!   * sin checked final → E0501 (los intervalos conservadores de la
//!     cascada crecen ~3× el rango: el teorema del crecimiento)
//!   * el D de un producto es D_a + D_b (conservador i128) → con
//!     Estado Decimal<26, 12> la cascada profunda es E0102; con D=20 cabe
//!
//! Oráculos EXTERNOS (matemática, no host): z = 0.024 → P(0.024) =
//! 0.976285709824; y₁ = 97.628570982400, y₂ = 95.313378720655,
//! y₃ = 93.053089600018, y₄ = 90.846401631470; enfriamiento
//! 88.339999687680; proyectil 98.775000000000/−4.900000000000 y
//! 95.100000000000/−9.800000000000; resorte 0.980066666667/
//! −0.397333333333 (referencia cos(0.2): Δ ≈ 8.9e-8).
//!
//! Frentes: A. la ROM, B. el workbench verifica, C. oráculos por CLI,
//! D. los negativos E0501/E0102, E. las 9 ROM.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const EVOL: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/evolucion.aba");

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
    let dir = std::env::temp_dir().join(format!("m39-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tmp");
    dir
}

// ─── A. La ROM ───────────────────────────────────────────────────────────────

#[test]
fn m39_stdode_registrada_en_la_rom() {
    let names = abada_checker::app::stdlib::names();
    assert!(names.contains(&"std.ode"), "names: {:?}", names);
    let src = abada_checker::app::stdlib::lookup("std.ode").expect("lookup");
    assert!(src.contains("module std.ode;"));
    assert!(
        src.contains("paso_decaimiento")
            && src.contains("paso_proyectil_y")
            && src.contains("paso_armonico_v")
            && src.contains("evoluciona"),
        "la familia RK4 está en la ROM"
    );
}

// ─── B. El workbench verifica ────────────────────────────────────────────────

#[test]
fn m39_evolucion_verifica_con_la_rom() {
    let (ok, out, _) = cli(&[EVOL]);
    assert!(ok, "evolucion.aba debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
    assert!(out.contains("0 diagnóstico(s)"), "{}", out);
}

// ─── C. Oráculos exactos por CLI ─────────────────────────────────────────────

#[test]
fn m39_rk4_decaimiento_paso_exacto() {
    // z = λ·h = 0.024 → P(z) = 1 − z + z²/2 − z³/6 + z⁴/24 = 0.976285709824
    // EXACTO (12 decimales) → y₁ = 100·P = 97.628570982400
    assert_eq!(exec(EVOL, "actividad_1h", ""), "Ok(97.628570982400)");
}

#[test]
fn m39_rk4_decaimiento_segundo_paso() {
    // y₂ = y₁·P redondeado a 12: 95.313378720655 (python exacto)
    let dir = dir_de("d2");
    let src = "module t;\nimport std.ode.*;\nexport function d2 () -> Result<Decimal<20, 12>> is\nbegin\n    return paso_decaimiento(97.628570982400, 0.02, 1.20);\nend d2;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    assert_eq!(exec(path.to_str().expect("ruta"), "d2", ""), "Ok(95.313378720655)");
}

#[test]
fn m39_rk4_evolucion_lazo_demostrable() {
    // el lazo for 1..C con C genérico: evoluciona<3> = 93.053089600018
    // y el workbench con <4> = 90.846401631470 (cadena y_n·P, python exacto)
    let dir = dir_de("e3");
    let src = "module t;\nimport std.ode.*;\nexport function e3 () -> Result<Decimal<20, 12>> is\nbegin\n    return evoluciona<3>(100.000000000000, 0.02, 1.20);\nend e3;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    assert_eq!(exec(path.to_str().expect("ruta"), "e3", ""), "Ok(93.053089600018)");
    assert_eq!(exec(EVOL, "actividad_4h", ""), "Ok(90.846401631470)");
}

#[test]
fn m39_newton_enfriamiento() {
    // T + (y₀−T)·P(z) = 20 + 70·0.976285709824 = 88.339999687680 EXACTO
    assert_eq!(exec(EVOL, "cafe_1paso", ""), "Ok(88.339999687680)");
}

#[test]
fn m39_proyectil_kinematica_exacta_un_paso() {
    // RK4 integra polinomios de grado ≤ 4 SIN error: y(0.5) = 100 − 9.8·0.25/2
    // = 98.775 y v(0.5) = −4.9 EXACTOS
    assert_eq!(exec(EVOL, "altura_1paso", ""), "Ok(98.775000000000)");
    assert_eq!(exec(EVOL, "velocidad_1paso", ""), "Ok(-4.900000000000)");
}

#[test]
fn m39_proyectil_kinematica_exacta_dos_pasos() {
    // y(1.0) = 100 − 9.8·0.5 = 95.100 y v(1.0) = −9.8 EXACTOS (composición)
    assert_eq!(exec(EVOL, "altura_2pasos", ""), "Ok(95.100000000000)");
    assert_eq!(exec(EVOL, "velocidad_2pasos", ""), "Ok(-9.800000000000)");
}

#[test]
fn m39_resorte_error_del_metodo_documentado() {
    // RK4 NO es exacto para cos/sin: y₁ = 0.980066666667 (referencia
    // cos(0.2) = 0.980066577841…, Δ ≈ 8.9e-8 — la honestidad del método)
    assert_eq!(exec(EVOL, "resorte_y", ""), "Ok(0.980066666667)");
    assert_eq!(exec(EVOL, "resorte_v", ""), "Ok(-0.397333333333)");
}

// ─── D. Los negativos: las reglas DEMOSTRADAS por el checker ─────────────────

#[test]
fn m39_e0501_cascada_sin_checked() {
    // el paso SIN checked final: los intervalos conservadores de la
    // cascada crecen ~3× el rango del estado → E0501 con la ayuda
    // apuntando a checked (el teorema del crecimiento)
    let dir = dir_de("neg501");
    let src = "module neg;\ntype E = Decimal<20, 12> where -9999999.999999999999 .. 9999999.999999999999;\ntype T = Decimal<4, 2> where 0.00 .. 2.00;\nexport function roto (y : E, k : T, h : T) -> Result<E> is\nbegin\n    let k1 = -(k * y);\n    let inc = (k1 * h)'div(2, 12, half_even);\n    return y + inc;\nend roto;\n";
    let path = dir.join("neg.aba");
    std::fs::write(&path, src).expect("neg");
    let (ok, out, _) = cli(&[path.to_str().expect("ruta")]);
    assert!(!ok, "la cascada sin checked debía fallar: {}", out);
    assert!(out.contains("E0501"), "{}", out);
    assert!(out.contains("inferido"), "{}", out);
    assert!(out.contains("checked"), "la ayuda apunta a checked: {}", out);
}

#[test]
fn m39_e0102_presupuesto_de_producto() {
    // el D de un producto es D_a + D_b (conservador i128, sin razonar
    // intervalos): con Estado Decimal<26, 12> la cascada profunda rompe
    // el presupuesto (40 > 38) — la ROM vive en D=20 y cabe (35 máx)
    let dir = dir_de("neg102");
    let src = "module neg;\ntype E = Decimal<26, 12> where -9999999.999999999999 .. 9999999.999999999999;\ntype T = Decimal<4, 2> where 0.00 .. 2.00;\nexport function roto (y : E, k : T, h : T) -> Result<E> is\nbegin\n    let k1 = -(k * y);\n    let k2 = -(k * (y + (k1 * h)'div(2, 12, half_even)));\n    let k3 = -(k * (y + (k2 * h)'div(2, 12, half_even)));\n    let k4 = -(k * (y + k3 * h));\n    return checked(k4);\nend roto;\n";
    let path = dir.join("neg.aba");
    std::fs::write(&path, src).expect("neg");
    let (ok, out, _) = cli(&[path.to_str().expect("ruta")]);
    assert!(!ok, "la cascada con D=26 debía fallar: {}", out);
    assert!(out.contains("E0102"), "{}", out);
    assert!(out.contains("presupuesto"), "{}", out);
}

// ─── E. Las 9 ROM ────────────────────────────────────────────────────────────

#[test]
fn m39_las_nueve_rom() {
    let names = abada_checker::app::stdlib::names();
    assert_eq!(
        names.len(),
        9,
        "money·si·stat·linalg·random·physics·errprop·fit·ode: {:?}",
        names
    );
    for n in names {
        let src = abada_checker::app::stdlib::lookup(n).expect(n);
        assert!(src.contains(&format!("module {};", n)), "{} autoconsistente", n);
    }
}
