//! Batería M55: LA DECISIÓN UTF-8 — EL BYTE INDIVISIBLE PARA SIEMPRE.
//!
//! M55 no añade features: CONGELA la identidad. La decisión (CAMINO
//! 1.0, la tabla v0.9): `Char` NO se vuelve grafema — el byte queda
//! LOCKEADO para siempre y la decisión se documenta como frontera.
//! Esta batería certifica los INVARIANTES del freeze (si uno falla,
//! la identidad se rompió):
//!
//!   * largo(s) dice BYTES y nunca miente: á = 2, € = 3, 日 = 3,
//!     … = 3, "Ábada" = 6 (el renombre M51 re-verificado como contrato)
//!   * byte(s, i) entrega el byte crudo de la codificación UTF-8 REAL:
//!     á = 195,161 · € empieza en 226 · 日 termina en 165
//!   * Char cubre el byte COMPLETO 0..255: char(128) = 128,
//!     char(255) = 255, char(0) = 0 (NUL existe como byte-valor; el
//!     render de cadena termina donde C terminaría)
//!   * el literal `#a` es ASCII-only POR DECISIÓN: `#á` es E0900 (los
//!     literales se leen, los bytes se computan)
//!   * el set de escapes es CERRADO: `\x` es "escape desconocido"
//!     (añadir escapes es un cambio breaking que exige RFC)
//!   * el orden es strcmp espejo, NO alfabético: "z" < "á", "€" < "日"
//!   * texto() compone bytes verbatim: texto("Á", "bada") = 6 bytes
//!   * char(256) es E0903: fuera del byte no hay nada que inventar
//!   * LA DECISIÓN ESTÁ ESCRITA: RFC-0002 §3.10 (v0.3.51) es el
//!     contrato del freeze y la suite lo vigila
//!   * LOS 32 CLIENTES VERIFICAN: el humo completo queda hard-lockeado
//!     en la suite (ejecutable en el CI de los 3 OS)
//!
//! Cinco razones del freeze (RFC-0002 §3.10): la identidad (el byte
//! indivisible NO cambia jamás), cero dependencias (las tablas de
//! grafemas son enormes y MÓVILES — matarían el determinismo), el
//! espejo C exacto (strlen/strcmp son bytes), la honestidad (largo
//! dice bytes, la segmentación de grafemas no está bien definida) y
//! que UTF-8 YA FUNCIONA: la segmentación pertenece a una librería
//! del usuario, jamás al núcleo ni a la ROM.
//!
//! Frentes: A. el workbench + los invariantes, B. los negativos del
//! freeze, C. la decisión escrita + los 32 clientes.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const UTF8: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/utf8.aba");
const RFC: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../docs/rfc/RFC-0002-reglas-de-tipado-y-semantica.md"
);
const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");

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
    let dir = std::env::temp_dir().join(format!("m55-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tmp");
    dir
}

// ─── A. El workbench + los invariantes del freeze ────────────────────────────

