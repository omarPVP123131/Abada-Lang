//! Batería M31: GESTOR DE PAQUETES (O-6) — paquetes de módulos `.aba` con
//! vendor content-addressed y lock determinista, CERO dependencias.
//!
//! Un paquete = `abada.pkg` (manifiesto JSON) + `vendor/` (caché local,
//! un `<nombre>.aba` por dep) + `abada.lock` (resolución FIRMADA por
//! contenido: huella FNV-1a 64 por dep). La INTEGRACIÓN con el lenguaje:
//! cuando un import no encuentra hermano directo, `link::discover_deps`
//! busca `vendor/<nombre>.aba` caminando hacia arriba (máx 4) — los
//! vendidos participan de la clausura como cualquier módulo (y el LSP
//! hereda la resolución).
//!
//! Errores del gestor (prefijo estable, documentados en RFC-0003):
//! PKG-E0100 (manifiesto/dep ausente) · PKG-E0101 (nombre ≠ module) ·
//! PKG-E0102 (dep no parsea) · PKG-E0103 (lock malformado) ·
//! PKG-E0200 (vendor manipulado) · PKG-E0201 (lock ausente) ·
//! PKG-E0300 (el proyecto no verifica tras la vendorización).
//!
//! E2E sobre el binario real: cada test es un flujo de paquete completo.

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
    let d = std::env::temp_dir().join(format!("aba_m31_{}_{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("dir");
    d
}

// duplica es HONESTO: x + x infiere Decimal<5, 2> (el +1 de acarreo del
// presupuesto) — el checker lo exige y el --exec verifica deps standalone.
const HELPER: &str = "module helper;\ntype Monto = Decimal<4, 2>;\nexport function duplica(x : Monto) -> Decimal<5, 2> is\nbegin\n    return x + x;\nend duplica;\n";
const MAIN: &str = "module main;\nimport helper.*;\ntype Monto = Decimal<4, 2>;\nexport function usa() -> Decimal<5, 2> is\nbegin\n    return duplica(2.50);\nend usa;\n";

fn paquete(tag: &str, entry: Option<&str>) -> PathBuf {
    let dir = dir_de(tag);
    std::fs::create_dir_all(dir.join("lib")).expect("lib");
    std::fs::write(dir.join("lib/helper.aba"), HELPER).expect("helper");
    let entry_json = match entry {
        Some(e) => format!("\"{}\"", e),
        None => "null".to_string(),
    };
    let man = format!(
        "{{\n  \"pkg\": \"demo\",\n  \"version\": \"1.0.0\",\n  \"entry\": {},\n  \"deps\": [ {{ \"name\": \"helper\", \"version\": \"1.0.0\", \"path\": \"lib/helper.aba\" }} ]\n}}\n",
        entry_json
    );
    std::fs::write(dir.join("abada.pkg"), man).expect("manifiesto");
    dir
}

// ─── A. La huella de contenido ───────────────────────────────────────────────

#[test]
fn m31_fnv1a64_vector_y_estabilidad() {
    use abada_checker::tools::pkg::fnv1a64;
    // offset basis: la cadena vacía ES el estado inicial de FNV-1a 64
    assert_eq!(fnv1a64(""), "fnv64:cbf29ce484222325");
    // estable byte a byte y distinto por un carácter
    let a = fnv1a64("module helper;");
    assert_eq!(a, fnv1a64("module helper;"));
    assert_ne!(a, fnv1a64("module helper; "));
}

// ─── B. El manifiesto ────────────────────────────────────────────────────────

#[test]
fn m31_manifiesto_invalido_es_pkg_e0100() {
    use abada_checker::tools::pkg::read_manifest;
    let dir = dir_de("man");
    assert!(read_manifest(&dir).unwrap_err().contains("PKG-E0100"));
    std::fs::write(dir.join("abada.pkg"), "{ no es json }").expect("pkg");
    assert!(read_manifest(&dir).unwrap_err().contains("PKG-E0100"));
    std::fs::write(dir.join("abada.pkg"), "{\"pkg\":\"x\",\"deps\":[{\"path\":\"a.aba\"}]}").expect("pkg");
    let err = read_manifest(&dir).unwrap_err();
    assert!(err.contains("PKG-E0100") && err.contains("name"), "{}", err);
}

// ─── C. Install: vendorizar + lock determinista ──────────────────────────────

#[test]
fn m31_init_crea_esqueleto() {
    let dir = dir_de("init");
    let (ok, out, _) = cli(&["pkg", "init", dir.to_str().expect("ruta")]);
    assert!(ok, "{}", out);
    assert!(dir.join("abada.pkg").exists(), "manifiesto");
    assert!(dir.join("vendor").exists(), "vendor/");
    // init dos veces es error (no pisa)
    let (ok2, _, err2) = cli(&["pkg", "init", dir.to_str().expect("ruta")]);
    assert!(!ok2 && err2.contains("PKG-E0100"), "{}", err2);
}

#[test]
fn m31_install_vendoriza_y_lock_es_determinista() {
    let dir = paquete("inst", None);
    let (ok, out, err) = cli(&["pkg", "install", dir.to_str().expect("ruta")]);
    assert!(ok, "{}{}", out, err);
    assert!(out.contains("vendida: helper"), "{}", out);
    assert!(out.contains("fnv64:"), "huella en el reporte: {}", out);
    assert!(dir.join("vendor/helper.aba").exists(), "el vendido");
    let lock = std::fs::read_to_string(dir.join("abada.lock")).expect("lock");
    assert!(lock.contains("\"name\":\"helper\""), "{}", lock);
    assert!(lock.contains("fnv64:cbf29ce484222325") == false, "el lock NO trae la huella vacía");
    // determinismo: la misma entrada produce los MISMOS bytes
    let lock1 = lock.clone();
    let (ok2, _, err2) = cli(&["pkg", "install", dir.to_str().expect("ruta")]);
    assert!(ok2, "{}", err2);
    let lock2 = std::fs::read_to_string(dir.join("abada.lock")).expect("lock");
    assert_eq!(lock1, lock2, "el lock es reproducible byte a byte");
}

#[test]
fn m31_install_negativos() {
    // (1) la dep declara un module que no coincide
    let dir = paquete("neg1", None);
    std::fs::write(dir.join("lib/helper.aba"), HELPER.replace("module helper;", "module otro;"))
        .expect("helper");
    let (_, _, err) = cli(&["pkg", "install", dir.to_str().expect("ruta")]);
    assert!(err.contains("PKG-E0101"), "{}", err);
    // (2) la dep no parsea
    let dir2 = paquete("neg2", None);
    std::fs::write(dir2.join("lib/helper.aba"), "module helper;\nfunction f( -> Decimal<4, 2> is\nend f;\n")
        .expect("helper");
    let (_, _, err2) = cli(&["pkg", "install", dir2.to_str().expect("ruta")]);
    assert!(err2.contains("PKG-E0102"), "{}", err2);
    // (3) la dep apunta a un archivo ausente
    let dir3 = paquete("neg3", None);
    std::fs::remove_file(dir3.join("lib/helper.aba")).expect("borrar");
    let (_, _, err3) = cli(&["pkg", "install", dir3.to_str().expect("ruta")]);
    assert!(err3.contains("PKG-E0100"), "{}", err3);
}

// ─── D. Verify: hashes íntegros + proyecto verifica ──────────────────────────

#[test]
fn m31_verify_verde_y_manipulacion_detectada() {
    let dir = paquete("ver", Some("main.aba"));
    std::fs::write(dir.join("main.aba"), MAIN).expect("main");
    let (ok, out, err) = cli(&["pkg", "install", dir.to_str().expect("ruta")]);
    assert!(ok, "{}{}", out, err);
    let (ok2, out2, err2) = cli(&["pkg", "verify", dir.to_str().expect("ruta")]);
    assert!(ok2, "{}{}", out2, err2);
    assert!(out2.contains("hash íntegro"), "{}", out2);
    assert!(out2.contains("proyecto verifica"), "el entry corre el check: {}", out2);
    // manipulación del vendido → PKG-E0200 con AMBAS huellas
    std::fs::write(dir.join("vendor/helper.aba"), HELPER.replace("x + x;", "x - x;")).expect("vandal");
    let (ok3, _, err3) = cli(&["pkg", "verify", dir.to_str().expect("ruta")]);
    assert!(!ok3 && err3.contains("PKG-E0200"), "{}", err3);
    assert!(err3.contains("lock") && err3.contains("vendor"), "contraejemplo: {}", err3);
    // lock ausente → PKG-E0201
    std::fs::remove_file(dir.join("abada.lock")).expect("borrar lock");
    let (ok4, _, err4) = cli(&["pkg", "verify", dir.to_str().expect("ruta")]);
    assert!(!ok4 && err4.contains("PKG-E0201"), "{}", err4);
}

#[test]
fn m31_verify_entry_roto_es_pkg_e0300() {
    let dir = paquete("entry", Some("main.aba"));
    // el main LLAMA a una función que el vendido no exporta
    std::fs::write(dir.join("main.aba"), MAIN.replace("duplica(2.50)", "inexistente(2.50)"))
        .expect("main");
    let (ok, _, _) = cli(&["pkg", "install", dir.to_str().expect("ruta")]);
    assert!(ok, "install no verifica el proyecto");
    let (ok2, _, err2) = cli(&["pkg", "verify", dir.to_str().expect("ruta")]);
    assert!(!ok2 && err2.contains("PKG-E0300"), "{}", err2);
}

// ─── E. La integración con el lenguaje: el vendor ES la clausura ─────────────

#[test]
fn m31_el_proyecto_verifica_solo_con_vendor() {
    let dir = paquete("link", None);
    let (ok, _, err) = cli(&["pkg", "install", dir.to_str().expect("ruta")]);
    assert!(ok, "{}", err);
    // main SIN hermano: la única resolución posible es vendor/
    std::fs::write(dir.join("main.aba"), MAIN).expect("main");
    let (ok2, out2, _) = cli(&[dir.join("main.aba").to_str().expect("ruta")]);
    assert!(ok2, "el vendido participa de la clausura");
    assert!(out2.contains("[OK"), "{}", out2);
    // y el oráculo exacto via --exec (duplica(2.50) = 2.50 + 2.50)
    let (ok3, out3, _) = cli(&[
        "--exec",
        dir.join("main.aba").to_str().expect("ruta"),
        "usa",
        "",
    ]);
    assert!(ok3, "{}", out3);
    assert_eq!(out3.trim(), "5.00", "oráculo EXACTO: {}", out3);
}

#[test]
fn m31_sin_hermano_ni_vendor_es_e0100_honesto() {
    let dir = dir_de("e0100");
    std::fs::write(dir.join("main.aba"), MAIN).expect("main");
    let (ok, out, _) = cli(&[dir.join("main.aba").to_str().expect("ruta")]);
    assert!(!ok);
    // los diagnósticos del checker van a STDOUT (run_files)
    assert!(out.contains("E0100"), "{}", out);
    assert!(out.contains("vendor/"), "el mensaje menciona la búsqueda en vendor/: {}", out);
}
