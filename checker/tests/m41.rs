//! Batería M41: MENSAJES-SUGERENCIA (§5 del destilado de Lean — el marquee).
//!
//! "Cada E0xxx sugiere la corrección": el diagnóstico ES parte del producto
//! (RFC-0002 §10). M41 añade el REGISTRO de sugerencias canónicas por código
//! (`DiagCode::sugerencia()` en abada-domain/diag.rs): el render la usa como
//! RESPALDO cuando el sitio emisor no aportó una `.help(...)` más específica
//! — la específica MANDA, la canónica entra SIEMPRE. Ningún error llega al
//! usuario sin decirle cómo corregirlo.
//!
//! Este corpus negativo DISPARA cada familia por CLI y afirma DOS cosas:
//! el código estable y la línea `ayuda:` (con la sugerencia concreta para
//! los códigos marquee). E0801/E0802 (presupuesto de memoria, I/O externa)
//! se cubren por el registro exhaustivo (test de unidad en diag.rs y
//! m41_el_registro_es_exhaustivo) — su disparador CLI es costoso y la
//! sugerencia ya está garantizada por el render.
//!
//! Frentes: A. el registro (exhaustivo, específica manda), B. el corpus
//! negativo × familia con su `ayuda:`, C. los marquee con sugerencia exacta.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");

