//! Batería M44: SALIDA DE TEXTO (v0.6.2) — `print(e1, e2, …);` es una
//! sentencia de EFECTO (sin dst) cuyo render es EXACTO por construcción:
//! el texto no puede mentir porque comparte UNA sola semántica con el
//! cálculo (kernel::fmt_dec en el intérprete, aba_print_dec/mat/res/iv en
//! el C emitido — ESPEJO bit a bit).
//!
//! `examples/salida.aba` (26º cliente) ejercita la superficie completa:
//!   la frase fundacional  → 0.10 + 0.20 = 0.30 (NUNCA 0.30000000000000004)
//!   el catálogo de renders → Int · Bool · Iv lo..hi · Mat [a, b; c, d]
//!   el canal Result        → Ok(x) habla su carga exacta
//!   escapes \n \t          → la cadena sale CRUDA (y el formatter la
//!                            RE-ESCAPA: la forma canónica no se rompe)
//!   orden garantizado      → dos prints = dos líneas secuenciales
//!   el bucle demostrable   → `for` imprime su tabla
//!   el informe             → print dentro del trabajo exacto (kernels M43)
//!
//! Frentes: A. verify + formatter canónico (idempotencia y re-escape),
//! B. oráculos EXACTOS por función (stdout completo, línea por línea),
//! C. la familia negativa (E9990 flotantes con span, E0900 vacío, E0803
//! estático DENTRO del print, print NO es expresión), D. la prueba
//! diferencial gcc: el C emitido dice EXACTAMENTE lo mismo que el
//! intérprete.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const SALIDA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/salida.aba");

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
    // solo el ÚLTIMO salto es el println del valor de retorno: los demás
    // saltos son SALIDA DEL PROGRAMA (el oráculo es el stdout completo)
    out.strip_suffix('\n').unwrap_or(&out).to_string()
}

/// Corpus negativo como literales (patrón m41): archivo temporal por caso.
fn neg(name: &str, src: &str) -> (bool, String) {
    let dir = std::env::temp_dir().join("abada-m44-neg");
    std::fs::create_dir_all(&dir).expect("tmpdir");
    let path = dir.join(format!("{}.aba", name));
    std::fs::write(&path, src).expect("escribir corpus negativo");
    let (ok, out, _) = cli(&[path.to_str().expect("ruta")]);
    (ok, out)
}

/// El texto impreso de cada función del workbench (lo que sale ANTES del
/// valor de retorno de --exec) — LA FUENTE de los oráculos B y del
/// diferencial D: el C emitido debe decir EXACTAMENTE esto.
fn impreso() -> Vec<(&'static str, &'static str)> {
    vec![
        ("la_frase", "0.10 + 0.20 = 0.30\n"),
        (
            "tipos",
            "entero = 42\nbool = true / false\nintervalo = 1.50..3.00 · ancho = 1.50\nmatriz = [1.00, 2.00; 3.00, 4.00]\n",
        ),
        ("canal", "canal ok = Ok(2.50)\n"),
        ("escapes", "línea 1\nlínea 2\t(tab)\n"),
        ("orden", "primero\nsegundo\n"),
        (
            "tabla",
            "── tabla de los primeros 3 naturales ──\nfila 1\nfila 2\nfila 3\n",
        ),
        (
            "informe",
            "== INFORME DE LABORATORIO ==\nmuestra = 4.0000 g/cm3 ± 0.0050\ng ∈ 9.79..9.81 → g² ∈ 95.8441..96.2361\nρ ∈ [95.8441, 96.2361]\n",
        ),
    ]
}

// ─── A. verify + formatter canónico ───────────────────────────────────────────

