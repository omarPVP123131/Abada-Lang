//! Batería M30: I/O DE DATOS ESTRUCTURADA — `leer_csv<D, F>("ruta", R, C)`.
//!
//! El CSV externo entra EXACTO: cada celda se parsea a mantisa/escala
//! (`[+|-] dígitos [. dígitos]`, SIN exponente — el dato externo jamás
//! viaja en flotante) y se alinea a la escala declarada. El parser del
//! intérprete (`interp::leer_csv`) y del C emitido (`aba_leer_csv` en el
//! preamble) son ESPEJO — decisión documentada del MVP (testing
//! diferencial M2).
//!
//! Regla de TIPO: la ruta y las dims son CONSTANTES de compilación
//! (solo literales — el IR las lleva como payload); el INTERVALO del
//! resultado es el presupuesto COMPLETO del elemento (los datos externos
//! no son confiables): una anotación con `where` estrecho difiere de la
//! inferencia → E0205 (R10: lo que el compilador sabe no se reescribe).
//! En runtime el archivo que no cuadra (dims, formato, presupuesto) es
//! E0802 — nuevo código de datos externos.
//!
//! Frentes: A. el checker (regla de tipo y sus errores), B. el parser
//! exacto de celdas, C. e2e por CLI (oráculo exacto + E0802 en runtime),
//! D. el backend C emite el helper espejo.

use abada_checker::app::check;
use abada_checker::domain::diag::DiagCode;
use abada_checker::ir::interp::parse_celda;
use abada_checker::syntax::parse_module;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");

fn check_src(src: &str) -> abada_checker::app::check::CheckOutcome {
    let m = parse_module(src).expect("el módulo debía parsear");
    check::check_project(&m, &[], false)
}

const OK: &str = "module cargador;\ntype Lectura = Decimal<8, 3>;\nfunction total() -> Decimal<12, 3> is\nbegin\n    let m : Matrix<4, 2, Lectura> = leer_csv<8, 3>(\"examples/datos.csv\", 4, 2);\n    return sum(m);\nend total;\n";

// ─── A. El checker: regla de tipo ────────────────────────────────────────────

