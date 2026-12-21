//! Batería M57: LAS TRES GRIETAS DE LA REVISIÓN EXTERNA — cerradas y
//! vigiladas para siempre (v1.0.0-rc.2).
//!
//! La revisión técnica externa de la rc.1 (2026-12) encontró tres grietas
//! reproducibles en la superficie de confianza, y fueron verificadas y
//! reproducidas ANTES de arreglarse (nada se arregla sobre la fe de un
//! reporte). Esta batería es el pacto: cada grieta tiene su test que
//! falla si alguien la vuelve a abrir.
//!
//! * Grieta A — el `--audit` decía CONFIANZA COMPLETA sobre una obligación
//!   que NADIE descargó (0 call sites): contrato falso certificado. La fix
//!   reconcilia obligaciones de firma contra descargas de call site REALES.
//!   La semántica de M35 se preserva: contratos.aba (su obligación la
//!   descarga `nomina`) sigue en CONFIANZA COMPLETA.
//! * Grieta B — el call site rechazaba código CORRECTO y su «contraejemplo»
//!   era el rango DECLARADO del parámetro, no el argumento real. La fix
//!   propaga el intervalo del RETORNO del cuerpo del callee con los
//!   intervalos ACTUALES de los argumentos (sound por monotonía: el
//!   cuerpo puro re-inferido en contexto fresco; lo impuro cae a la cota
//!   declarada, el comportamiento conservador previo).
//! * Grieta C — `saturate` recorta en silencio (documentado) y el audit
//!   lo ignoraba al certificar. La fix: saturate > 0 JAMÁS certifica —
//!   veredicto CONFIANZA PARCIAL.
//!
//! Más los dos defectos de documentación que la revisión señaló: el
//! ejemplo estrella del TUTORIAL compilaba ROTO (E0900) y el documento de
//! la honestidad comparativa tenía un resto en otra lengua.

use std::path::PathBuf;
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

fn dir_de(tag: &str) -> PathBuf {
    // SIN remove_dir_all: los tests escriben callee Y caller en el MISMO
    // dir del tag (borrar en cada escritura mataba al callee).
    let dir = std::env::temp_dir().join(format!("m57-{}-{}", tag, std::process::id()));
    std::fs::create_dir_all(&dir).expect("tmp");
    dir
}

fn escribe(tag: &str, nombre: &str, src: &str) -> String {
    let p = dir_de(tag).join(nombre);
    std::fs::write(&p, src).expect("escribir repro");
    p.to_str().expect("ruta").to_string()
}

/// El repro EXACTO de la grieta A: la propiedad NO se demuestra en la
/// firma (el retorno no lleva `where`) y el módulo NO tiene call sites —
/// `resta(0.00)` devuelve -1.00 y la rc.1 lo certificaba COMPLETA.
const FALLO_A: &str = "module fallo_a;\n\
property positivo (x : Decimal<5, 2>) : x > 0.00;\n\
export function resta (x : Decimal<5, 2> where 0.00 .. 999.99) -> Decimal<5, 2>\n\
    ensures positivo(resultado);\n\
is\n\
begin\n\
    return x - 1.00;\n\
end resta;\n";

/// El callee de la grieta B: identidad con postcondición.
const MODULO_ECO: &str = "module modulo_eco;\n\
property positivo (x : Decimal<5, 2>) : x > 0.00;\n\
export function eco (x : Decimal<5, 2>) -> Decimal<5, 2>\n\
    ensures positivo(resultado);\n\
is\n\
begin\n\
    return x;\n\
end eco;\n";

// ─── Grieta A: el veredicto JAMÁS certifica lo que nadie descargó ───────────

#[test]
fn m57_grieta_a_contrato_falso_jamas_confianza_completa() {
    let p = escribe("a1", "fallo_a.aba", FALLO_A);
    let (ok, out, _) = cli(&["--audit", &p]);
    assert!(ok, "el audit no falla el build: declara con honestidad: {}", out);
    assert!(
        !out.contains("CONFIANZA COMPLETA"),
        "LA GRIETA A VOLVIÓ: obligación sin descargar certificada: {}",
        out
    );
    assert!(
        out.contains("pendientes:   1 obligación(es) de call site SIN descargar"),
        "{}",
        out
    );
    assert!(
        out.contains("veredicto:    OBLIGACIONES DECLARADAS: 1"),
        "{}",
        out
    );
    assert!(
        out.contains("call site sin descargar: `resta` — property `positivo`"),
        "el detalle nombra al fn y a la property: {}",
        out
    );
}

