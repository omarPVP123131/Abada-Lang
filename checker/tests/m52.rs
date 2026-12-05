//! Batería M52: EL CONTRATO VIAJA — propiedades exportables con el paquete
//! (v0.9.0). La pieza que faltaba sobre M31+M46+M49: el paquete no solo
//! lleva el FUENTE (M46) ni el watermark de assumes (M35) — lleva su
//! CONTRATO (props, ensures, assume) REGISTRADO en el índice, y la
//! inmutabilidad de la versión se extiende AL CONTRATO:
//!
//!   · `pkg publish` computa y registra el contrato (props/ensures del AST
//!     + la marca M35 de assumes — la misma fuente del lock);
//!   · `pkg fetch` VERIFICA el contrato de lo descargado contra el índice
//!     (PKG-E0405: el contrato viaja con la versión y es INMUTABLE);
//!   · `pkg list` muestra el contrato por versión;
//!   · índice LEGADO (pre-M52, sin contrato) se sigue leyendo — sin
//!     garantía, honesto;
//!   · y la postcondición EXPORTADA se descarga EN EL CONSUMIDOR: un call
//!     site que viola la `ensures` del paquete es E0209 con contraejemplo,
//!     aunque el cuerpo de la propiedad viva en OTRO módulo.
//!
//! El oráculo END-TO-END: `publish libfin` (1 propiedad, 1 ensures) →
//! `fetch` en el consumidor → `--exec saldo(1.00, 5.00)` → E0209 con el
//! cuerpo de la propiedad del PAQUETE; `saldo(5.00, 1.00)` → 4.0000000.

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

/// El paquete CON contrato: 1 propiedad + 1 ensures sobre los PARÁMETROS
/// (el patrón `cubre` de M34): el call site del CONSUMIDOR descarga la
/// cláusula con los intervalos REALES de sus argumentos — violarla es
/// E0209 aunque la propiedad viva en el paquete.
const LIBFIN: &str = "module libfin;\n\
property no_negativo (a : Decimal<6, 2>, b : Decimal<6, 2>) : a >= b;\n\
export function saldo (a : Decimal<6, 2>, b : Decimal<6, 2>) -> Decimal<7, 2>\n\
    ensures no_negativo(a, b);\n\
is\n\
begin\n\
    return a - b;\n\
end saldo;\n\
";

/// El paquete CON assume: la marca M35 entra al contrato (assumes: 1).
const LIBAUD: &str = "module libaud;\n\
export function retiene (monto : Decimal<8, 2>) -> Decimal<8, 2>\n\
is\n\
begin\n\
    assume(monto >= 1000.00);\n\
    return monto * 0.10;\n\
end retiene;\n\
";

/// El consumidor genérico: importa libfin del REGISTRO (sin path).
fn main_libfin(cuerpo: &str) -> String {  // cuerpo SIN ';' final
    format!(
        "module main;\n\
import libfin.*;\n\
export function uso () -> Decimal<7, 2> is\n\
begin\n\
    return {};\n\
end uso;\n\
",
        cuerpo
    )
}

fn dir_de(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("abada-m52-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tmpdir");
    d
}

/// Publica `src` como paquete `name@versión` en un registro nuevo.
fn publicar(tag: &str, name: &str, src: &str, version: &str) -> PathBuf {
    let reg = dir_de(&format!("{}-reg", tag));
    let paq = dir_de(&format!("{}-pkg", tag));
    std::fs::write(paq.join(format!("{}.aba", name)), src).expect("módulo");
    std::fs::write(
        paq.join("abada.pkg"),
        format!("{{\"pkg\":\"{}\",\"version\":\"{}\",\"entry\":null,\"deps\":[]}}\n", name, version),
    )
    .expect("manifiesto");
    let (ok, out, err) = cli(&["pkg", "publish", paq.to_str().expect("ruta"), reg.to_str().expect("ruta")]);
    assert!(ok, "el publish debía salir: {}{}", out, err);
    reg
}