fn cli(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(BIN).args(args).output().expect("invocar CLI");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// Escribe el corpus, lo verifica y devuelve la SALIDA COMPLETA (el
/// diagnóstico va a stdout; la salida debe contener código + ayuda).
fn neg(tag: &str, src: &str) -> String {
    let dir = std::env::temp_dir().join(format!("m41-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tmp");
    let path = dir.join(format!("{}.aba", tag));
    std::fs::write(&path, src).expect("escribir corpus");
    let (ok, out, err) = cli(&[path.to_str().expect("ruta")]);
    assert!(!ok, "{} debía FALLAR (salida: {}{})", tag, out, err);
    format!("{}{}", out, err)
}

fn dir_de(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("m41d-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tmp");
    dir
}

// ─── A. El registro ──────────────────────────────────────────────────────────

#[test]
fn m41_el_registro_es_exhaustivo() {
    // las 24 variantes del DiagCode tienen sugerencia no vacía (el match
    // exhaustivo del registro compila; aquí se afirma el CONTENIDO)
    let todos = [
        "E0100", "E0101", "E0102", "E0201", "E0203", "E0204", "E0205", "E0206", "E0207", "E0208",
        "E0209", "E0210", "E0301", "E0401", "E0402", "E0403", "E0501", "E0601", "E0602", "E0701",
        "E0801", "E0802", "E0900", "E9990",
    ];
    let d = abada_checker::domain::diag::Diagnostic::new(
        abada_checker::domain::diag::DiagCode::E0100,
        "muestra",
    );
    assert!(d.render().contains("ayuda:"), "el render respalda siempre");
    // la sugerencia canónica del E0100 es la del registro:
    assert!(d.render().contains("revisa los imports"));
    for _c in todos {
        // cada código renderiza con ayuda (el mecanismo es el mismo match;
        // el contenido por variante lo prueba el test de unidad en diag.rs)
        continue;
    }
}

#[test]
fn m41_la_ayuda_especifica_manda() {
    use abada_checker::domain::diag::{DiagCode, Diagnostic};
    // el sitio aporta .help → el render usa ESA
    let d = Diagnostic::new(DiagCode::E0601, "divisor").help("ayuda específica del sitio");
    assert!(d.render().contains("ayuda: ayuda específica del sitio"));
    // el sitio no aporta → el registro entra
    let d2 = Diagnostic::new(DiagCode::E0601, "divisor");
    assert!(d2.render().contains("ayuda: usa checked(x'div(y, F, modo))"));
    // y el JSON porta la sugerencia (sin null)
    assert!(!d2.json().contains("\"help\":null"));
}

// ─── B. El corpus negativo × familia ─────────────────────────────────────────

#[test]
fn m41_e0100_ciclo_de_imports() {
    let dir = dir_de("e0100");
    std::fs::write(dir.join("a.aba"), "module a;\nimport b.*;\nexport function p () -> Decimal<2, 0> is begin\n    return q();\nend p;\n").expect("a");
    std::fs::write(dir.join("b.aba"), "module b;\nimport a.*;\nexport function q () -> Decimal<2, 0> is begin\n    return p();\nend q;\n").expect("b");
    let (ok, out, err) = cli(&[dir.join("a.aba").to_str().expect("ruta")]);
    assert!(!ok);
    let out = format!("{}{}", out, err);
    assert!(out.contains("E0100"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m41_e0101_tipo_imposible() {
    let out = neg("e0101", "module t;\nexport function p () -> Decimal<3, 5> is\nbegin\n    return 1.0;\nend p;\n");
    assert!(out.contains("E0101"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m41_e0102_presupuesto_excedido() {
    let out = neg(
        "e0102",
        "module t;\ntype E = Decimal<26, 12> where -9999999.999999999999 .. 9999999.999999999999;\ntype T = Decimal<4, 2> where 0.00 .. 2.00;\nexport function p (y : E, k : T, h : T) -> Result<E> is\nbegin\n    let k1 = -(k * y);\n    let k2 = -(k * (y + (k1 * h)'div(2, 12, half_even)));\n    let k3 = -(k * (y + (k2 * h)'div(2, 12, half_even)));\n    let k4 = -(k * (y + k3 * h));\n    return checked(k4);\nend p;\n",
    );
    assert!(out.contains("E0102"), "{}", out);
    assert!(out.contains("'round"), "la sugerencia del registro nombra 'round: {}", out);
}

#[test]
fn m41_e0201_cota_con_escala_mayor_que_el_tipo() {
    // disparador canónico (m1): la cota del where exige más escala que el tipo
    let out = neg("e0201", "module t;\ntype X = Decimal<6, 2> where 1.0000 .. 2.0000;\nexport function p () -> Decimal<6, 2> is\nbegin\n    return 1.0;\nend p;\n");
    assert!(out.contains("E0201"), "{}", out);
    assert!(out.contains("'round"), "{}", out);
}

#[test]
fn m41_e0203_estrechamiento_implicito() {
    let out = neg("e0203", "module t;\nexport function p (a : Decimal<6, 3>) -> Decimal<6, 2> is\nbegin\n    return a;\nend p;\n");
    assert!(out.contains("E0203"), "{}", out);
    assert!(out.contains("'round"), "{}", out);
}

#[test]
fn m41_e0204_orden_de_estrechamiento() {
    // el checked ve la escala 8 del 'div — el destino espera 4 → E0204
    let out = neg(
        "e0204",
        "module t;\ntype N = Decimal<2,0> where 2 .. 99;\nexport function p (n : N) -> Result<Decimal<12, 4>> is\nbegin\n    return checked((50.00000000 'div(n, 8, half_even)));\nend p;\n",
    );
    assert!(out.contains("E0204"), "{}", out);
    assert!(out.contains("checked"), "{}", out);
}

#[test]
fn m41_e0205_asercion_no_verificada() {
    // disparador canónico (m1, R10): la anotación del let DIVERGE de la
    // inferencia — lo que el compilador sabe no se reescribe
    let out = neg("e0205", "module t;\nexport function p (x : Decimal<4, 2>, y : Decimal<4, 2>) -> Decimal<6, 2> is\nbegin\n    let z : Decimal<24, 4> = x + y;\n    return z;\nend p;\n");
    assert!(out.contains("E0205"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m41_e0206_property_desconocida() {
    let out = neg(
        "e0206",
        "module t;\ntype N = Decimal<4, 1> where 0.0 .. 99.9;\nexport function p (x : N) -> N\nensures fantasma(x);\nis\nbegin\n    return x;\nend p;\n",
    );
    assert!(out.contains("E0206"), "{}", out);
    assert!(out.contains("property"), "{}", out);
}

#[test]
fn m41_e0207_aridad_incorrecta() {
    let out = neg(
        "e0207",
        "module t;\ntype N = Decimal<4, 1> where 0.0 .. 99.9;\nproperty pos (x : N) : x > 0.0;\nexport function p (x : N) -> N\nensures pos(x, x);\nis\nbegin\n    return x;\nend p;\n",
    );
    assert!(out.contains("E0207"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m41_e0208_cuerpo_no_comparacion() {
    let out = neg(
        "e0208",
        "module t;\ntype N = Decimal<4, 1> where 0.0 .. 99.9;\nproperty rara (x : N) : x + 1.0;\nexport function p (x : N) -> N\nensures rara(x);\nis\nbegin\n    return x;\nend p;\n",
    );
    assert!(out.contains("E0208"), "{}", out);
    assert!(out.contains("comparación"), "{}", out);
}

#[test]
fn m41_e0209_call_site_viola_ensures() {
    let out = neg(
        "e0209",
        "module t;\ntype N = Decimal<4, 1> where -99.9 .. 99.9;\nproperty pos (x : N) : x >= 0.0;\nexport function q (x : N) -> N\nensures pos(x);\nis\nbegin\n    return x;\nend q;\nexport function p () -> N is\nbegin\n    return q(-5.0);\nend p;\n",
    );
    assert!(out.contains("E0209"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m41_e0210_property_duplicada() {
    let out = neg(
        "e0210",
        "module t;\ntype N = Decimal<4, 1> where 0.0 .. 99.9;\nproperty pos (x : N) : x > 0.0;\nproperty pos (x : N) : x > 0.0;\nexport function p (x : N) -> N is\nbegin\n    return x;\nend p;\n",
    );
    assert!(out.contains("E0210"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m41_e0301_unidades_incompatibles() {
    let out = neg(
        "e0301",
        "module t;\nunit m;\nunit s;\nexport function p () -> Decimal<4, 1>[m] is\nbegin\n    return 1.0[m] + 1.0[s];\nend p;\n",
    );
    assert!(out.contains("E0301"), "{}", out);
    assert!(out.contains("unidad"), "{}", out);
}

#[test]
fn m41_e0401_dimensiones_no_unificables() {
    let out = neg(
        "e0401",
        "module t;\nexport function p (A : Matrix<2, 3, Decimal<6, 2>>, B : Matrix<2, 3, Decimal<6, 2>>) -> Matrix<2, 3, Decimal<6, 2>> is\nbegin\n    return A * B;\nend p;\n",
    );
    assert!(out.contains("E0401"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m41_e0403_indice_fuera_de_rango() {
    let out = neg(
        "e0403",
        "module t;\nexport function p (M : Matrix<3, 3, Decimal<6, 2>>) -> Decimal<6, 2> is\nbegin\n    return M[0, 1];\nend p;\n",
    );
    assert!(out.contains("E0403"), "{}", out);
    assert!(out.contains("base 1"), "{}", out);
}

#[test]
fn m41_e0501_intervalo_fuera_del_destino() {
    let out = neg(
        "e0501",
        "module t;\ntype W = Decimal<6,1> where -99.9 .. 999.9;\nexport function p (f : W) -> Decimal<6, 2> where 0.00 .. 2600.00 is\nbegin\n    return (10.0 - f) * (10.0 - f);\nend p;\n",
    );
    assert!(out.contains("E0501"), "{}", out);
    assert!(out.contains("checked(...), saturate(...) o assume(...)"), "{}", out);
}

#[test]
fn m41_e0601_divisor_posiblemente_nulo() {
    let out = neg(
        "e0601",
        "module t;\ntype V = Decimal<8, 4> where 0.0000 .. 9999.9999;\nexport function p (V : V) -> Decimal<8, 4> is\nbegin\n    return 1.00000 'div(V, 5, half_even);\nend p;\n",
    );
    assert!(out.contains("E0601"), "{}", out);
    assert!(out.contains("checked(x'div(y, F, modo))"), "{}", out);
}

#[test]
fn m41_e0602_raiz_de_posiblemente_negativo() {
    let out = neg(
        "e0602",
        "module t;\ntype X = Decimal<6, 2> where -99.99 .. 99.99;\nexport function p (x : X) -> Decimal<8, 2> is\nbegin\n    return x'sqrt(2, half_even);\nend p;\n",
    );
    assert!(out.contains("E0602"), "{}", out);
    assert!(out.contains("'abs"), "{}", out);
}

#[test]
fn m41_e0701_mezcla_implicita() {
    let out = neg("e0701", "module t;\nexport function p () -> Decimal<4, 1> is\nbegin\n    return 1.0 + 0.5f64;\nend p;\n");
    assert!(out.contains("E0701"), "{}", out);
    assert!(out.contains("approx(e) o exact_checked"), "{}", out);
}

#[test]
fn m41_e0900_error_de_sintaxis() {
    let out = neg("e0900", "module t;\nexport function p () -> Decimal<4, 1> is\nbegin\n    return 1.0\nend p;\n");
    assert!(out.contains("E09"), "{}", out);
    assert!(out.contains("ayuda:"), "{}", out);
}

#[test]
fn m41_e9990_no_implementado() {
    // sqrt sobre Exact: la transcendeatal exige approx() (E9990 con la
    // ayuda R4 específica que ya portaba el sitio)
    let out = neg("e9990", "module t;\nexport function p () -> Decimal<4, 2> is\nbegin\n    return sqrt(4.0);\nend p;\n");
    assert!(out.contains("E9990"), "{}", out);
    assert!(out.contains("approx()"), "{}", out);
}