#[test]
fn m44_la_salida_verifica() {
    let (ok, out, _) = cli(&[SALIDA]);
    assert!(ok, "salida.aba debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
    assert!(out.contains("0 diagnóstico(s)"), "{}", out);
    // la superficie completa está presente en el archivo
    let src = std::fs::read_to_string(SALIDA).expect("salida.aba");
    for aguja in ["print(\"", ", ", "'width", "'lo", "'hi", "for i in 1..3"] {
        assert!(src.contains(aguja), "falta la construcción {}", aguja);
    }
}

#[test]
fn m44_el_formatter_re_escapa_y_es_idempotente() {
    // fmt(salida) → s1: la cadena con \n debe RE-ESCAPARSE (la forma
    // canónica con un salto de línea CRUDO se rompería); y fmt(fmt(x))
    // debe ser EXACTAMENTE fmt(x).
    let (ok1, s1, err1) = cli(&["--fmt", SALIDA]);
    assert!(ok1, "fmt falló: {}", err1);
    assert!(s1.contains("\\n"), "el formatter debía re-escapar \\n: {}", s1);
    assert!(s1.contains("print(\"línea 1\\nlínea 2\\t(tab)\");"), "{}", s1);
    let dir = std::env::temp_dir().join(format!("aba_m44_fmt_{}", std::process::id()));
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

// ─── B. Oráculos exactos: el stdout completo, línea por línea ─────────────────

#[test]
fn m44_la_frase_fundacional() {
    // el render EXACTO: 0.30, nunca 0.30000000000000004
    assert_eq!(exec(SALIDA, "la_frase", "[]"), "0.10 + 0.20 = 0.30\n0.30");
}

#[test]
fn m44_el_catalogo_de_renders() {
    assert_eq!(
        exec(SALIDA, "tipos", "[]"),
        "entero = 42\nbool = true / false\nintervalo = 1.50..3.00 · ancho = 1.50\nmatriz = [1.00, 2.00; 3.00, 4.00]\n0"
    );
}

#[test]
fn m44_el_canal_habla() {
    assert_eq!(exec(SALIDA, "canal", "[]"), "canal ok = Ok(2.50)\n2.50");
}

#[test]
fn m44_los_escapes_salen_crudos() {
    assert_eq!(exec(SALIDA, "escapes", "[]"), "línea 1\nlínea 2\t(tab)\n0");
}

#[test]
fn m44_el_orden_es_garantizado() {
    assert_eq!(exec(SALIDA, "orden", "[]"), "primero\nsegundo\n0");
}

#[test]
fn m44_el_bucle_demostrable_imprime_su_tabla() {
    assert_eq!(
        exec(SALIDA, "tabla", "[]"),
        "── tabla de los primeros 3 naturales ──\nfila 1\nfila 2\nfila 3\n0"
    );
}

#[test]
fn m44_el_informe_comparte_una_sola_semantica() {
    // print lee las PROYECCIONES del intervalo (kernels M43): el texto y
    // el cálculo son el mismo valor verificado
    assert_eq!(
        exec(SALIDA, "informe", "[]"),
        "== INFORME DE LABORATORIO ==\nmuestra = 4.0000 g/cm3 ± 0.0050\ng ∈ 9.79..9.81 → g² ∈ 95.8441..96.2361\nρ ∈ [95.8441, 96.2361]\n4.00"
    );
}

// ─── C. La familia negativa: código + span + ayuda ────────────────────────────

#[test]
fn m44_print_de_flotante_es_e9990_con_span() {
    // los flotantes Approx NO tienen render canónico EXACTO
    let src = "module n1;\nexport function f () -> Decimal<2, 0>\nis\nbegin\n    print(1.5f64);\n    return 0;\nend f;\n";
    let (ok, out) = neg("e9990f", src);
    assert!(!ok, "print de flotante debía fallar");
    assert!(out.contains("E9990"), "{}", out);
    assert!(out.contains("no acepta flotantes"), "{}", out);
    assert!(out.contains("5:11"), "sin span del argumento: {}", out);
}

#[test]
fn m44_print_vacio_es_e0900() {
    let src = "module n2;\nexport function f () -> Decimal<2, 0>\nis\nbegin\n    print();\n    return 0;\nend f;\n";
    let (ok, out) = neg("e0900v", src);
    assert!(!ok, "print() sin argumentos debía fallar");
    assert!(out.contains("E0900"), "{}", out);
}

#[test]
fn m44_el_texto_no_relaja_el_checker_e0803() {
    // un (5..2)'hi DENTRO del print sigue siendo E0803 estático: los args
    // se verifican COMPLETOS
    let src = "module n3;\nexport function f () -> Decimal<2, 0>\nis\nbegin\n    print((5..2)'hi);\n    return 0;\nend f;\n";
    let (ok, out) = neg("e0803p", src);
    assert!(!ok, "print de un intervalo imposible debía fallar");
    assert!(out.contains("E0803"), "{}", out);
    assert!(out.contains("-->"), "sin span: {}", out);
}

#[test]
fn m44_print_no_es_expresion() {
    // print es SENTENCIA de efecto, nunca valor: en posición de expresión
    // se resuelve como llamada → función desconocida
    let src = "module n4;\nexport function f () -> Decimal<2, 0>\nis\nbegin\n    let x = print(1);\n    return 0;\nend f;\n";
    let (ok, out) = neg("e9990x", src);
    assert!(!ok, "print como expresión debía fallar");
    assert!(out.contains("función desconocida: print"), "{}", out);
}

// ─── D. La prueba diferencial: el C emitido dice LO MISMO que el intérprete ───

#[test]
fn m44_diferencial_rust_c_bit_a_bit() {
    // --emit-c → cc (-lm) → correr con marcadores → cada segmento debe ser
    // EXACTAMENTE el texto que el intérprete imprime (aba_print_dec/mat/
    // res/iv son el espejo de kernel::fmt_dec / Val::show / show_mat)
    let dir = std::env::temp_dir().join(format!("aba_m44_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let (ok_emit, _so, se) = cli(&["--emit-c", SALIDA, dir.to_str().expect("ruta")]);
    assert!(ok_emit, "emit-c falló: {}", se);
    let mut driver = String::from("#include <stdio.h>\n#include \"salida.h\"\nint main(void) {\n");
    for (name, _) in impreso() {
        driver.push_str(&format!("    printf(\"###{}\\n\"); abada_salida_{}();\n", name, name));
    }
    driver.push_str("    return 0;\n}\n");
    std::fs::write(dir.join("main.c"), driver).expect("driver");
    let bpath = dir.join("prog");
    let comp = Command::new("cc")
        .arg(dir.join("salida.c"))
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
        "el C de salida debe compilar y enlazar (-lm): {}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let run = Command::new(&bpath).output().expect("correr el C");
    let c_out = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    for (name, esperado) in impreso() {
        let marca = format!("###{}\n", name);
        let seg = c_out
            .split(&marca)
            .nth(1)
            .unwrap_or_else(|| panic!("el C no imprimió la marca {}", name));
        let fin = seg.find("###");
        let seg = match fin {
            Some(i) => &seg[..i],
            None => seg,
        };
        assert_eq!(seg, esperado, "el C emitido dice OTRA cosa que el intérprete en {}", name);
    }
}