/// El consumidor con la dep del registro YA fetchada. Devuelve (cons, ruta_main).
fn consumidor(tag: &str, reg: &PathBuf, version: &str) -> (PathBuf, PathBuf) {
    let cons = dir_de(&format!("{}-cons", tag));
    std::fs::write(cons.join("main.aba"), main_libfin("saldo(5.00, 1.00)")).expect("main");
    std::fs::write(
        cons.join("abada.pkg"),
        format!(
            "{{\"pkg\":\"consumidor\",\"version\":\"0.1.0\",\"entry\":\"main.aba\",\"registry\":\"{}\",\"deps\":[{{\"name\":\"libfin\",\"version\":\"{}\"}}]}}\n",
            reg.to_str().expect("ruta").replace('\\', "/"),
            version
        ),
    )
    .expect("manifiesto del consumidor");
    let (ok, out, err) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(ok, "el fetch debía salir: {}{}", out, err);
    let main = cons.join("main.aba");
    (cons, main)
}

// ─── A. El contrato se REGISTRA en publish ──────────────────────────────────

#[test]
fn m52_publish_registra_el_contrato_en_el_indice() {
    let reg = publicar("contrato", "libfin", LIBFIN, "1.0.0");
    // el stdout declara el contrato
    let paq = dir_de("contrato-out");
    std::fs::write(paq.join("libfin.aba"), LIBFIN).expect("módulo");
    std::fs::write(paq.join("abada.pkg"), "{\"pkg\":\"libfin\",\"version\":\"2.0.0\",\"entry\":null,\"deps\":[]}\n").expect("man");
    let (ok, out, _) = cli(&["pkg", "publish", paq.to_str().expect("ruta"), reg.to_str().expect("ruta")]);
    assert!(ok, "{}", out);
    assert!(
        out.contains("contrato: 1 propiedades, 1 ensures, 0 assume"),
        "el contrato en el publish: {}",
        out
    );
    // el índice registra el contrato en la versión 1.0.0
    let idx = std::fs::read_to_string(reg.join("index.json")).expect("índice");
    assert!(idx.contains("\"props\":1,\"ensures\":1,\"assumes\":0"), "{}", idx);
    // …y en la 2.0.0 (misma fuente, mismo contrato)
    let idx = std::fs::read_to_string(reg.join("index.json")).expect("índice");
    assert_eq!(idx.matches("\"props\":1,\"ensures\":1,\"assumes\":0").count(), 2, "{}", idx);
}

#[test]
fn m52_publish_registra_assumes_en_el_contrato() {
    let reg = publicar("assumes", "libaud", LIBAUD, "1.0.0");
    let idx = std::fs::read_to_string(reg.join("index.json")).expect("índice");
    assert!(idx.contains("\"assumes\":1"), "la marca M35 en el contrato: {}", idx);
}

// ─── B. fetch VERIFICA el contrato (PKG-E0405) ──────────────────────────────

#[test]
fn m52_fetch_verifica_el_contrato() {
    let reg = publicar("verifica", "libfin", LIBFIN, "1.0.0");
    let (cons, _main) = consumidor("verifica", &reg, "1.0.0");
    let (_, out, _) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(
        out.contains("contrato verificado: 1 props, 1 ensures, 0 assume"),
        "el reporte del fetch: {}",
        out
    );
}

#[test]
fn m52_fetch_e0405_si_el_contrato_del_indice_fue_manipulado() {
    let reg = publicar("tamper", "libfin", LIBFIN, "1.0.0");
    // el atacante cambia el contrato del índice SIN tocar el hash: la
    // garantía M46 del hash sigue verde, pero el CONTRATO registrado no
    // coincide con lo que llega → PKG-E0405
    let path = reg.join("index.json");
    let idx = std::fs::read_to_string(&path).expect("índice");
    std::fs::write(&path, idx.replace("\"props\":1", "\"props\":9")).expect("reescritura");
    let cons = dir_de("tamper-cons");
    std::fs::write(cons.join("main.aba"), main_libfin("saldo(5.00, 1.00)")).expect("main");
    std::fs::write(
        cons.join("abada.pkg"),
        format!(
            "{{\"pkg\":\"consumidor\",\"version\":\"0.1.0\",\"entry\":\"main.aba\",\"registry\":\"{}\",\"deps\":[{{\"name\":\"libfin\",\"version\":\"1.0.0\"}}]}}\n",
            reg.to_str().expect("ruta").replace('\\', "/")
        ),
    )
    .expect("manifiesto");
    let (ok, _, err) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(!ok, "el fetch debía fallar con el contrato manipulado");
    assert!(err.contains("PKG-E0405"), "PKG-E0405 honesto: {}", err);
}

