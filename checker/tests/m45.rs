//! Batería M45: ERRPROP SIMBÓLICO PURO (v0.6.3) — `f'deriv(p, v1, …, vn)`
//! convierte el NOMBRE de una función local en VALOR: la derivada ∂f/∂p se
//! CONSTRUYE en compile-time por reglas algebraicas exactas (única fuente:
//! abada-lang::deriv — el mismo motor alimenta la inferencia y la bajada a
//! IR/C) y se evalúa sustituyendo los parámetros por los argumentos, que
//! HEREDAN la unidad del parámetro.
//!
//! El oráculo estrella: las sensibilidades que fisico.aba/densidad.aba
//! escribieron A MANO en M37 (c_m = 1/V = 0.0200, c_V = m/V² = −0.0800)
//! aquí SALEN del modelo ρ = m/V — y la u_ρ GUM = 0.0050 se recompon con
//! ellas (√((c_m·u_m)² + (c_V·u_V)²)). La consistencia de unidades es
//! TEOREMA de la construcción: cada término de d(e)/dx tiene unidad
//! U(e)/U(x) — 1/cm³, g/cm⁶, s⁻¹, m/s² — y c·u vuelve a g/cm³.
//!
//! Frentes: A. verify + formatter canónico, B. oráculos EXACTOS del
//! intérprete (tres modelos: cociente, cociente con unidades distintas,
//! producto pura), C. la familia negativa (E0806 cuerpo no-modelo,
//! E0807 param ajeno/aridad/desconocida/primer arg/recv, E0808 'round),
//! D. la prueba diferencial gcc: las derivadas pasan por el backend C
//! y dan los MISMOS bits que el intérprete.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const DERIVADA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/derivada.aba");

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
    out.strip_suffix('\n').unwrap_or(&out).to_string()
}

/// Corpus negativo como literales (patrón m41/m44): archivo temporal por caso.
fn neg(name: &str, src: &str) -> (bool, String) {
    let dir = std::env::temp_dir().join("abada-m45-neg");
    std::fs::create_dir_all(&dir).expect("tmpdir");
    let path = dir.join(format!("{}.aba", name));
    std::fs::write(&path, src).expect("escribir corpus negativo");
    let (ok, out, _) = cli(&[path.to_str().expect("ruta")]);
    (ok, out)
}

// ─── A. verify + formatter canónico ───────────────────────────────────────────

