//! Batería M40: LA FRONTERA ÚNICA Exact↔Approx (§4 del destilado de Lean).
//!
//! El físico NECESITA transcendentes y la honestidad exige que el cruce
//! sea explícito y único. La frontera tiene dos puertas y una regla:
//!   * approx(e) — Exact → Approx64 (la unidad CRUZA intacta)
//!   * exact_checked<P, F>(e) — Approx → Result<Decimal<P, F>>: finito y
//!     que quepa, con UN redondeo half_even; NaN/∞ o desborde es
//!     Err(E0702), nunca un número inventado
//!   * mezcla implícita → E0701 (los universos no se mezclan solos)
//!
//! Oráculos EXTERNOS (IEEE-754 determinista, replicados en python):
//!   * π = atan2(±0, −1) → 3.14159265359 (<12,11>)
//!   * sin(π/6) = 0.49999999999999994 → 0.500000000 (la transcendencia
//!     redondeada a la verdad exacta)
//!   * péndulo T = 2π√(L/g), L = 1 m, g = 9.8 m/s² → 2.007089923 [s] con
//!     unidades VERIFICADAS a través del puente ([m]/[m/s²] = [s²] → √)
//!   * hypot(3,4) = 5 y ln(4)/ln(2) = 2 — identidades EXACTAS en f64
//!   * sqrt(2) → 1.414213562 · e = exp(1) → 2.718281828
//!   * sqrt(9.000000[m²]) = 3.000000[m] — las unidades cruzan
//!
//! La prueba diferencial corre el C EMITIDO (gcc, -lm) y compara la
//! mantisa contra el intérprete BIT A BIT — el espejo aba_exact_checked
//! es aritmética pura y las transcendentes son la MISMA libm del sistema.
//!
//! Frentes: A. el workbench verifica, B. oráculos por CLI, C. los
//! negativos E0702/E0701/E9990, D. la prueba diferencial gcc.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const PUENTE: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/puente.aba");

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

/// "Ok(3.14159265359)" → mantisa a la escala dada (los oráculos del
/// puente son todos positivos y con punto decimal).
fn mantissa(out: &str, scale: u32) -> i128 {
    let v = out.trim().trim_start_matches("Ok(").trim_end_matches(')');
    let (int, frac) = match v.split_once('.') {
        Some((i, f)) => (i, f),
        None => (v, ""),
    };
    let mut m: i128 = int.parse().expect("parte entera");
    m *= 10i128.pow(scale);
    let mut f = frac.to_string();
    while f.len() < scale as usize {
        f.push('0');
    }
    m += f.parse::<i128>().expect("fracción");
    m
}

fn dir_de(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("m40-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tmp");
    dir
}

// ─── A. El workbench verifica ────────────────────────────────────────────────