#[test]
fn m52_fetch_e0405_si_los_assumes_del_indice_difieren() {
    let reg = publicar("tamper-a", "libaud", LIBAUD, "1.0.0");
    let path = reg.join("index.json");
    let idx = std::fs::read_to_string(&path).expect("índice");
    std::fs::write(&path, idx.replace("\"assumes\":1", "\"assumes\":7")).expect("reescritura");
    let cons = dir_de("tamper-a-cons");
    std::fs::write(cons.join("main.aba"), "module main;\nimport libaud.*;\nexport function uso () -> Decimal<8, 2> is\nbegin\n    return retiene(2000.00);\nend uso;\n").expect("main");
    std::fs::write(
        cons.join("abada.pkg"),
        format!(
            "{{\"pkg\":\"consumidor\",\"version\":\"0.1.0\",\"entry\":\"main.aba\",\"registry\":\"{}\",\"deps\":[{{\"name\":\"libaud\",\"version\":\"1.0.0\"}}]}}\n",
            reg.to_str().expect("ruta").replace('\\', "/")
        ),
    )
    .expect("manifiesto");
    let (ok, _, err) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(!ok, "assumes manipulados debían fallar");
    assert!(err.contains("PKG-E0405"), "{}", err);
}

// ─── C. Compatibilidad con el índice LEGADO (pre-M52) ───────────────────────

/// Un índice con la forma EXACTA pre-M52 (sin contrato) + artefacto válido.
fn registro_legado(tag: &str) -> PathBuf {
    // tag ÚNICO por test: dos llamadas en paralelo al mismo registro se pisan
    // el index.json (leído a medio escribir) — el CI destapó la carrera.
    let reg = publicar(&format!("legado-{}", tag), "libfin", LIBFIN, "1.0.0");
    // reescribir el índice SIN los campos de contrato (los bytes de M46)
    let path = reg.join("index.json");
    let idx = std::fs::read_to_string(&path).expect("índice");
    let limpio = idx
        .replace(",\"props\":1,\"ensures\":1,\"assumes\":0", "")
        .replace(",\"props\":1,\"ensures\":1,\"assumes\":1", "");
    std::fs::write(&path, limpio).expect("índice legado");
    reg
}

#[test]
fn m52_indice_legado_se_lee_y_fetch_no_promete_contrato() {
    let reg = registro_legado("lee");
    let (cons, _) = consumidor("legado-f", &reg, "1.0.0");
    let (ok, out, err) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(ok, "el índice legado se sigue leyendo: {}{}", out, err);
    assert!(!out.contains("contrato verificado"), "sin garantía que no se declaró: {}", out);
    // y list es honesto: "contrato: sin registrar"
    let (ok2, out2, _) = cli(&["pkg", "list", reg.to_str().expect("ruta")]);
    assert!(ok2, "{}", out2);
    assert!(out2.contains("(contrato: sin registrar)"), "{}", out2);
}

#[test]
fn m52_indice_con_contrato_a_medias_es_pkge0402() {
    let reg = registro_legado("medias");
    let path = reg.join("index.json");
    let idx = std::fs::read_to_string(&path).expect("índice");
    // solo props sin ensures/assumes: índice canónico roto
    std::fs::write(&path, idx.replace("\"file\":", "\"props\":3,\"file\":")).expect("índice roto");
    let (ok, _, err) = cli(&["pkg", "list", reg.to_str().expect("ruta")]);
    assert!(!ok, "el contrato a medias NO se acepta");
    assert!(err.contains("PKG-E0402"), "{}", err);
}

// ─── D. list muestra el contrato ────────────────────────────────────────────

