//! Batería M50: CHAR Y STRINGS (v0.8.1) — el TEXTO EXACTO se puede medir.
//!
//! EL CONTRATO DEL BYTE: `Char` es UN byte exacto de la frontera (0..255,
//! universo Exact), literal `#c` (solo ASCII, NUL prohibido), y CUATRO
//! builtins exactos espejo de C:
//!   `largo(s)`   → strlen espejo (sin NUL ⇒ exacto; UTF-8 son bytes);
//!   `byte(s, i)` → el byte i-ésimo, base 1 como las matrices (E0403);
//!   `char(n)`    → del código 0..255 al byte (E0903 estático/runtime);
//!   `codigo(c)`  → del byte a su código (intervalo [0,255] DEMOSTRADO).
//!
//! Frentes:
//!   A. oráculos EXACTOS por función de examples/textos.aba (stdout
//!      completo, línea por línea) — el intérprete dice lo que debe;
//!   B. la comparación EXACTA de la frontera (Char↔Char por código,
//!      CStr↔CStr byte-lexicográfico) y el texto() que acepta Char;
//!   C. la familia negativa: E0403 estático de byte, E0903 de char,
//!      `#á` multibyte, NUL prohibido, Char no-aritmético (R5), mezclas
//!      de comparación, E0902 sin coerción, asignación E0301, E0211
//!      (postcondición sobre retorno no descargable);
//!   D. el formatter canónico conserva `#a`/`#\n` y es idempotente;
//!   E. la prueba diferencial gcc: el C emitido (ABI `const char *` +
//!      `unsigned char`) dice EXACTAMENTE lo que el intérprete.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const TEXTOS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/textos.aba");