#[test]
fn m57_grieta_a_descargada_mantiene_confianza_completa() {
    // La semántica de M35 se PRESERVA: contratos.aba tiene 1 obligación de
    // call site PERO nomina la descarga de verdad → CONFIANZA COMPLETA.
    let contratos = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/contratos.aba");
    let (ok, out, _) = cli(&["--audit", contratos]);
    assert!(ok, "{}", out);
    assert!(
        out.contains("contratos:    3 ensures · 2 descargada(s) en firma · 1 obligación(es) de call site"),
        "{}",
        out
    );
    assert!(
        out.contains("pendientes:   0 obligación(es) de call site SIN descargar"),
        "{}",
        out
    );
    assert!(
        out.contains("veredicto:    CONFIANZA COMPLETA — 0 obligaciones sin descargar"),
        "{}",
        out
    );
}

#[test]
fn m57_grieta_a_la_descarga_queda_en_el_manifiesto() {
    // La descarga REAL de un call site es visible (transparencia total):
    let p = escribe("a3", "usa.aba", &format!("{}{}", FALLO_A,
        "export function usa () -> Decimal<5, 2>\n\
is\n\
begin\n\
    return resta(10.00);\n\
end usa;\n"));
    let (_, out, _) = cli(&["--manifest", &p]);
    assert!(
        out.contains("DESCARGADA en call site (intervalos exactos de los argumentos)"),
        "la descarga en call site queda en el manifiesto: {}",
        out
    );
}

// ─── Grieta B: el contraejemplo es el intervalo REAL, no el declarado ───────

#[test]
fn m57_grieta_b_eco_5_pasa() {
    let eco = escribe("b1", "modulo_eco.aba", MODULO_ECO);
    assert!(cli(&["--audit", &eco]).0, "el callee compila");
    let _ = &eco;
    let caller = escribe(
        "b1",
        "eco_ok.aba",
        &format!(
            "module eco_ok;\nimport modulo_eco.*;\nexport function prueba () -> Decimal<5, 2> is\nbegin\n    return eco(5.00);\nend prueba;\n"
        ),
    );
    let (ok, out, err) = cli(&["--emit-c", &caller]);
    assert!(
        ok,
        "LA GRIETA B VOLVIÓ: eco(5.00) rechazado\nstdout: {}\nstderr: {}",
        out, err
    );
    let (ok, out, _) = cli(&["--exec", &caller, "prueba", ""]);
    assert!(ok, "{}", out);
    assert!(out.contains("5.00"), "el oráculo exacto: {}", out);
}

#[test]
fn m57_grieta_b_contraejemplo_es_el_intervalo_real() {
    let escribe2 = |n: &str, s: &str| escribe("b2", n, s);
    let _ = escribe2("modulo_eco.aba", MODULO_ECO);
    let caller = escribe2(
        "eco_mal.aba",
        &format!(
            "module eco_mal;\nimport modulo_eco.*;\nexport function prueba () -> Decimal<5, 2> is\nbegin\n    return eco(0.00);\nend prueba;\n"
        ),
    );
    let (ok, _, err) = cli(&["--emit-c", &caller]);
    assert!(!ok, "eco(0.00) SÍ viola `x > 0.00`: se rechaza");
    assert!(
        err.contains("x ∈ [0.00 .. 0.00]"),
        "el contraejemplo es el intervalo REAL del argumento (no el rango declarado [-999.99..999.99]): {}",
        err
    );
}

#[test]
fn m57_grieta_b_el_valor_violador_exacto() {
    // La función de la grieta A con cuerpo aritmético: el retorno se
    // PROPAGA — resta(0.00) devuelve [-1.00..-1.00] y el E0209 lo cita.
    let p = escribe("b3", "resta_mal.aba", &format!("{}{}", FALLO_A,
        "export function usa () -> Decimal<5, 2>\n\
is\n\
begin\n\
    return resta(0.00);\n\
end usa;\n"));
    let (ok, _, err) = cli(&["--emit-c", &p]);
    assert!(!ok, "resta(0.00) viola el contrato: se rechaza");
    assert!(
        err.contains("[-1.00 .. -1.00]"),
        "el contraejemplo señala el valor de retorno REAL (x−1 con x=0.00): {}",
        err
    );
}