#[test]
fn m52_list_muestra_el_contrato() {
    let reg = publicar("list", "libfin", LIBFIN, "1.0.0");
    let (ok, out, _) = cli(&["pkg", "list", reg.to_str().expect("ruta")]);
    assert!(ok, "{}", out);
    assert!(out.contains("(props: 1, ensures: 1, assume: 0)"), "{}", out);
}

// ─── E. La inmutabilidad cubre el CONTRATO ──────────────────────────────────

#[test]
fn m52_republicar_misma_version_con_otro_contrato_es_e0403() {
    let reg = publicar("inm", "libfin", LIBFIN, "1.0.0");
    // misma versión, CONTRATO distinto (una propiedad más) → hash distinto
    // → PKG-E0403 (la inmutabilidad M46 ya cubre el caso — ahora explícito
    // para contratos: no hay re-publicación que "actualice" el contrato)
    let paq = dir_de("inm-pkg");
    std::fs::write(
        paq.join("libfin.aba"),
        "module libfin;\nproperty no_negativo (a : Decimal<6, 2>, b : Decimal<6, 2>) : a >= b;\nproperty techo (a : Decimal<6, 2>) : a <= 100.00;\nexport function saldo (a : Decimal<6, 2>, b : Decimal<6, 2>) -> Decimal<7, 2>\n    ensures no_negativo(a, b);\n    ensures techo(a);\nis\nbegin\n    return a - b;\nend saldo;\n",
    )
    .expect("módulo");
    std::fs::write(paq.join("abada.pkg"), "{\"pkg\":\"libfin\",\"version\":\"1.0.0\",\"entry\":null,\"deps\":[]}\n").expect("man");
    let (ok, _, err) = cli(&["pkg", "publish", paq.to_str().expect("ruta"), reg.to_str().expect("ruta")]);
    assert!(!ok, "la versión es INMUTABLE también para el contrato");
    assert!(err.contains("PKG-E0403"), "{}", err);
}

// ─── F. LA POSTCONDICIÓN EXPORTADA SE DESCARGA EN EL CONSUMIDOR ─────────────

#[test]
fn m52_consumidor_viola_la_postcondicion_del_paquete_e0209() {
    let reg = publicar("e0209", "libfin", LIBFIN, "1.0.0");
    let (_cons, main) = consumidor("e0209", &reg, "1.0.0");
    // la llamada VIOLA la ensures del paquete: saldo(1.00, 5.00) = -4.00
    std::fs::write(&main, main_libfin("saldo(1.00, 5.00)")).expect("main");
    let (ok, _, err) = cli(&["--exec", main.to_str().expect("ruta"), "uso", "[]"]);
    assert!(!ok, "el call site del CONSUMIDOR debe descargar la ensures del PAQUETE");
    assert!(err.contains("E0209"), "E0209 con la propiedad del paquete: {}", err);
    assert!(err.contains("no_negativo"), "la propiedad del paquete en el mensaje: {}", err);
    assert!(err.contains("a ≥ b"), "el CUERPO de la propiedad (viaja inline): {}", err);
}

#[test]
fn m52_consumidor_satisface_la_postcondicion_del_paquete() {
    let reg = publicar("ok", "libfin", LIBFIN, "1.0.0");
    let (_cons, main) = consumidor("ok", &reg, "1.0.0");
    let (ok, out, err) = cli(&["--exec", main.to_str().expect("ruta"), "uso", "[]"]);
    assert!(ok, "saldo(5.00, 1.00) = 4.00 satisface no_negativo: {}{}", out, err);
    assert!(out.contains("4.00"), "el resultado exacto: {}", out);
}

