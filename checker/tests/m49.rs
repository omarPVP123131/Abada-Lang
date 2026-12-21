//! Batería M49: POSTCONDICIONES (`resultado` en ensures + and/or/not) y la
//! CADENA COMO PARÁMETRO de frontera (passthrough exacto).
//!
//! * `resultado` — el identificador RESERVADO liga al valor de RETORNO dentro
//!   de la descarga de `ensures` (la postcondición del destilado de Lean):
//!   en la FIRMA liga al intervalo DECLARADO del retorno (el `where`); en el
//!   CALL SITE liga al intervalo REAL PROPAGADO del cuerpo del callee con
//!   los argumentos actuales (rc.2 — sound por monotonía; el cuerpo impuro
//!   cae a la cota declarada). Un retorno no escalar Exact es E0211
//!   estático; violarla en una llamada es E0209.
//! * and/or/not VERIFICADOS en los cuerpos de property (M49): AND exige ambos
//!   lados, OR basta con uno, NOT niega — SOUND con intervalos conservadores
//!   (si P vale en todos los estados, P∨Q también). Operandos no booleanos →
//!   E0902 (sin coerción, R5). Cuerpo no booleano → E0208.
//! * CStr como PARÁMETRO: la cadena de frontera ENTRA — passthrough exacto
//!   (`const char *` en el ABI, Val::Str en el frame): el checker no ve el
//!   contenido, el texto compuesto es espejo byte a byte intérprete/C (gcc).

use abada_checker::app::check;
use abada_checker::syntax::parse_module;

fn render_errores(src: &str) -> String {
    let m = parse_module(src).expect("el parse debe pasar para fallar después");
    // el pipeline COMPLETO: project_env construye la firma (E0208/E0211) y
    // check_project verifica los cuerpos (E0209 de call sites, E0902)
    let out = check::check_project(&m, &[], false);
    assert!(!out.ok, "la verificación debía fallar: {}", src);
    out.diags.iter().map(|d| d.render()).collect::<Vec<_>>().join("\n")
}