#[test]
fn m30_leer_csv_verifica_con_presupuesto_completo() {
    let out = check_src(OK);
    assert!(out.ok, "leer_csv con tipos sin where debía verificar: {:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
}

#[test]
fn m30_genéricos_imposibles_son_e0101() {
    let src = OK.replace("leer_csv<8, 3>", "leer_csv<3, 8>");
    let out = check_src(&src);
    assert!(!out.ok);
    assert_eq!(out.diags[0].code, DiagCode::E0101, "F > D: {}", out.diags[0].render());
}

#[test]
fn m30_la_ruta_debe_ser_constante() {
    let src = "module n;\nfunction f() -> Decimal<12, 3> is\nbegin\n    let p : CStr = \"x.csv\";\n    let m : Matrix<4, 2, Decimal<8, 3>> = leer_csv<8, 3>(p, 4, 2);\n    return sum(m);\nend f;\n";
    let out = check_src(src);
    assert!(!out.ok);
    assert_eq!(out.diags[0].code, DiagCode::E9990, "{}", out.diags[0].render());
}

#[test]
fn m30_las_dims_deben_ser_constantes() {
    let src = "module n;\nfunction f(n : Decimal<4, 0>) -> Decimal<12, 3> is\nbegin\n    let m : Matrix<4, 2, Decimal<8, 3>> = leer_csv<8, 3>(\"x.csv\", n, 2);\n    return sum(m);\nend f;\n";
    let out = check_src(src);
    assert!(!out.ok);
    assert_eq!(out.diags[0].code, DiagCode::E9990, "{}", out.diags[0].render());
}

#[test]
fn m30_contrato_estrecho_es_e0205_datos_no_fingen() {
    // la anotación con `where` 0..500 difiere de la inferencia (presupuesto
    // COMPLETO ±9999.999): R10 — lo que el compilador sabe no se reescribe.
    let src = "module n;\ntype Acotado = Decimal<8, 3> where 0.0 .. 500.000;\nfunction f() -> Decimal<12, 3> is\nbegin\n    let m : Matrix<4, 2, Acotado> = leer_csv<8, 3>(\"x.csv\", 4, 2);\n    return sum(m);\nend f;\n";
    let out = check_src(src);
    assert!(!out.ok, "los datos cargados no pueden fingir un contrato");
    assert_eq!(out.diags[0].code, DiagCode::E0205, "{}", out.diags[0].render());
}

// ─── B. El parser exacto de celdas ───────────────────────────────────────────

#[test]
fn m30_celda_exacta_mantisa_y_escala() {
    assert_eq!(parse_celda("1.500", 8, 3).expect("1.500"), 1500);
    assert_eq!(parse_celda("-0.750", 8, 3).expect("-0.750"), -750);
    assert_eq!(parse_celda("+2.250", 8, 3).expect("+2.250"), 2250);
    assert_eq!(parse_celda("  3.125  ", 8, 3).expect("espacios"), 3125);
    assert_eq!(parse_celda("10", 8, 3).expect("sin punto"), 10000);
    assert_eq!(parse_celda("0.000", 8, 3).expect("cero"), 0);
    assert_eq!(parse_celda("99999.999", 8, 3).expect("borde exacto"), 99999999);
    assert_eq!(parse_celda("-99999.999", 8, 3).expect("borde negativo"), -99999999);
}

#[test]
fn m30_celda_rechazos() {
    // escala de la celda excede la declarada
    assert!(parse_celda("1.0001", 8, 3).is_err(), "F de la celda > F declarada");
    // presupuesto: Decimal<8,3> admite 5 enteros — 6 se salen
    assert!(parse_celda("100000.000", 8, 3).is_err(), "6 enteros no caben en D=8");
    assert!(parse_celda("10000.000", 8, 3).is_ok(), "5 enteros caben");
    // no es un decimal exacto: exponente, basura, vacía, solo signo
    assert!(parse_celda("1e5", 8, 3).is_err(), "sin exponentes");
    assert!(parse_celda("1.5f64", 8, 3).is_err());
    assert!(parse_celda("", 8, 3).is_err());
    assert!(parse_celda("-", 8, 3).is_err());
    assert!(parse_celda("..5", 8, 3).is_err());
}

// ─── C. e2e por CLI: oráculo exacto + E0802 en runtime ───────────────────────

const CSV: &str = "1.500,2.250\n-0.750,3.125\n10.000,20.500\n0.125,-1.875\n";
// suma exacta: 34.875

fn e2e_dir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("aba_m30_{}_{}", tag, std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    dir
}

#[test]
fn m30_e2e_oraculo_exacto() {
    let dir = e2e_dir("ok");
    let csv = dir.join("datos.csv");
    std::fs::write(&csv, CSV).expect("csv");
    // la ruta es constante de compilación: se INCORPORA al fuente
    let src = format!(
        "module e2e;\ntype L = Decimal<8, 3>;\nfunction total() -> Decimal<12, 3> is\nbegin\n    let m : Matrix<4, 2, L> = leer_csv<8, 3>(\"{}\", 4, 2);\n    return sum(m);\nend total;\n",
        csv.display().to_string().replace('\\', "/")
    );
    let aba = dir.join("e2e.aba");
    std::fs::write(&aba, src).expect("aba");
    let out = std::process::Command::new(BIN)
        .arg("--exec")
        .arg(aba.to_str().expect("ruta"))
        .arg("total")
        .arg("")
        .output()
        .expect("invocar CLI");
    assert!(out.status.success(), "exit 0: {}", String::from_utf8_lossy(&out.stderr));
    let stdout = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    assert_eq!(stdout.trim(), "34.875", "oráculo EXACTO: {}", stdout);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m30_e2e_el_corpus_del_repo() {
    // examples/cargador.aba + examples/datos.csv (CWD = raíz del repo)
    let out = std::process::Command::new(BIN)
        .current_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/.."))
        .arg("--exec")
        .arg("examples/cargador.aba")
        .arg("total")
        .arg("")
        .output()
        .expect("invocar CLI");
    assert!(out.status.success());
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), "34.875");
}