#[test]
fn m52_consumidor_multi_ensures_viola_la_segunda() {
    let reg = publicar("multi", "libfin", LIBFIN, "1.0.0");
    // libfin@1.0.1: dos ensures (no_negativo + techo) — la inmutabilidad
    // obliga a publicar OTRA versión para cambiar el contrato (M52)
    let paq = dir_de("multi-pkg");
    std::fs::write(
        paq.join("libfin.aba"),
        "module libfin;\nproperty no_negativo (a : Decimal<6, 2>, b : Decimal<6, 2>) : a >= b;\nproperty techo (a : Decimal<6, 2>) : a <= 100.00;\nexport function saldo (a : Decimal<6, 2>, b : Decimal<6, 2>) -> Decimal<7, 2>\n    ensures no_negativo(a, b);\n    ensures techo(a);\nis\nbegin\n    return a - b;\nend saldo;\n",
    )
    .expect("módulo");
    std::fs::write(paq.join("abada.pkg"), "{\"pkg\":\"libfin\",\"version\":\"1.0.1\",\"entry\":null,\"deps\":[]}\n").expect("man");
    let (ok, out, _) = cli(&["pkg", "publish", paq.to_str().expect("ruta"), reg.to_str().expect("ruta")]);
    assert!(ok, "{}", out);
    let cons = dir_de("multi-cons");
    std::fs::write(&cons.join("main.aba"), main_libfin("saldo(150.00, 50.00)")).expect("main");
    std::fs::write(
        cons.join("abada.pkg"),
        format!(
            "{{\"pkg\":\"consumidor\",\"version\":\"0.1.0\",\"entry\":\"main.aba\",\"registry\":\"{}\",\"deps\":[{{\"name\":\"libfin\",\"version\":\"1.0.1\"}}]}}\n",
            reg.to_str().expect("ruta").replace('\\', "/")
        ),
    )
    .expect("manifiesto");
    let (okf, outf, _) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(okf, "{}", outf);
    let main = cons.join("main.aba");
    let (ok, _, err) = cli(&["--exec", main.to_str().expect("ruta"), "uso", "[]"]);
    assert!(!ok, "150.00 viola la SEGUNDA cláusula (techo)");
    assert!(err.contains("E0209") && err.contains("techo"), "{}", err);
}

// ─── G. El lock sigue íntegro (M31+M35+M46 intactos bajo M52) ───────────────

#[test]
fn m52_lock_trae_source_registry_y_marca() {
    let reg = publicar("lock", "libaud", LIBAUD, "1.0.0");
    let cons = dir_de("lock-cons");
    std::fs::write(cons.join("main.aba"), "module main;\nimport libaud.*;\nexport function uso () -> Decimal<8, 2> is\nbegin\n    return retiene(2000.00);\nend uso;\n").expect("main");
    std::fs::write(
        cons.join("abada.pkg"),
        format!(
            "{{\"pkg\":\"consumidor\",\"version\":\"0.1.0\",\"entry\":\"main.aba\",\"registry\":\"{}\",\"deps\":[{{\"name\":\"libaud\",\"version\":\"1.0.0\"}}]}}\n",
            reg.to_str().expect("ruta").replace('\\', "/")
        ),
    )
    .expect("manifiesto");
    let (ok, out, err) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(ok, "{}{}", out, err);
    let lock = std::fs::read_to_string(cons.join("abada.lock")).expect("lock");
    assert!(lock.contains("registry:libaud@1.0.0"), "el source del registro: {}", lock);
    assert!(
        lock.contains("\"assumes\":[") && lock.contains("retiene"),
        "el watermark M35 sigue (clave assumes): {}",
        lock
    );
    assert!(out.contains("contrato verificado"), "y el contrato se reporta: {}", out);
}

#[test]
fn m52_version_pin_exacto_se_mantiene_pkg_e0400() {
    let reg = publicar("pin", "libfin", LIBFIN, "1.0.0");
    let cons = dir_de("pin-cons");
    std::fs::write(cons.join("main.aba"), main_libfin("saldo(5.00, 1.00)")).expect("main");
    std::fs::write(
        cons.join("abada.pkg"),
        format!(
            "{{\"pkg\":\"consumidor\",\"version\":\"0.1.0\",\"entry\":\"main.aba\",\"registry\":\"{}\",\"deps\":[{{\"name\":\"libfin\",\"version\":\"9.9.9\"}}]}}\n",
            reg.to_str().expect("ruta").replace('\\', "/")
        ),
    )
    .expect("manifiesto");
    let (ok, _, err) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(!ok, "el pin de versión es EXACTO (M46/M52)");
    assert!(err.contains("PKG-E0400"), "{}", err);
}