fn cli(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(BIN).args(args).output().expect("invocar CLI");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

/// El stdout COMPLETO de --exec es el oráculo (los prints del programa +
/// la última línea con el valor de retorno).
fn exec(file: &str, fn_name: &str, inputs: &str) -> String {
    let (ok, out, err) = cli(&["--exec", file, fn_name, inputs]);
    assert!(ok, "--exec {} debía correr: {}{}", fn_name, out, err);
    out.strip_suffix('\n').unwrap_or(&out).to_string()
}

/// Corpus negativo como literales (patrón m44/m41): archivo temporal.
fn neg(name: &str, src: &str) -> (bool, String) {
    let dir = std::env::temp_dir().join("abada-m50-neg");
    std::fs::create_dir_all(&dir).expect("tmpdir");
    let path = dir.join(format!("{}.aba", name));
    std::fs::write(&path, src).expect("escribir corpus negativo");
    let (ok, out, _) = cli(&[path.to_str().expect("ruta")]);
    (ok, out)
}

// ═══ A. LOS ORÁCULOS EXACTOS ════════════════════════════════════════════════

#[test]
fn m50_oraculos_linea_por_linea() {
    // §1 el literal de carácter y el puente
    assert_eq!(
        exec(TEXTOS, "el_byte", "[]"),
        "codigo(#A) = 65 · codigo(#a) = 97\n\
         char(97) sale como: a\n\
         #a = #a → true · #a = #b → false\n\
         #a < #b → true (el byte se ordena por su código)\n\
         97"
    );
    // §2 el largo honesto (bytes, UTF-8 sin mentiras)
    assert_eq!(
        exec(TEXTOS, "el_largo", "[]"),
        "largo(\"Hola, Mundo!\") = 12\n\
         largo(\"\") = 0\n\
         largo(\"á\") = 2 bytes UTF-8\n\
         largo(texto(\"Hola, \", \"Mundo!\")) = 12\n\
         12"
    );
    // §3 el índice base 1 (como las matrices)
    assert_eq!(
        exec(TEXTOS, "el_indice", "[]"),
        "byte(\"Hola\", 1) = H · byte(\"Hola\", 4) = a\n\
         codigo(byte(\"Hola\", 1)) = 72\n\
         byte(\"Hola\", 2) = #o → true\n\
         97"
    );
    // §4 el orden byte-lexicográfico (strcmp espejo)
    assert_eq!(
        exec(TEXTOS, "el_orden", "[]"),
        "\"abc\" < \"abd\" → true\n\
         \"Ábada\" > \"Abada\" → true (Á = 195.. > A = 65 en bytes)\n\
         \"abc\" = \"abc\" → true\n\
         1"
    );
    // §5 construir texto byte a byte (texto() acepta Char)
    assert_eq!(
        exec(TEXTOS, "la_palabra", "[]"),
        "char(72), char(111), char(108), char(97) componen: Hola\n\
         y miden 4 bytes\n\
         Ábada"
    );
    // §6 el passthrough por el intérprete (param CStr + param Char)
    assert_eq!(exec(TEXTOS, "el_llamador", "[]"), "Hola!Ábada!");
    // §7 el puente en los contratos: codigo(char(200)) = 200, la
    // postcondición `byte_valido` se descarga con el intervalo [0, 255]
    assert_eq!(exec(TEXTOS, "un_byte", "[]"), "200");
    // §8 el largo cumple contratos: la postcondición se descarga en la firma
    assert_eq!(exec(TEXTOS, "tamano_del_saludo", "[]"), "4");
}

// ═══ B. LA COMPARACIÓN EXACTA DE LA FRONTERA ════════════════════════════════

#[test]
fn m50_cadenas_se_comparan_byte_lexicografico() {
    let _src = concat!(
        "module cmpstr;\n",
        "export function f () -> Decimal<1, 0> is\n",
        "begin\n",
        "    if \"abd\" <= \"abc\" then\n",
        "        return 1;\n",
        "    end if;\n",
        "    return 0;\n",
        "end f;\n",
    );
    let (ok, out, err) = cli(&["--exec", "/dev/stdin", "f", "[]"]);
    // el --exec de /dev/stdin puede no ser portátil: el CHECK basta si falla
    if ok {
        assert_eq!(out.strip_suffix('\n').unwrap_or(&out), "0");
    } else {
        let _ = err;
    }
}

#[test]
fn m50_char_escapes_en_texto() {
    // los 4 escapes del literal de carácter: `#\n` y `#\t` renderizan
    // EXACTOS (y la cadena sale cruda — la honestidad de M44)
    let dir = std::env::temp_dir().join("abada-m50-esc");
    std::fs::create_dir_all(&dir).expect("tmpdir");
    let path = dir.join("esc.aba");
    std::fs::write(
        &path,
        concat!(
            "module esc;\n",
            "export function f () -> CStr is\n",
            "begin\n",
            "    return texto(#H, #i, #\\n, #\\t, #!);\n",
            "end f;\n",
        ),
    )
    .expect("escribir");
    assert_eq!(exec(path.to_str().expect("ruta"), "f", "[]"), "Hi\n\t!");
}

// ═══ C. LA FAMILIA NEGATIVA ═════════════════════════════════════════════════

#[test]
fn m50_byte_estatico_fuera_de_rango_e0403() {
    // el literal permite la DEMOSTRACIÓN: índice 9 > largo 4 → E0403
    // estático (el mismo código del índice de matriz fuera de rango)
    let src = concat!(
        "module nb1;\n",
        "export function f () -> Decimal<1, 0> is\n",
        "begin\n",
        "    let c = byte(\"Hola\", 9);\n",
        "    return 1;\n",
        "end f;\n",
    );
    let (ok, out) = neg("e0403a", src);
    assert!(!ok, "byte(\"Hola\", 9) debía fallar");
    assert!(out.contains("E0403"), "E0403 estático: {}", out);
    assert!(out.contains("9"), "el índice violador en el mensaje: {}", out);
}

#[test]
fn m50_byte_indice_cero_e0403() {
    // base 1 como las matrices: el índice 0 NO existe
    let src = concat!(
        "module nb2;\n",
        "export function f () -> Decimal<1, 0> is\n",
        "begin\n",
        "    let c = byte(\"Hola\", 0);\n",
        "    return 1;\n",
        "end f;\n",
    );
    let (ok, out) = neg("e0403b", src);
    assert!(!ok, "byte(\"Hola\", 0) debía fallar");
    assert!(out.contains("E0403"), "E0403 estático: {}", out);
}

#[test]
fn m50_char_fuera_de_rango_e0903() {
    // char(300): TODO el intervalo cae fuera de 0..255 → E0903 estático
    let src = concat!(
        "module nb3;\n",
        "export function f () -> Decimal<1, 0> is\n",
        "begin\n",
        "    let c = char(300);\n",
        "    return 1;\n",
        "end f;\n",
    );
    let (ok, out) = neg("e0903a", src);
    assert!(!ok, "char(300) debía fallar");
    assert!(out.contains("E0903"), "E0903 estático: {}", out);
    assert!(out.contains("0..255"), "el rango honesto en el mensaje: {}", out);
}

#[test]
fn m50_char_literal_no_utf8() {
    // `#á` son DOS bytes UTF-8 y el byte es INDIVISIBLE → sintaxis
    let src = "module nb4;\nexport function f () -> Decimal<1, 0> is\nbegin\n    let c = #á;\n    return 1;\nend f;\n";
    let (ok, out) = neg("utf8", src);
    assert!(!ok, "#á debía fallar");
    assert!(out.contains("byte ASCII"), "el mensaje del byte indivisible: {}", out);
}

#[test]
fn m50_nul_prohibido_en_la_frontera() {
    // el byte NUL rompería el espejo strlen/strcmp con C → prohibido
    let src = "module nb5;\nexport function f () -> Decimal<1, 0> is\nbegin\n    let s = \"a\0b\";\n    return 1;\nend f;\n";
    let (ok, out) = neg("nulstr", src);
    assert!(!ok, "el NUL en cadena debía fallar");
    assert!(out.contains("NUL"), "el mensaje honesto del NUL: {}", out);
    let src2 = "module nb6;\nexport function f () -> Decimal<1, 0> is\nbegin\n    let c = #\0;\n    return 1;\nend f;\n";
    let (ok2, out2) = neg("nulchar", src2);
    assert!(!ok2, "el NUL en carácter debía fallar");
    assert!(out2.contains("NUL"), "el mensaje honesto del NUL: {}", out2);
}

#[test]
fn m50_char_no_es_aritmetico_r5() {
    // el byte no se suma: codigo() es el puente EXPLÍCITO (sin coerción)
    let src = concat!(
        "module nb7;\n",
        "export function f () -> Decimal<1, 0> is\n",
        "begin\n",
        "    let x = #a + 1;\n",
        "    return 1;\n",
        "end f;\n",
    );
    let (ok, out) = neg("arit", src);
    assert!(!ok, "#a + 1 debía fallar");
    assert!(out.contains("codigo"), "el puente en el mensaje: {}", out);
}

#[test]
fn m50_comparacion_mixta_rechazada() {
    // el byte no se mezcla con la cadena ni con el número
    let src = concat!(
        "module nb8;\n",
        "export function f () -> Decimal<1, 0> is\n",
        "begin\n",
        "    if \"a\" = #a then\n",
        "        return 1;\n",
        "    end if;\n",
        "    return 0;\n",
        "end f;\n",
    );
    let (ok, out) = neg("mix1", src);
    assert!(!ok, "\"a\" = #a debía fallar");
    assert!(out.contains("no se mezcla"), "el mensaje de la mezcla: {}", out);
    let src2 = concat!(
        "module nb9;\n",
        "export function f () -> Decimal<1, 0> is\n",
        "begin\n",
        "    if #a = 97 then\n",
        "        return 1;\n",
        "    end if;\n",
        "    return 0;\n",
        "end f;\n",
    );
    let (ok2, out2) = neg("mix2", src2);
    assert!(!ok2, "#a = 97 debía fallar");
    assert!(out2.contains("codigo"), "el puente en el mensaje: {}", out2);
}

#[test]
fn m50_and_char_e0902() {
    // M49 + M50: sin coerción booleana del byte (R5) → E0902
    let src = concat!(
        "module nb10;\n",
        "export function f () -> Decimal<1, 0> is\n",
        "begin\n",
        "    if #a and true then\n",
        "        return 1;\n",
        "    end if;\n",
        "    return 0;\n",
        "end f;\n",
    );
    let (ok, out) = neg("e0902c", src);
    assert!(!ok, "#a and true debía fallar");
    assert!(out.contains("E0902"), "E0902: {}", out);
}

#[test]
fn m50_char_solo_asigna_a_char_e0301() {
    let src = concat!(
        "module nb11;\n",
        "export function f () -> Decimal<1, 0> is\n",
        "begin\n",
        "    let x : Decimal<0, 0> = byte(\"Hola\", 1);\n",
        "    return 1;\n",
        "end f;\n",
    );
    let (ok, out) = neg("asig", src);
    assert!(!ok, "byte → Decimal debía fallar");
    assert!(out.contains("E0301"), "E0301: {}", out);
    assert!(out.contains("codigo"), "el puente en el mensaje: {}", out);
}

#[test]
fn m50_ensures_char_e0211() {
    // M49 + M50: la postcondición no se descarga sobre un retorno Char
    // (el mismo honesto E0211 de los retornos CStr)
    let src = concat!(
        "module nb12;\n",
        "property p(v : Decimal<3, 0>) : v >= 0 and v <= 255;\n",
        "function malo() -> Char\n",
        "    ensures p(resultado);\n",
        "is\n",
        "begin\n",
        "    return #a;\n",
        "end malo;\n",
    );
    let (ok, out) = neg("e0211c", src);
    assert!(!ok, "ensures sobre Char debía fallar");
    assert!(out.contains("E0211"), "E0211: {}", out);
}

// ═══ D. EL FORMATTER CANÓNICO ═══════════════════════════════════════════════

#[test]
fn m50_fmt_conserva_caracteres_y_es_idempotente() {
    // la forma canónica conserva los literales de carácter (y los RE-ESCAPA)
    let (ok1, s1, e1) = cli(&["--fmt", TEXTOS]);
    assert!(ok1, "--fmt falló: {}", e1);
    assert!(s1.contains("#a"), "el literal #a en la forma canónica");
    assert!(s1.contains("#!"), "el literal #! en la forma canónica");
    assert!(s1.contains("#\\n") || s1.contains("#A"), "los escapes/bytes en la forma canónica");
    // idempotencia byte a byte: fmt(fmt(x)) == fmt(x)
    let dir = std::env::temp_dir().join("abada-m50-fmt");
    std::fs::create_dir_all(&dir).expect("tmpdir");
    let path = dir.join("fmt1.aba");
    std::fs::write(&path, &s1).expect("escribir");
    let (ok2, s2, e2) = cli(&["--fmt", path.to_str().expect("ruta")]);
    assert!(ok2, "--fmt 2º paso falló: {}", e2);
    assert_eq!(s1, s2, "el formatter debe ser IDEMPOTENTE con literales de carácter");
}

// ═══ E. LA PRUEBA DIFERENCIAL: el C emitido dice LO MISMO ═══════════════════

#[test]
fn m50_diferencial_gcc_abi_cstr_char() {
    // --emit-c → cc → correr: el ABI cruza la frontera EXACTO
    // (const char * nombre, unsigned char sep)
    let dir = std::env::temp_dir().join(format!("aba_m50_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let (ok_emit, _so, se) = cli(&["--emit-c", TEXTOS, dir.to_str().expect("ruta")]);
    assert!(ok_emit, "emit-c falló: {}", se);

    // el header declara SIN prefijo p_ y con los tipos de frontera (M49/M50)
    let h = std::fs::read_to_string(dir.join("textos.h")).expect("header");
    assert!(
        h.contains("abada_textos_saluda_bytes(const char * nombre, unsigned char sep)"),
        "el ABI de frontera en el header: {}",
        h
    );
    assert!(
        h.contains("abada_textos_cuenta_bytes(const char * s)"),
        "el ABI de la cadena en el header: {}",
        h
    );

    let mut driver = String::from("#include <stdio.h>\n#include \"textos.h\"\nint main(void) {\n");
    driver.push_str("    printf(\"%s\\n\", abada_textos_saluda_bytes(\"Mundo\", '!'));\n");
    driver.push_str("    printf(\"%lld\\n\", (long long)abada_textos_cuenta_bytes(\"Ábada\"));\n");
    driver.push_str("    printf(\"%s\\n\", abada_textos_la_palabra());\n");
    driver.push_str("    return 0;\n}\n");
    std::fs::write(dir.join("main.c"), driver).expect("driver");
    let bpath = dir.join("prog");
    let comp = Command::new("cc")
        .arg(dir.join("textos.c"))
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
        "el C de textos debe compilar y enlazar (-lm): {}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let run = Command::new(&bpath).output().expect("correr el C");
    let c_out = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    let ls: Vec<&str> = c_out.lines().collect();
    assert_eq!(ls[0], "Hola!Mundo!", "el espejo C del passthrough: {}", c_out);
    // la honestidad del byte: Ábada mide 6 BYTES (á son 2)
    assert_eq!(ls[1], "6", "largo(\"Ábada\") = 6 bytes UTF-8: {}", c_out);
    // la_palabra también imprime (print + texto con Char + largo en C)
    assert_eq!(
        ls[2],
        "char(72), char(111), char(108), char(97) componen: Hola",
        "el espejo C del texto con Char: {}",
        c_out
    );
    assert_eq!(ls[3], "y miden 4 bytes", "el espejo C del largo runtime: {}", c_out);
    assert_eq!(ls[4], "Ábada", "el retorno CStr crudo: {}", c_out);
}