#[test]
fn m45_la_derivada_verifica() {
    let (ok, out, _) = cli(&[DERIVADA]);
    assert!(ok, "derivada.aba debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
    assert!(out.contains("0 diagnóstico(s)"), "{}", out);
    // la superficie completa está presente en el archivo
    let src = std::fs::read_to_string(DERIVADA).expect("derivada.aba");
    for aguja in ["'deriv(", "checked(", "half_even", "gpcm3 = g / cm3"] {
        assert!(src.contains(aguja), "falta la construcción {}", aguja);
    }
}

#[test]
fn m45_el_formatter_es_idempotente() {
    // fmt(derivada) → s1 y fmt(fmt(x)) EXACTAMENTE fmt(x): la construcción
    // nueva f'deriv(p, …) debe sobrevivir la forma canónica intacta.
    let (ok1, s1, err1) = cli(&["--fmt", DERIVADA]);
    assert!(ok1, "fmt falló: {}", err1);
    assert!(s1.contains("'deriv("), "la forma canónica pierde 'deriv: {}", s1);
    let dir = std::env::temp_dir().join(format!("aba_m45_fmt_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("tmpdir");
    let p1 = dir.join("s1.aba");
    let p2 = dir.join("s2.aba");
    std::fs::write(&p1, &s1).expect("s1");
    let (ok2, s2, err2) = cli(&["--fmt", p1.to_str().expect("ruta")]);
    assert!(ok2, "fmt de s1 falló: {}", err2);
    std::fs::write(&p2, &s2).expect("s2");
    assert_eq!(s1, s2, "fmt∘fmt debe ser idempotente");
    // la forma canónica RE-PARSEADA verifica (invariante parse∘fmt∘parse)
    let (ok3, out, _) = cli(&[p1.to_str().expect("ruta")]);
    assert!(ok3, "la forma canónica debía verificar: {}", out);
}

// ─── B. Oráculos exactos del intérprete ───────────────────────────────────────

#[test]
fn m45_oraculos_densidad_la_sensibilidad_que_se_deriva() {
    // ρ(200.0000 g, 50.0000 cm³) = 4.0000 — el punto del oráculo GUM de M37.
    assert_eq!(exec(DERIVADA, "densidad_punto", "[]"), "Ok(4.0000)");
    // ∂ρ/∂m = (1·V − m·0)'div(V·V, 4, half_even) = 50/2500 = 0.0200 —
    // EXACTAMENTE la c_m que fisico.aba escribió A MANO en M37.
    assert_eq!(exec(DERIVADA, "c_m", "[]"), "0.0200");
    // ∂ρ/∂V = (0·V − m·1)'div(V·V, 4, half_even) = −200/2500 = −0.0800.
    assert_eq!(exec(DERIVADA, "c_v", "[]"), "-0.0800");
    // |∂ρ/∂V| = 0.0800 — 'abs sobre la derivada.
    assert_eq!(exec(DERIVADA, "c_v_abs", "[]"), "0.0800");
    // u_ρ = √((0.02·0.15)² + (0.08·0.05)²) = √0.000025 = 0.00500000 —
    // el MISMO 0.0050 de fisico.aba, con sensibilidades DERIVADAS.
    assert_eq!(exec(DERIVADA, "gum_u", "[]"), "0.00500000");
    assert_eq!(exec(DERIVADA, "gum_u4", "[]"), "0.0050");
}

#[test]
fn m45_oraculos_velocidad_otro_cociente_otras_unidades() {
    // v(100.0000 m, 8.0000 s) = 12.5000 m/s.
    assert_eq!(exec(DERIVADA, "vel_punto", "[]"), "Ok(12.5000)");
    // ∂v/∂d = 1/t = 8/64 = 0.1250 s⁻¹ — la unidad SALE del álgebra.
    assert_eq!(exec(DERIVADA, "vel_dd", "[]"), "0.1250");
    // ∂v/∂t = −d/t² = −100/64 = −1.5625 m/s² — el signo exacto.
    assert_eq!(exec(DERIVADA, "vel_dt", "[]"), "-1.5625");
}

#[test]
fn m45_oraculos_recta_la_regla_del_producto_pura() {
    // y = m·x + b en (3.00, 2.0000, 1.00) = 7.000000 m.
    assert_eq!(exec(DERIVADA, "recta_punto", "[]"), "7.000000");
    // ∂y/∂x = m = 2.0000 (la pendiente es adimensional).
    assert_eq!(exec(DERIVADA, "recta_dx", "[]"), "2.0000");
    // ∂y/∂m = x = 3.0000 m.
    assert_eq!(exec(DERIVADA, "recta_dm", "[]"), "3.0000");
    // ∂y/∂b = 1.
    assert_eq!(exec(DERIVADA, "recta_db", "[]"), "1.0000");
}

// ─── C. La familia negativa: el contrato de 'deriv ────────────────────────────

#[test]
fn m45_neg_e0806_cuerpo_no_es_modelo() {
    // Un cuerpo con `let` NO es un modelo derivable: exige un ÚNICO return.
    let (ok, out) = neg(
        "m45_e0806_cuerpo",
        r#"module m45_e0806_cuerpo;
export function modelo (x : Decimal<5, 2>) -> Decimal<5, 2>
is
begin
    let y = x + 2.00;
    return y;
end modelo;
export function d () -> Decimal<5, 2>
is
begin
    return modelo'deriv(x, 1.00);
end d;
"#,
    );
    assert!(!ok, "el cuerpo con let NO es modelo derivable");
    assert!(out.contains("E0806"), "{}", out);
    assert!(out.contains("no es un modelo derivable"), "{}", out);
    assert!(out.contains("-->"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m45_neg_e0807_param_ajeno() {
    let (ok, out) = neg(
        "m45_e0807_ajeno",
        r#"module m45_e0807_ajeno;
export function modelo (x : Decimal<5, 2>, y : Decimal<5, 2>) -> Decimal<5, 2>
is
begin
    return x + y;
end modelo;
export function d () -> Decimal<5, 2>
is
begin
    return modelo'deriv(z, 1.00, 2.00);
end d;
"#,
    );
    assert!(!ok, "z NO es parámetro del modelo");
    assert!(out.contains("E0807"), "{}", out);
    assert!(out.contains("`z` no es parámetro del modelo"), "{}", out);
    assert!(out.contains("-->"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m45_neg_e0807_aridad() {
    // El modelo tiene 2 parámetros y la derivada se evaluó con 1 valor.
    let (ok, out) = neg(
        "m45_e0807_aridad",
        r#"module m45_e0807_aridad;
export function modelo (x : Decimal<5, 2>, y : Decimal<5, 2>) -> Decimal<5, 2>
is
begin
    return x + y;
end modelo;
export function d () -> Decimal<5, 2>
is
begin
    return modelo'deriv(x, 1.00);
end d;
"#,
    );
    assert!(!ok, "la aridad NO coincide");
    assert!(out.contains("E0807"), "{}", out);
    assert!(out.contains("aridad: el modelo tiene 2 parámetro(s)"), "{}", out);
    assert!(out.contains("-->"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m45_neg_e0808_operacion_no_derivable() {
    // 'round en el modelo: el álgebra v1 no la deriva → E0808 con la op.
    let (ok, out) = neg(
        "m45_e0808_op",
        r#"module m45_e0808_op;
export function modelo (x : Decimal<5, 2>) -> Decimal<5, 2>
is
begin
    return x'round(2, half_even);
end modelo;
export function d () -> Decimal<5, 2>
is
begin
    return modelo'deriv(x, 1.00);
end d;
"#,
    );
    assert!(!ok, "'round NO es derivable simbólicamente");
    assert!(out.contains("E0808"), "{}", out);
    assert!(out.contains("'round no es derivable simbólicamente"), "{}", out);
    assert!(out.contains("-->"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m45_neg_e0807_funcion_desconocida() {
    let (ok, out) = neg(
        "m45_e0807_fantasma",
        r#"module m45_e0807_fantasma;
export function d () -> Decimal<5, 2>
is
begin
    return fantasma'deriv(x, 1.00);
end d;
"#,
    );
    assert!(!ok, "fantasma NO existe en el módulo");
    assert!(out.contains("E0807"), "{}", out);
    assert!(out.contains("función local desconocida: fantasma"), "{}", out);
    assert!(out.contains("-->"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m45_neg_e0807_primer_arg_no_es_nombre() {
    let (ok, out) = neg(
        "m45_e0807_primer",
        r#"module m45_e0807_primer;
export function modelo (x : Decimal<5, 2>) -> Decimal<5, 2>
is
begin
    return x + 2.00;
end modelo;
export function d () -> Decimal<5, 2>
is
begin
    return modelo'deriv(1.00, 1.00);
end d;
"#,
    );
    assert!(!ok, "el PRIMER argumento es el nombre del parámetro");
    assert!(out.contains("E0807"), "{}", out);
    assert!(out.contains("PRIMER argumento"), "{}", out);
    assert!(out.contains("-->"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m45_neg_e0807_recv_no_es_nombre() {
    // 'deriv aplica al NOMBRE de una función local, no a una expresión.
    let (ok, out) = neg(
        "m45_e0807_recv",
        r#"module m45_e0807_recv;
export function d (x : Decimal<5, 2>) -> Decimal<5, 2>
is
begin
    return (x + 1.00)'deriv(x, 1.00);
end d;
"#,
    );
    assert!(!ok, "'deriv NO aplica a una expresión");
    assert!(out.contains("E0807"), "{}", out);
    assert!(out.contains("función local por nombre"), "{}", out);
    assert!(out.contains("-->"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

// ─── D. La prueba diferencial: las derivadas atraviesan el backend C ──────────

#[test]
fn m45_diferencial_rust_c_bit_a_bit() {
    // --emit-c → cc (-lm) → correr: cada derivada debe dar la MISMA mantisa
    // (a la escala del tipo) que el intérprete — lower_deriv y el backend
    // comparten el motor abada-lang::deriv, UNA sola semántica.
    let dir = std::env::temp_dir().join(format!("aba_m45_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let (ok_emit, _so, se) = cli(&["--emit-c", DERIVADA, dir.to_str().expect("ruta")]);
    assert!(ok_emit, "emit-c falló: {}", se);
    let mut driver = String::from("#include <stdio.h>\n#include \"derivada.h\"\nint main(void) {\n");
    // (fn, esperado como mantisa a la escala del retorno — 4 dígitos salvo gum)
    for (name, esperado) in [
        ("c_m", "200"),        // 0.0200 a escala 4
        ("c_v", "-800"),       // −0.0800
        ("c_v_abs", "800"),    // 0.0800
        ("gum_u4", "50"),      // 0.0050
        ("vel_dd", "1250"),    // 0.1250
        ("vel_dt", "-15625"),  // −1.5625
        ("recta_dx", "20000"), // 2.0000
        ("recta_dm", "30000"), // 3.0000
        ("recta_db", "10000"), // 1.0000
    ] {
        driver.push_str(&format!(
            "    printf(\"###{} %lld\\n\", (long long)abada_derivada_{}());\n",
            name, name
        ));
        let _ = esperado;
    }
    driver.push_str("    return 0;\n}\n");
    std::fs::write(dir.join("main.c"), driver).expect("driver");
    let bpath = dir.join("prog");
    let comp = Command::new("cc")
        .arg(dir.join("derivada.c"))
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
        "el C de derivada debe compilar y enlazar (-lm): {}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let run = Command::new(&bpath).output().expect("correr el C");
    let c_out = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    for (name, esperado) in [
        ("c_m", "200"),
        ("c_v", "-800"),
        ("c_v_abs", "800"),
        ("gum_u4", "50"),
        ("vel_dd", "1250"),
        ("vel_dt", "-15625"),
        ("recta_dx", "20000"),
        ("recta_dm", "30000"),
        ("recta_db", "10000"),
    ] {
        let marca = format!("###{} ", name);
        let seg = c_out
            .split(&marca)
            .nth(1)
            .unwrap_or_else(|| panic!("el C no imprimió la marca {}", name));
        let got = seg.split('\n').next().unwrap_or("").trim();
        assert_eq!(got, esperado, "el C dice OTRA mantisa que el intérprete en {}", name);
    }
}