#[test]
fn m40_puente_verifica_con_el_checker() {
    let (ok, out, _) = cli(&[PUENTE]);
    assert!(ok, "puente.aba debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
    assert!(out.contains("0 diagnóstico(s)"), "{}", out);
}

// ─── B. Oráculos exactos por CLI ─────────────────────────────────────────────

#[test]
fn m40_pi_por_atan2() {
    // atan2(±0, −1) = π exactamente redondeado (el truco clásico IEEE):
    // f64 π = 3.141592653589793 → <12,11> → 3.14159265359
    assert_eq!(exec(PUENTE, "pi12", ""), "Ok(3.14159265359)");
}

#[test]
fn m40_sin_pi_sextos_la_trascendencia_redondeada_a_la_verdad() {
    // sin(π/6) = 0.49999999999999994 en f64 → el redondeo declarado
    // half_even a escala 9 la lleva a la verdad exacta 0.500000000
    assert_eq!(exec(PUENTE, "sin_pi_sextos", ""), "Ok(0.500000000)");
}

#[test]
fn m40_pendulo_con_unidades_a_traves_del_puente() {
    // T = 2π√(L/g): [m]/[m/s²] = [s²] → √ → [s] — el checker lleva la
    // unidad EN el flotante y exact_checked la devuelve. L = 1 m,
    // g = 9.8 m/s² → T = 2.007089923 s (python IEEE)
    assert_eq!(exec(PUENTE, "pendulo_lab", ""), "Ok(2.007089923)");
}

#[test]
fn m40_pitagoras_del_puente() {
    // hypot(3,4) = 5.0 EXACTO en f64 (sin redondeo: el valor cabe)
    assert_eq!(exec(PUENTE, "pitagoras", ""), "Ok(5.000000000)");
}

#[test]
fn m40_identidad_de_logaritmos() {
    // ln(4)/ln(2) = 2.0 EXACTO en f64 — la identidad sobrevive al puente
    assert_eq!(exec(PUENTE, "log_identidad", ""), "Ok(2.000000000)");
}

#[test]
fn m40_irracionales_del_fisico() {
    // sqrt(2) → 1.414213562 · e = exp(1) → 2.718281828 (redondeo declarado)
    assert_eq!(exec(PUENTE, "raiz_de_dos", ""), "Ok(1.414213562)");
    assert_eq!(exec(PUENTE, "numero_e", ""), "Ok(2.718281828)");
}

#[test]
fn m40_las_unidades_cruzan_el_puente() {
    // sqrt(9.000000[m²]) = 3.000000[m] — la raíz de exponentes pares
    // corta la unidad por la mitad EN EL FLOTANTE
    assert_eq!(exec(PUENTE, "lado_del_cuadrado", ""), "Ok(3.000000)");
}

// ─── C. Los negativos: la regla de la frontera ───────────────────────────────

#[test]
fn m40_e0702_nan_es_err_honesto() {
    // ln(-1) = NaN → exact_checked lo convierte en Err(E0702), nunca un
    // número inventado
    let dir = dir_de("e702");
    let src = "module t;\nexport function p () -> Result<Decimal<10, 9>> is\nbegin\n    return exact_checked<10, 9>(ln(-1.0f64));\nend p;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    assert_eq!(exec(path.to_str().expect("ruta"), "p", ""), "Err(E0702)");
}

#[test]
fn m40_e0701_mezcla_implicita() {
    // Exact + Approx en la misma expresión: E0701 con la ayuda apuntando
    // a approx()/exact_checked (la frontera es ÚNICA)
    let dir = dir_de("e701");
    let src = "module t;\nexport function p () -> Decimal<4, 1> is\nbegin\n    return 1.0 + 0.5f64;\nend p;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    let (ok, out, _) = cli(&[path.to_str().expect("ruta")]);
    assert!(!ok, "la mezcla implícita debía fallar: {}", out);
    assert!(out.contains("E0701"), "{}", out);
    assert!(out.contains("approx(e) o exact_checked"), "la ayuda apunta a las dos puertas: {}", out);
}

#[test]
fn m40_e9990_trascendente_sobre_exact() {
    // sqrt sobre Exact sin approx: E9990 con la ayuda R4 (el Exact no
    // tiene transcendentes — atraviesa approx() explícito)
    let dir = dir_de("r4");
    let src = "module t;\nexport function p () -> Decimal<4, 2> is\nbegin\n    return sqrt(4.0);\nend p;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    let (ok, out, _) = cli(&[path.to_str().expect("ruta")]);
    assert!(!ok, "sqrt sobre Exact debía fallar: {}", out);
    assert!(out.contains("E9990"), "{}", out);
    assert!(out.contains("approx()"), "la ayuda apunta a approx: {}", out);
}

#[test]
fn m40_e9990_exact_checked_sobre_exact() {
    // exact_checked sobre Exact: "ya es exacto" — la puerta solo abre
    // de Approx hacia Exact
    let dir = dir_de("ec");
    let src = "module t;\nexport function p () -> Result<Decimal<4, 1>> is\nbegin\n    return exact_checked<4, 1>(2.5);\nend p;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    let (ok, out, _) = cli(&[path.to_str().expect("ruta")]);
    assert!(!ok, "exact_checked sobre Exact debía fallar: {}", out);
    assert!(out.contains("E9990"), "{}", out);
    assert!(out.contains("ya es exacto"), "{}", out);
}

// ─── D. La prueba diferencial: Rust vs C bit a bit ───────────────────────────

#[test]
fn m40_puente_diferencial_rust_c_bit_a_bit() {
    // --emit-c → gcc (-lm) → correr → la mantisa del C es IDÉNTICA a la
    // del intérprete para las 8 funciones del puente (el espejo
    // aba_exact_checked es aritmética pura; las transcendentes son la
    // MISMA libm del sistema en ambos backends)
    let dir = std::env::temp_dir().join(format!("aba_m40_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let (ok_emit, _so, se) = cli(&["--emit-c", PUENTE, dir.to_str().expect("ruta")]);
    assert!(ok_emit, "emit-c falló: {}", se);
    std::fs::write(
        dir.join("main.c"),
        r#"#include <stdio.h>
#include "puente.h"
static void imp(const char *tag, const aba_res *r) {
    printf("%s=%d:%d:%lld\n", tag, r->ok, r->err, (long long)r->m);
}
int main(void) {
    aba_res a = abada_puente_pi12();               imp("pi", &a);
    aba_res b = abada_puente_sin_pi_sextos();      imp("sin", &b);
    aba_res c = abada_puente_pendulo_lab();        imp("pen", &c);
    aba_res d = abada_puente_pitagoras();          imp("pit", &d);
    aba_res e = abada_puente_log_identidad();      imp("log", &e);
    aba_res f = abada_puente_raiz_de_dos();        imp("r2", &f);
    aba_res g = abada_puente_numero_e();           imp("e", &g);
    aba_res h = abada_puente_lado_del_cuadrado();  imp("lado", &h);
    return 0;
}
"#,
    )
    .expect("driver");
    let bpath = dir.join("prog");
    let comp = Command::new("cc")
        .arg(dir.join("puente.c"))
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
        "el C del puente debe compilar y enlazar (-lm): {}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let run = Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success(), "sin aborts: {}", String::from_utf8_lossy(&run.stderr));
    let c_out = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");

    // (tag, función, escala) — la mantisa C debe ser IDÉNTICA a la del
    // intérprete para cada una
    for (tag, fun, scale) in [
        ("pi", "pi12", 11u32),
        ("sin", "sin_pi_sextos", 9),
        ("pen", "pendulo_lab", 9),
        ("pit", "pitagoras", 9),
        ("log", "log_identidad", 9),
        ("r2", "raiz_de_dos", 9),
        ("e", "numero_e", 9),
        ("lado", "lado_del_cuadrado", 6),
    ] {
        let line = c_out
            .lines()
            .find(|l| l.starts_with(&format!("{}=", tag)))
            .unwrap_or_else(|| panic!("el C no imprimió {}", tag));
        let parts: Vec<&str> = line.split(':').collect();
        assert_eq!(parts[0], &format!("{}=1", tag), "{}: ok en C", tag);
        assert_eq!(parts[1], "0", "{}: sin error en C", tag);
        let m_c: i128 = parts[2].parse().expect("mantisa C");
        let m_r = mantissa(&exec(PUENTE, fun, ""), scale);
        assert_eq!(m_c, m_r, "{}: Rust y C bit a bit", tag);
    }
}