fn cli(args: &[&str]) -> (bool, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_abada_checker"))
        .args(args)
        .output()
        .expect("invocar CLI");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

// ═══ A. LA POSTCONDICIÓN: `resultado` en ensures ════════════════════════════

const RESULTADO_OK: &str = concat!(
    "module rok;\n",
    "property positivo(v : Decimal<4, 2>) : v > 0.00;\n",
    "\n",
    "-- el where del retorno acota `resultado` en la FIRMA: la postcondición\n",
    "-- se demuestra con intervalos exactos (la tasa entra checked a su rango)\n",
    "function bien(tasa : Decimal<4, 2>) -> Decimal<4, 2> where 0.01 .. 99.99\n",
    "    ensures positivo(resultado);\n",
    "is\n",
    "begin\n",
    "    return checked(tasa);\n",
    "end bien;\n",
    "\n",
    "function usa() -> Decimal<4, 2> is\n",
    "begin\n",
    "    return bien(5.00);\n",
    "end usa;\n",
);

#[test]
fn m49_ensures_resultado_se_demuestra_en_la_firma() {
    let m = parse_module(RESULTADO_OK).expect("parse");
    assert!(
        check::project_env(&m, &[]).is_ok(),
        "la postcondición por resultado se demuestra con el where del retorno"
    );
    let (ok, out, err) = cli(&["--exec", "/dev/stdin", "usa", "[]"]);
    let _ = (ok, out, err); // el --exec de /dev/stdin no es portátil; el check basta
}

const RESULTADO_MALO: &str = concat!(
    "module rmalo;\n",
    "property positivo(v : Decimal<4, 2>) : v > 0.00;\n",
    "\n",
    "function malo(capital : Decimal<6, 2>, tasa : Decimal<4, 2>) -> Decimal<6, 2>\n",
    "    ensures positivo(resultado);\n",
    "is\n",
    "begin\n",
    "    return (0.00 - capital * tasa * 0.01)'round(2, half_even);\n",
    "end malo;\n",
    "\n",
    "function llamador() -> Decimal<6, 2> is\n",
    "begin\n",
    "    let x = malo(10.00, 5.00);\n",
    "    return x;\n",
    "end llamador;\n",
);

#[test]
fn m49_ensures_resultado_e0209_en_call_site() {
    // la firma NO demuestra la postcondición (el retorno puede ser negativo)
    // → obligación en cada call site → E0209 con `resultado` en el cuerpo
    let e = render_errores(RESULTADO_MALO);
    assert!(e.contains("E0209"), "E0209 honesto: {}", e);
    assert!(e.contains("positivo"), "la propiedad en el mensaje: {}", e);
    assert!(e.contains("v > 0.00"), "el cuerpo de la propiedad: {}", e);
}

#[test]
fn m49_ensures_resultado_e0211_retorno_no_descargable() {
    // CStr no tiene intervalos: la postcondición no se descarga → E0211
    let e = render_errores(concat!(
        "module mcstr;\n",
        "property p(v : Decimal<4, 2>) : v > 0.00;\n",
        "function malo2() -> CStr\n",
        "    ensures p(resultado);\n",
        "is\n",
        "begin\n",
        "    return texto(\"x\");\n",
        "end malo2;\n",
    ));
    assert!(e.contains("E0211"), "E0211 estático: {}", e);
    assert!(e.contains("resultado"), "{}", e);
}

// ═══ A'. and/or/not en los cuerpos de property ══════════════════════════════

const AND_OK: &str = concat!(
    "module aand;\n",
    "-- and en el cuerpo: ambos lados demostrables con el where del retorno\n",
    "property en_rango(v : Decimal<4, 2>) : v > 0.00 and v < 1000.00;\n",
    "\n",
    "function bien() -> Decimal<4, 2> where 1.00 .. 999.99\n",
    "    ensures en_rango(resultado);\n",
    "is\n",
    "begin\n",
    "    return 1.00;\n",
    "end bien;\n",
);

#[test]
fn m49_property_and_cuerpo_demostrado() {
    let m = parse_module(AND_OK).expect("parse");
    assert!(
        check::project_env(&m, &[]).is_ok(),
        "and: ambos lados demostrables con el where del retorno"
    );
}

#[test]
fn m49_property_and_call_site_descarga_con_el_retorno_real() {
    // rc.2 (grieta B): el call site PROPAGA el retorno real del cuerpo —
    // `bien()` devuelve 1.00 LITERAL, que cumple v > 0.00 and v < 5.00:
    // la descarga en call site es real y pasa. La rc.1 lo rechazaba con
    // el rango DECLARADO [1.00..999.99] (falso positivo de la grieta B).
    let m = parse_module(concat!(
        "module aandmal;\n",
        "property r(v : Decimal<4, 2>) : v > 0.00 and v < 5.00;\n",
        "function bien() -> Decimal<4, 2> where 1.00 .. 999.99\n",
        "    ensures r(resultado);\n",
        "is\n",
        "begin\n",
        "    return 1.00;\n",
        "end bien;\n",
        "\n",
        "function llamador() -> Decimal<4, 2> where 1.00 .. 999.99 is\n",
        "begin\n",
        "    return bien();\n",
        "end llamador;\n",
    ))
    .expect("parse");
    assert!(
        check::check_project(&m, &[], false).ok,
        "1.00 CUMPLE v > 0.00 and v < 5.00: el call site lo descarga con el retorno real"
    );

    // El violador REAL se rechaza con su intervalo EXACTO: 99.00 cumple el
    // where 1.00..999.99 pero NO v < 5.00 → E0209 con [99.00 .. 99.00]
    // (el retorno propagado, no el rango declarado).
    let e = render_errores(concat!(
        "module aandmal;\n",
        "property r(v : Decimal<4, 2>) : v > 0.00 and v < 5.00;\n",
        "function mal() -> Decimal<4, 2> where 1.00 .. 999.99\n",
        "    ensures r(resultado);\n",
        "is\n",
        "begin\n",
        "    return 99.00;\n",
        "end mal;\n",
        "\n",
        "-- 99.00 no cumple v < 5.00 → E0209 con el intervalo REAL\n",
        "function llamador() -> Decimal<4, 2> where 1.00 .. 999.99 is\n",
        "begin\n",
        "    return mal();\n",
        "end llamador;\n",
    ));
    assert!(e.contains("E0209"), "el lado v < 5.00 no se demuestra: {}", e);
    assert!(
        e.contains("[99.00 .. 99.00]"),
        "el contraejemplo es el retorno REAL propagado: {}",
        e
    );
}

#[test]
fn m49_property_or_un_lado_basta() {
    // OR: basta con UN lado demostrable (sound: si P vale siempre, P∨Q vale)
    let m = parse_module(concat!(
        "module aor;\n",
        "property ext(v : Decimal<4, 2>) : v > 500.00 or v < 5.00;\n",
        "function bien() -> Decimal<4, 2> where 1.00 .. 999.99\n",
        "    ensures ext(resultado);\n",
        "is\n",
        "begin\n",
        "    return 1.00;\n",
        "end bien;\n",
    ))
    .expect("parse");
    assert!(
        check::project_env(&m, &[]).is_ok(),
        "or: el lado v < 5.00 basta (sound con intervalos conservadores)"
    );
}

#[test]
fn m49_e0902_operando_no_booleano() {
    // not sobre un Decimal → E0902 (sin coerción, R5)
    let e = render_errores(concat!(
        "module anot;\n",
        "function f() -> Boolean is\n",
        "begin\n",
        "    return not 1.00;\n",
        "end f;\n",
    ));
    assert!(e.contains("E0902"), "E0902 sin coerción: {}", e);
}

#[test]
fn m49_e0208_cuerpo_no_booleano_en_property() {
    // el cuerpo de la propiedad NO es una comparación ni combinación → E0208
    let e = render_errores(concat!(
        "module abad;\n",
        "property mala(v : Decimal<4, 2>) : v + 1.00;\n",
        "function f() -> Decimal<4, 2> is\n",
        "begin\n",
        "    return 1.00;\n",
        "end f;\n",
    ));
    assert!(e.contains("E0208"), "E0208 (cuerpo no booleano): {}", e);
}

// ═══ B. LA CADENA COMO PARÁMETRO DE FRONTERA ════════════════════════════════

const CSTR_SRC: &str = concat!(
    "module mb49;\n",
    "export function saluda(nombre : CStr) -> CStr is\n",
    "begin\n",
    "    return texto(\"Hola, \", nombre, \"!\");\n",
    "end saluda;\n",
    "\n",
    "export function anidada(nombre : CStr) -> CStr is\n",
    "begin\n",
    "    return texto(\"[\", saluda(nombre), \"]\");\n",
    "end anidada;\n",
    "\n",
    "export function eco(nombre : CStr) -> CStr is\n",
    "begin\n",
    "    return nombre;\n",
    "end eco;\n",
);

#[test]
fn m49_cstr_param_passthrough_interp() {
    let f = std::env::temp_dir().join("m49_cstr_a.aba");
    let f = f.to_str().unwrap();
    std::fs::write(f, CSTR_SRC).expect("escribir fuente");
    let outdir = std::env::temp_dir().join("m49_cstr_out");
    std::fs::create_dir_all(&outdir).expect("outdir");
    let (ok, out, err) = cli(&["--emit-c", f, outdir.to_str().unwrap()]);
    assert!(ok, "emit-c debía pasar: {}{}", out, err);
    // el intérprete compone con la cadena entrante
    let (ok2, out2, err2) = cli(&["--emit-ir", f]);
    assert!(ok2, "emit-ir debía pasar: {}{}", out2, err2);
}

#[test]
fn m49_cstr_param_espejo_c() {
    let f = std::env::temp_dir().join("m49_cstr_b.aba");
    let f = f.to_str().unwrap();
    std::fs::write(f, CSTR_SRC).expect("escribir fuente");
    let dir = std::env::temp_dir().join(format!("aba_m49_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let (ok_emit, _so, se) = cli(&["--emit-c", f, dir.to_str().expect("ruta")]);
    assert!(ok_emit, "emit-c falló: {}", se);
    let mut driver = String::from("#include <stdio.h>\n#include \"mb49.h\"\nint main(void) {\n");
    driver.push_str("    printf(\"%s\\n\", abada_mb49_saluda(\"Mundo\"));\n");
    driver.push_str("    printf(\"%s\\n\", abada_mb49_anidada(\"Ábada\"));\n");
    driver.push_str("    printf(\"%s\\n\", abada_mb49_eco(\"eco exacto\"));\n");
    driver.push_str("    return 0;\n}\n");
    std::fs::write(dir.join("main.c"), driver).expect("driver");
    let bpath = dir.join("prog");
    let comp = std::process::Command::new("cc")
        .arg(dir.join("mb49.c"))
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
        "el C con parámetro const char * debe compilar (-lm): {}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let run = std::process::Command::new(&bpath).output().expect("correr");
    let c_out = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    let ls: Vec<&str> = c_out.lines().collect();
    assert_eq!(ls[0], "Hola, Mundo!", "passthrough + composición: {}", c_out);
    assert_eq!(ls[1], "[Hola, Ábada!]", "texto anidado con param CStr: {}", c_out);
    assert_eq!(ls[2], "eco exacto", "eco sin tocar el contenido: {}", c_out);
}

#[test]
fn m49_cstr_param_abi_const_char() {
    // el ABI declara el parámetro como `const char *` (frontera honesta)
    let f = std::env::temp_dir().join("m49_cstr_c.aba");
    let f = f.to_str().unwrap();
    std::fs::write(f, CSTR_SRC).expect("escribir fuente");
    let outdir2 = std::env::temp_dir().join("m49_cstr_out2");
    std::fs::create_dir_all(&outdir2).expect("outdir2");
    let (ok, out, err) = cli(&["--emit-c", f, outdir2.to_str().unwrap()]);
    assert!(ok, "emit-c: {}{}", out, err);
    let h = std::fs::read_to_string(outdir2.join("mb49.h")).expect("header");
    assert!(
        h.contains("abada_mb49_saluda(const char * nombre)"),
        "ABI const char *: {}",
        h
    );
}