#[test]
fn m57_grieta_b_lo_impuro_cae_a_la_cota_declarada() {
    // Cuerpo NO puro (let + return) → sin propagación → el call site
    // conserva el comportamiento conservador de la rc.1 (sound).
    let callee = escribe(
        "b4",
        "impuro.aba",
        "module impuro;\n\
property positivo (x : Decimal<5, 2>) : x > 0.00;\n\
export function f (x : Decimal<5, 2>) -> Decimal<5, 2>\n\
    ensures positivo(resultado);\n\
is\n\
begin\n\
    let y = x;\n\
    return y;\n\
end f;\n",
    );
    assert!(cli(&["--audit", &callee]).0);
    let caller = escribe(
        "b4",
        "impuro_ok.aba",
        &format!(
            "module impuro_ok;\nimport impuro.*;\nexport function prueba () -> Decimal<5, 2> is\nbegin\n    return f(5.00);\nend prueba;\n"
        ),
    );
    let (ok, _, err) = cli(&["--emit-c", &caller]);
    assert!(
        !ok,
        "sin cuerpo puro NO hay propagación: la cota declarada manda (sound) — f(5.00) sigue sin descargarse\n{}",
        err
    );
}

// ─── Grieta C: saturate JAMÁS certifica ─────────────────────────────────────

#[test]
fn m57_grieta_c_saturate_confianza_parcial() {
    let p = escribe(
        "c1",
        "fallo_c.aba",
        "module fallo_c;\n\
export function recorta () -> Decimal<3, 0>\n\
is\n\
begin\n\
    return saturate(999 + 1);\n\
end recorta;\n",
    );
    let (ok, out, _) = cli(&["--audit", &p]);
    assert!(ok, "{}", out);
    assert!(
        out.contains("veredicto:    CONFIANZA PARCIAL — saturate=1 recorta valores"),
        "LA GRIETA C VOLVIÓ: el recorte silencioso se certifica: {}",
        out
    );
    assert!(
        !out.contains("CONFIANZA COMPLETA"),
        "{}",
        out
    );
    let (ok, out, _) = cli(&["--exec", &p, "recorta", ""]);
    assert!(ok, "{}", out);
    assert!(out.contains("999"), "el recorte documentado: {}", out);
}

#[test]
fn m57_grieta_c_saturate_con_obligaciones_declara_todo() {
    // saturate + obligación sin descargar: el veredicto declara AMBAS.
    let p = escribe(
        "c2",
        "mixto.aba",
        "module mixto;\n\
property positivo (x : Decimal<5, 2>) : x > 0.00;\n\
export function resta (x : Decimal<5, 2> where 0.00 .. 999.99) -> Decimal<5, 2>\n\
    ensures positivo(resultado);\n\
is\n\
begin\n\
    return saturate(x - 1.00);\n\
end resta;\n",
    );
    let (_, out, _) = cli(&["--audit", &p]);
    assert!(
        out.contains("OBLIGACIONES DECLARADAS: 1"),
        "{}",
        out
    );
    assert!(
        out.contains("saturate=1: recorte de valor EXPLÍCITO pero no certificado"),
        "{}",
        out
    );
}

// ─── La documentación que la revisión señaló ────────────────────────────────

#[test]
fn m57_tutorial_compila_tal_cual() {
    // El ejemplo estrella de docs/TUTORIAL-5-minutos.md §5 — en la rc.1
    // compilaba ROTO (E0900: faltaba el `;` del ensures + propiedad de
    // 2 params invocada con `resultado`). La suite VIGILA el ejemplo.
    let p = escribe(
        "d1",
        "tutorial.aba",
        "module hola;\n\n\
property no_negativo (x : Decimal<6, 2>) : x >= 0.00;\n\n\
export function resta (a : Decimal<6, 2> where 10.00 .. 20.00,\n\
                       b : Decimal<6, 2> where 1.00 .. 2.00)\n\
                      -> Decimal<6, 2> where 0.00 .. 9999.99\n\
ensures no_negativo(resultado);\n\
is\n\
begin\n\
    return a - b;\n\
end resta;\n",
    );
    let (ok, out, _) = cli(&["--manifest", &p]);
    assert!(ok, "el ejemplo del tutorial COMPLILA: {}", out);
    assert!(
        out.contains("property no_negativo DEMOSTRADA en la firma (intervalos exactos)"),
        "{}",
        out
    );
    let (ok, out, _) = cli(&["--exec", &p, "resta", "[10.00, 2.00]"]);
    assert!(ok && out.contains("8.00"), "oráculo exacto del tutorial: {}", out);
}