#[test]
fn m55_utf8_aba_verifica() {
    let (ok, out, _) = cli(&[UTF8]);
    assert!(ok, "utf8.aba debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
    assert!(out.contains("0 diagnóstico(s)"), "{}", out);
}

#[test]
fn m55_el_nombre_seis_bytes() {
    // El renombre M51 re-verificado como INVARIANTE: «Ábada» = 6 bytes
    // (195 129 98 97 100 97) — ni un byte más, ni uno menos.
    let out = exec(UTF8, "el_nombre", "[]");
    assert!(
        out.contains("largo(\"Ábada\") = 6 bytes (195 129 98 97 100 97)"),
        "{}",
        out
    );
    assert!(out.ends_with("6"), "{}", out);
}

#[test]
fn m55_los_largos_nunca_mienten() {
    // La tabla honesta multibyte: el idioma dice BYTES, jamás letras.
    let out = exec(UTF8, "los_largos", "[]");
    assert!(out.contains("á = 2 · € = 3 · 日 = 3 · … = 3"), "{}", out);
    // retorno PLANO (no Result): el valor sale desnudo — el valor de
    // la función es 2, sin envoltorio.
    assert!(out.ends_with("2"), "{}", out);
}

#[test]
fn m55_bytes_crudos_utf8() {
    // byte(s, i) entrega la codificación UTF-8 REAL: el idioma no
    // interpreta, entrega bytes — 195/161 es la codificación de á.
    let out = exec(UTF8, "los_bytes_crudos", "[]");
    assert!(
        out.contains("byte(á,1) = 195 · byte(á,2) = 161"),
        "{}",
        out
    );
    assert!(
        out.contains("byte(€,1) = 226 · byte(日,3) = 165"),
        "{}",
        out
    );
    assert!(out.ends_with("161"), "{}", out);
}

#[test]
fn m55_char_cubre_el_byte_completo() {
    // char(128), char(255) y char(0) son BYTES legítimos (no codepoints):
    // el dominio de Char es 0..255 COMPLETO, el literal es ASCII-only
    // POR DECISIÓN — los literales se leen, los bytes se computan.
    let out = exec(UTF8, "el_byte_no_es_ascii", "[]");
    assert!(
        out.contains("codigo(char(128)) = 128"),
        "{}",
        out
    );
    assert!(out.contains("codigo(char(255)) = 255"), "{}", out);
    assert!(out.contains("codigo(char(0)) = 0"), "{}", out);
    assert!(out.ends_with("128"), "{}", out);
}

#[test]
fn m55_orden_strcmp_no_alfabetico() {
    // El diccionario del byte: "z" (122) < "á" (195..) — el strcmp de C
    // es el ESPEJO exacto y la verdad sobre los bytes, no sobre letras.
    let out = exec(UTF8, "el_orden_es_strcmp", "[]");
    assert!(out.contains("\"z\" < \"á\" → true (122 < 195..)"), "{}", out);
    assert!(out.contains("\"€\" < \"日\" → true (226.. < 230..)"), "{}", out);
    assert!(out.ends_with("1"), "{}", out);
}

#[test]
fn m55_composicion_verbatim() {
    // texto() compone bytes: texto("Á", "bada") = 6 bytes — la honestidad
    // del renombre sale TAMBIÉN de la composición, no solo del literal.
    let out = exec(UTF8, "la_composicion", "[]");
    assert!(out.contains("= 6 bytes — composición verbatim"), "{}", out);
    assert!(out.ends_with("6"), "{}", out);
}

// ─── B. Los negativos del freeze ─────────────────────────────────────────────

#[test]
fn m55_literal_char_ascii_para_siempre() {
    // `#á` es E0900 (lexer): `#á` son DOS bytes UTF-8 y el byte es
    // INDIVISIBLE — el literal de carácter es ASCII-only para siempre.
    let dir = dir_de("num");
    let path = dir.join("num.aba");
    std::fs::write(
        &path,
        "module num;\nexport function mal () -> Char is\nbegin\n    return #á;\nend mal;\n",
    )
    .expect("num");
    let (ok, out, err) = cli(&[path.to_str().expect("ruta")]);
    assert!(!ok, "#á debía ser rechazado: {}{}", out, err);
    let todo = format!("{}{}", out, err);
    assert!(todo.contains("E0900"), "{}{}", out, err);
}

#[test]
fn m55_escape_set_cerrado() {
    // El set de escapes es CERRADO ({\" \\ \n \t}): `\x` es "escape
    // desconocido" — añadir escapes (como \u) es un cambio BREAKING que
    // exige RFC de compatibilidad post-1.0.
    let dir = dir_de("esc");
    let path = dir.join("esc.aba");
    std::fs::write(
        &path,
        "module esc;\nexport function mal () -> Decimal<3, 0> is\nbegin\n    return largo(\"a\\xb\");\nend mal;\n",
    )
    .expect("esc");
    let (ok, out, err) = cli(&[path.to_str().expect("ruta")]);
    assert!(!ok, "\\x debía ser rechazado: {}{}", out, err);
    let todo = format!("{}{}", out, err);
    assert!(todo.contains("escape desconocido"), "{}{}", out, err);
}

#[test]
fn m55_char_fuera_del_byte_e0903() {
    // char(256) → E0903 ESTÁTICO: el propagador muestra el intervalo del
    // literal (256..256) y la frontera del byte — fuera de 0..255 NO hay
    // nada que inventar, y el checker lo rechaza ANTES de correr.
    let dir = dir_de("c256");
    let path = dir.join("c256.aba");
    std::fs::write(
        &path,
        "module c256;\nexport function fuera () -> Result<Decimal<3, 0>> is\nbegin\n    return codigo(char(256));\nend fuera;\n",
    )
    .expect("c256");
    let (ok, out, err) = cli(&["--exec", path.to_str().expect("ruta"), "fuera", "[]"]);
    assert!(!ok, "char(256) debía ser rechazado ESTÁTICAMENTE: {}{}", out, err);
    let todo = format!("{}{}", out, err);
    assert!(todo.contains("E0903"), "{}{}", out, err);
    assert!(
        todo.contains("el byte exacto es 0..255"),
        "{}{}",
        out,
        err
    );
}

#[test]
fn m55_nul_existe_como_byte_valor() {
    // El borde honesto del NUL: char(0) EXISTE como byte-valor (el byte
    // 0 es un byte) — lo que no existe es el NUL dentro de una CADENA
    // (el render termina donde C terminaría: strlen/strcmp espejo).
    let dir = dir_de("nul");
    let path = dir.join("nul.aba");
    std::fs::write(
        &path,
        "module nul;\nexport function borde () -> Result<Decimal<3, 0>> is\nbegin\n    return codigo(char(0));\nend borde;\n",
    )
    .expect("nul");
    assert_eq!(
        exec(path.to_str().expect("ruta"), "borde", "[]"),
        "Ok(0)"
    );
}

// ─── C. La decisión escrita + los 32 clientes ────────────────────────────────

#[test]
fn m55_la_decision_esta_en_el_rfc() {
    // El contrato del freeze ES el documento: RFC-0002 §3.10 (v0.3.51)
    // contiene la decisión y sus cinco razones — la suite lo vigila:
    // si el RFC pierde la sección, la identidad quedó sin contrato.
    let rfc = std::fs::read_to_string(RFC).expect("RFC-0002 presente");
    assert!(rfc.contains("0.3.51"), "el RFC debe estar a v0.3.51");
    assert!(
        rfc.contains("El byte indivisible para siempre"),
        "el RFC debe contener la sección del freeze (M55)"
    );
    assert!(
        rfc.contains("grafema") && rfc.contains("biblioteca del usuario"),
        "el RFC debe documentar la frontera: grafemas fuera del núcleo"
    );
}

#[test]
fn m55_los_32_clientes_verifican() {
    // EL HUMO HARD-LOCKEADO: TODOS los clientes del corpus verifican —
    // ejecutable en el CI de los 3 OS (ya no depende del humo manual).
    let mut archivos: Vec<_> = std::fs::read_dir(EX)
        .expect("corpus presente")
        .filter_map(|e| {
            let p = e.expect("entrada").path();
            if p.extension().and_then(|x| x.to_str()) == Some("aba") {
                Some(p)
            } else {
                None
            }
        })
        .collect();
    archivos.sort();
    let mut revisados = 0usize;
    for p in archivos {
        let (ok, out, err) = cli(&[p.to_str().expect("ruta")]);
        assert!(
            ok,
            "el cliente {} debía verificar: {}{}",
            p.display(),
            out,
            err
        );
        revisados += 1;
    }
    assert!(
        revisados >= 32,
        "el corpus debía tener al menos los 32 clientes: {}",
        revisados
    );
}