#[test]
fn m30_e2e_dims_que_no_cuadran_es_e0802() {
    let dir = e2e_dir("dims");
    let csv = dir.join("corto.csv"); // 3 filas, se declararon 4
    std::fs::write(&csv, "1.000,2.000\n3.000,4.000\n5.000,6.000\n").expect("csv");
    let src = format!(
        "module n;\ntype L = Decimal<8, 3>;\nfunction total() -> Decimal<12, 3> is\nbegin\n    let m : Matrix<4, 2, L> = leer_csv<8, 3>(\"{}\", 4, 2);\n    return sum(m);\nend total;\n",
        csv.display().to_string().replace('\\', "/")
    );
    let aba = dir.join("n.aba");
    std::fs::write(&aba, &src).expect("aba");
    let out = std::process::Command::new(BIN)
        .arg("--exec")
        .arg(aba.to_str().expect("ruta"))
        .arg("total")
        .arg("")
        .output()
        .expect("invocar CLI");
    assert!(!out.status.success(), "dims que no cuadran deben fallar");
    let stderr = String::from_utf8_lossy(&out.stderr);
    assert!(stderr.contains("E0802"), "código de datos externos: {}", stderr);
    assert!(stderr.contains("3 filas"), "contraejemplo en el error: {}", stderr);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m30_e2e_celda_fuera_de_presupuesto_y_formato() {
    let dir = e2e_dir("presu");
    let csv = dir.join("grande.csv");
    std::fs::write(&csv, "99999999.999,0.000\n0.000,0.000\n0.000,0.000\n0.000,0.000\n").expect("csv");
    let src = format!(
        "module n;\ntype L = Decimal<8, 3>;\nfunction total() -> Decimal<12, 3> is\nbegin\n    let m : Matrix<4, 2, L> = leer_csv<8, 3>(\"{}\", 4, 2);\n    return sum(m);\nend total;\n",
        csv.display().to_string().replace('\\', "/")
    );
    let aba = dir.join("n.aba");
    std::fs::write(&aba, &src).expect("aba");
    let out = std::process::Command::new(BIN)
        .arg("--exec")
        .arg(aba.to_str().expect("ruta"))
        .arg("total")
        .arg("")
        .output()
        .expect("invocar CLI");
    assert!(!out.status.success());
    assert!(
        String::from_utf8_lossy(&out.stderr).contains("E0802"),
        "presupuesto excedido es E0802"
    );
    // celda con formato no decimal ("1e5" — el dato externo jamás en flotante)
    let csv2 = dir.join("mal.csv");
    std::fs::write(&csv2, "1e5,0.000\n0.000,0.000\n0.000,0.000\n0.000,0.000\n").expect("csv");
    let src2 = src.replace("grande.csv", "mal.csv");
    let aba2 = dir.join("n2.aba");
    std::fs::write(&aba2, src2).expect("aba");
    let out2 = std::process::Command::new(BIN)
        .arg("--exec")
        .arg(aba2.to_str().expect("ruta"))
        .arg("total")
        .arg("")
        .output()
        .expect("invocar CLI");
    assert!(!out2.status.success());
    assert!(
        String::from_utf8_lossy(&out2.stderr).contains("E0802"),
        "celda no decimal es E0802"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── D. El backend C emite el helper espejo ──────────────────────────────────

#[test]
fn m30_backend_c_emite_aba_leer_csv() {
    let dir = e2e_dir("emitc");
    let csv = dir.join("datos.csv");
    std::fs::write(&csv, CSV).expect("csv");
    let src = format!(
        "module e;\ntype L = Decimal<8, 3>;\nfunction total() -> Decimal<12, 3> is\nbegin\n    let m : Matrix<4, 2, L> = leer_csv<8, 3>(\"{}\", 4, 2);\n    return sum(m);\nend total;\n",
        csv.display().to_string().replace('\\', "/")
    );
    let aba = dir.join("e.aba");
    std::fs::write(&aba, src).expect("aba");
    let out = std::process::Command::new(BIN)
        .arg("--emit-c")
        .arg(aba.to_str().expect("ruta"))
        .output()
        .expect("invocar CLI");
    assert!(out.status.success());
    let c = String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n");
    assert!(c.contains("aba_leer_csv"), "el helper espejo va en el preamble: {}", c.len());
    assert!(c.contains("fopen"), "lee el archivo en runtime");
    assert!(c.contains("E0802"), "el abort reporta datos externos");
    let _ = std::fs::remove_dir_all(&dir);
}