#[test]
fn m57_vs_lean_sin_caracteres_foraneos() {
    // El documento de la honestidad comparativa NO lleva restos en otra
    // lengua (la rc.1 tenía 义务 en la línea 48).
    let p = concat!(env!("CARGO_MANIFEST_DIR"), "/../docs/ABADA-VS-LEAN.md");
    let s = std::fs::read_to_string(p).expect("vs-lean");
    let foraneos: Vec<char> = s
        .chars()
        .filter(|&c| {
            let u = c as u32;
            (0x2E80..=0x9FFF).contains(&u)        // CJK unificado
                || (0xF900..=0xFAFF).contains(&u) // compatibilidad CJK
                || (0x3000..=0x303F).contains(&u) // puntuación CJK
        })
        .collect();
    assert!(
        foraneos.is_empty(),
        "caracteres CJK en ABADA-VS-LEAN.md: {:?}",
        foraneos
    );
}

// ─── La semántica que la revisión CONFIRMÓ correcta queda blindada ──────────

#[test]
fn m57_firma_con_where_sigue_demostrando() {
    // §4 de la revisión: `resultado` liga al retorno cuando el tipo lleva
    // `where` → DEMOSTRADA en la firma + CONFIANZA COMPLETA. La fix no la
    // toca (regresión blindada).
    let p = escribe(
        "e1",
        "firma.aba",
        "module firma;\n\
property positivo (x : Decimal<6, 2>) : x >= 0.00;\n\
export function resta (a : Decimal<6, 2> where 10.00 .. 20.00,\n\
                       b : Decimal<6, 2> where 1.00 .. 2.00)\n\
                      -> Decimal<6, 2> where 0.00 .. 9999.99\n\
ensures positivo(resultado);\n\
is\n\
begin\n\
    return a - b;\n\
end resta;\n",
    );
    let (ok, out, _) = cli(&["--audit", &p]);
    assert!(ok, "{}", out);
    assert!(
        out.contains("1 descargada(s) en firma"),
        "{}",
        out
    );
    assert!(
        out.contains("veredicto:    CONFIANZA COMPLETA"),
        "{}",
        out
    );
}

#[test]
fn m57_parametros_sustitucion_real_intacta() {
    // La sustitución de params (que ya era correcta) NO se rompe:
    // certifica(1000000, 19231) rechaza con los intervalos EXACTOS.
    let callee = escribe(
        "e2",
        "cert.aba",
        "module cert;\n\
property positivo (n : Decimal<12, 0>, s : Decimal<12, 0>) : n > s;\n\
export function certifica (n : Decimal<12, 0>, s : Decimal<12, 0>) -> Decimal<13, 0>\n\
    ensures positivo(n, s);\n\
is\n\
begin\n\
    return n - s;\n\
end certifica;\n",
    );
    assert!(cli(&["--audit", &callee]).0, "el callee compila");
    let caller = escribe(
        "e2",
        "cert_mal.aba",
        &format!(
            "module cert_mal;\nimport cert.*;\nexport function prueba () -> Decimal<13, 0> is\nbegin\n    return certifica(1000000, 19231);\nend prueba;\n"
        ),
    );
    let (ok, _, err) = cli(&["--emit-c", &caller]);
    assert!(
        ok,
        "1.000.000 > 19.231: el contrato SE CUMPLE — pasa (la rc.1 ya lo pasaba)\n{}",
        err
    );
    // Y el violador real se rechaza con los intervalos reales:
    let caller2 = escribe(
        "e2",
        "cert_ok.aba",
        &format!(
            "module cert_ok;\nimport cert.*;\nexport function prueba () -> Decimal<13, 0> is\nbegin\n    return certifica(5000, 5000);\nend prueba;\n"
        ),
    );
    let (ok, _, err) = cli(&["--emit-c", &caller2]);
    assert!(!ok, "5000 > 5000 es FALSO: se rechaza");
    assert!(err.contains("[5000 .. 5000]"), "{}", err);
}
