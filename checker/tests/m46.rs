//! Batería M46: EL REGISTRO REMOTO DE PAQUETES (v0.6.4) — la capa que
//! faltaba sobre el gestor M31: un DIRECTORIO que actúa como remoto
//! (git-push-a-una-ruta, CERO dependencias) con índice determinista
//! (BTreeMap → bytes reproducibles) y artefacto `abapkg-v1` que VIAJA con
//! el fuente y la cadena de suministro dentro.
//!
//! Las reglas del registro (las de crates.io, demostradas):
//!   · la versión es INMUTABLE — re-publicar exige el MISMO hash
//!     (idempotente, no reescribe) o es PKG-E0403;
//!   · el registro NO PUEDE MENTIR — el contenido del artefacto se
//!     re-hachea contra el índice (PKG-E0404 si difiere);
//!   · el nombre es el módulo — `module <pkg>;` exacto (PKG-E0101);
//!   · la resolución es AUDITABLE — el lock M31 queda con
//!     `source: "registry:<n>@<v>"` y el watermark de assumes M35 viaja.
//!
//! El oráculo END-TO-END: `pkg publish geometria` → `pkg fetch` en el
//! consumidor → `pkg verify` (hash íntegro + proyecto verifica) →
//! `--exec` del entry que importa `geometria.*` → 24.000000 EXACTO: el
//! módulo publicado, descargado y vendido corre el MISMO pipeline
//! verificado que cualquier módulo hermano.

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

/// El módulo publicado: aritmética exacta pura (el cierre COMPLETO se
/// verifica al fetch/verify — area_rect con dígitos justos y todo).
const GEOMETRIA: &str = "module geometria;\n\
export function area_rect (a : Decimal<6, 2>, b : Decimal<6, 2>) -> Decimal<13, 4> is\n\
begin\n\
    return a * b;\n\
end area_rect;\n\
export function volumen (a : Decimal<6, 2>, b : Decimal<6, 2>, c : Decimal<6, 2>) -> Decimal<20, 6> is\n\
begin\n\
    return a * b * c;\n\
end volumen;\n";

/// El consumidor: importa el paquete DEL REGISTRO y usa volumen.
const MAIN: &str = "module main;\n\
import geometria.*;\n\
export function uso () -> Decimal<20, 6> is\n\
begin\n\
    return volumen(2.00, 3.00, 4.00);\n\
end uso;\n";

fn dir_de(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("abada-m46-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tmpdir");
    d
}

/// El mundo M46 completo: (registro, paquete, consumidor) con el paquete
/// YA publicado (versión "1.0.0") y el consumidor declarándolo como dep
/// de REGISTRO (sin "path") con el campo "registry" en el manifiesto.
fn mundo(tag: &str) -> (PathBuf, PathBuf, PathBuf) {
    let reg = dir_de(&format!("{}-reg", tag));
    let paq = dir_de(&format!("{}-pkg", tag));
    let cons = dir_de(&format!("{}-cons", tag));
    std::fs::write(paq.join("geometria.aba"), GEOMETRIA).expect("módulo");
    std::fs::write(
        paq.join("abada.pkg"),
        "{\"pkg\":\"geometria\",\"version\":\"1.0.0\",\"entry\":null,\"deps\":[]}\n",
    )
    .expect("manifiesto");
    let (ok, out, err) = cli(&["pkg", "publish", paq.to_str().expect("ruta"), reg.to_str().expect("ruta")]);
    assert!(ok, "el publish inicial debía salir: {}{}", out, err);
    std::fs::write(cons.join("main.aba"), MAIN).expect("main");
    std::fs::write(
        cons.join("abada.pkg"),
        format!(
            "{{\"pkg\":\"consumidor\",\"version\":\"0.1.0\",\"entry\":\"main.aba\",\"registry\":\"{}\",\"deps\":[{{\"name\":\"geometria\",\"version\":\"1.0.0\"}}]}}\n",
            reg.to_str().expect("ruta").replace('\\', "/")
        ),
    )
    .expect("manifiesto del consumidor");
    (reg, paq, cons)
}

// ─── A. publish: el índice determinista y la inmutabilidad ────────────────────

#[test]
fn m46_publish_crea_indice_y_artefacto() {
    let (reg, paq, _cons) = mundo("pub");
    // el índice existe con el formato canónico y el artefacto viaja
    let idx = std::fs::read_to_string(reg.join("index.json")).expect("índice");
    assert!(idx.contains("\"format\":\"abada-registry-v1\""), "{}", idx);
    assert!(
        idx.contains("\"hash\":\"fnv64:") && idx.contains("pkgs/geometria@1.0.0.abapkg"),
        "{}",
        idx
    );
    let arte = reg.join("pkgs").join("geometria@1.0.0.abapkg");
    let art = std::fs::read_to_string(&arte).expect("artefacto");
    assert!(art.contains("\"format\":\"abapkg-v1\""), "{}", art);
    assert!(art.contains("module geometria"), "el fuente VIAJA en el artefacto: {}", art);
    // re-publicar IDÉNTICO es idempotente y NO reescribe (bytes estables)
    let antes = std::fs::read(&arte).expect("bytes antes");
    let (ok, out, _) = cli(&["pkg", "publish", paq.to_str().expect("ruta"), reg.to_str().expect("ruta")]);
    assert!(ok, "re-publicar idéntico debía salir: {}", out);
    assert!(out.contains("ya publicada"), "{}", out);
    assert!(out.contains("INMUTABLE"), "{}", out);
    let despues = std::fs::read(&arte).expect("bytes después");
    assert_eq!(antes, despues, "el artefacto NO se reescribe (hash idéntico)");
    // el índice tampoco cambia
    let idx2 = std::fs::read_to_string(reg.join("index.json")).expect("índice 2");
    assert_eq!(idx, idx2, "el índice es estable");
}

#[test]
fn m46_e0403_la_version_es_inmutable() {
    let (reg, paq, _cons) = mundo("e0403");
    // mismo paquete, misma versión, OTRO contenido → la versión es inmutable
    let roto = GEOMETRIA.replace("return a * b;", "return b * a;");
    std::fs::write(paq.join("geometria.aba"), roto).expect("módulo roto");
    let (ok, _, err) = cli(&["pkg", "publish", paq.to_str().expect("ruta"), reg.to_str().expect("ruta")]);
    assert!(!ok, "re-publicar con OTRO hash debía fallar");
    assert!(err.contains("PKG-E0403"), "{}", err);
    assert!(err.contains("INMUTABLE"), "{}", err);
    // y con versión NUEVA sí sale (el historial crece, no se reescribe)
    std::fs::write(
        paq.join("abada.pkg"),
        "{\"pkg\":\"geometria\",\"version\":\"1.0.1\",\"entry\":null,\"deps\":[]}\n",
    )
    .expect("manifiesto 1.0.1");
    let (ok2, out2, err2) = cli(&["pkg", "publish", paq.to_str().expect("ruta"), reg.to_str().expect("ruta")]);
    assert!(ok2, "1.0.1 debía publicar: {}{}", out2, err2);
    assert!(out2.contains("2 versión(es)"), "{}", out2);
}

#[test]
fn m46_e0101_el_modulo_lleva_el_nombre_del_paquete() {
    let reg = dir_de("e0101-reg");
    let paq = dir_de("e0101-pkg");
    std::fs::write(paq.join("geometria.aba"), "module otra_cosa;\nexport function f () -> Decimal<4, 2> is begin return 1.00; end f;\n").expect("módulo");
    std::fs::write(
        paq.join("abada.pkg"),
        "{\"pkg\":\"geometria\",\"version\":\"1.0.0\",\"entry\":null,\"deps\":[]}\n",
    )
    .expect("manifiesto");
    let (ok, _, err) = cli(&["pkg", "publish", paq.to_str().expect("ruta"), reg.to_str().expect("ruta")]);
    assert!(!ok, "module otra_cosa ≠ paquete geometria");
    assert!(err.contains("PKG-E0101"), "{}", err);
}

#[test]
fn m46_e0100_publicar_sin_modulo() {
    let reg = dir_de("e0100-reg");
    let paq = dir_de("e0100-pkg");
    std::fs::write(
        paq.join("abada.pkg"),
        "{\"pkg\":\"fantasma\",\"version\":\"1.0.0\",\"entry\":null,\"deps\":[]}\n",
    )
    .expect("manifiesto");
    let (ok, _, err) = cli(&["pkg", "publish", paq.to_str().expect("ruta"), reg.to_str().expect("ruta")]);
    assert!(!ok, "sin fantasma.aba no hay nada que publicar");
    assert!(err.contains("PKG-E0100"), "{}", err);
    assert!(err.contains("módulo"), "{}", err);
}

// ─── B. fetch → verify → exec: el oráculo END-TO-END ──────────────────────────

#[test]
fn m46_fetch_verify_y_exec_end_to_end() {
    let (_reg, _paq, cons) = mundo("e2e");
    // fetch: el módulo viene del registro y el lock habla su procedencia
    let (ok, out, err) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(ok, "fetch debía salir: {}{}", out, err);
    assert!(out.contains("del registro: geometria@1.0.0"), "{}", out);
    let vendido = cons.join("vendor").join("geometria.aba");
    assert!(vendido.exists(), "el vendor debe tener el módulo");
    let lock = std::fs::read_to_string(cons.join("abada.lock")).expect("lock");
    assert!(
        lock.contains("\"source\":\"registry:geometria@1.0.0\""),
        "la procedencia del REGISTRO queda firmada: {}",
        lock
    );
    // verify: hash íntegro + el PROYECTO completo verifica con el vendido
    let (ok2, out2, err2) = cli(&["pkg", "verify", cons.to_str().expect("ruta")]);
    assert!(ok2, "verify debía salir: {}{}", out2, err2);
    assert!(out2.contains("hash íntegro"), "{}", out2);
    assert!(out2.contains("proyecto verifica"), "{}", out2);
    // END-TO-END: el módulo DEL REGISTRO corre el pipeline completo
    let (ok3, out3, err3) = cli(&[
        "--exec",
        cons.join("main.aba").to_str().expect("ruta"),
        "uso",
        "[]",
    ]);
    assert!(ok3, "el exec del módulo descargado debía correr: {}{}", out3, err3);
    assert_eq!(out3.strip_suffix('\n').unwrap_or(&out3), "24.000000");
}

#[test]
fn m46_e0404_el_registro_no_puede_mentir() {
    let (reg, _paq, cons) = mundo("e0404");
    // se manipula el ARTEFACTO (el índice queda igual) → el hash no cuadra
    let arte = reg.join("pkgs").join("geometria@1.0.0.abapkg");
    let art = std::fs::read_to_string(&arte).expect("artefacto");
    assert!(art.contains("a * b"), "la cadena debía estar en el artefacto");
    std::fs::write(&arte, art.replace("a * b", "a + b")).expect("tamper");
    let (ok, _, err) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(!ok, "el registro NO puede mentir");
    assert!(err.contains("PKG-E0404"), "{}", err);
    assert!(err.contains("manipulado"), "{}", err);
    assert!(err.contains("≠ índice"), "{}", err);
    // y el índice apuntando a un archivo BORRADO también es manipulación
    std::fs::remove_file(&arte).expect("borrar artefacto");
    let (ok2, _, err2) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(!ok2, "el índice no puede apuntar al vacío");
    assert!(err2.contains("PKG-E0404"), "{}", err2);
}

#[test]
fn m46_e0400_version_ausente_con_ayuda_de_versiones() {
    let (_reg, _paq, cons) = mundo("e0400");
    let man = std::fs::read_to_string(cons.join("abada.pkg")).expect("manifiesto");
    std::fs::write(cons.join("abada.pkg"), man.replace("\"version\":\"1.0.0\"", "\"version\":\"9.9.9\""))
        .expect("manifiesto 9.9.9");
    let (ok, _, err) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(!ok, "9.9.9 no existe");
    assert!(err.contains("PKG-E0400"), "{}", err);
    assert!(err.contains("versiones: 1.0.0"), "la ayuda lista lo disponible: {}", err);
}

#[test]
fn m46_e0401_sin_registro_y_el_cli_manda() {
    let (reg, _paq, cons) = mundo("e0401");
    // 1. sin "registry" en el manifiesto NI arg → PKG-E0401
    let man = std::fs::read_to_string(cons.join("abada.pkg")).expect("manifiesto");
    let sin_reg = man.replace(
        &format!("\"registry\":\"{}\",", reg.to_str().expect("ruta").replace('\\', "/")),
        "",
    );
    std::fs::write(cons.join("abada.pkg"), sin_reg).expect("manifiesto sin registro");
    let (ok, _, err) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(!ok, "sin registro no hay de dónde resolver");
    assert!(err.contains("PKG-E0401"), "{}", err);
    // 2. el ARGUMENTO CLI manda sobre el manifiesto: con la ruta explícita sale
    let (ok2, out2, err2) = cli(&["pkg", "fetch", cons.to_str().expect("ruta"), reg.to_str().expect("ruta")]);
    assert!(ok2, "el CLI manda: {}{}", out2, err2);
    assert!(out2.contains("del registro"), "{}", out2);
}

#[test]
fn m46_e0402_indice_corrupto() {
    let (reg, _paq, cons) = mundo("e0402");
    std::fs::write(reg.join("index.json"), "{ roto }").expect("índice roto");
    let (ok, _, err) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(!ok, "el índice corrupto no resuelve nada");
    assert!(err.contains("PKG-E0402"), "{}", err);
    // y si el índice NO es abada-registry-v1, tampoco
    std::fs::write(reg.join("index.json"), "{\"format\":\"otro\",\"pkgs\":[]}").expect("formato ajeno");
    let (ok2, _, err2) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(!ok2, "un índice de OTRO formato no se acepta");
    assert!(err2.contains("PKG-E0402"), "{}", err2);
}

#[test]
fn m46_fetch_mixto_local_y_registro() {
    let (_reg, _paq, cons) = mundo("mixto");
    // el consumidor ahora tiene DOS deps: una del registro (sin path) y
    // una LOCAL (con path, el camino M31) — fetch resuelve AMBAS.
    std::fs::write(
        cons.join("local.aba"),
        "module local;\nexport function duplica (x : Decimal<4, 2>) -> Decimal<5, 2> is\nbegin\n    return x + x;\nend duplica;\n",
    )
    .expect("local");
    std::fs::write(
        cons.join("main.aba"),
        "module main;\nimport geometria.*;\nimport local.*;\nexport function uso () -> Decimal<20, 6> is\nbegin\n    return volumen(2.00, 3.00, 4.00);\nend uso;\nexport function dobles () -> Decimal<5, 2> is\nbegin\n    return duplica(2.50);\nend dobles;\n",
    )
    .expect("main mixto");
    let man = std::fs::read_to_string(cons.join("abada.pkg")).expect("manifiesto");
    let mixto = man.replace(
        "\"deps\":[{\"name\":\"geometria\",\"version\":\"1.0.0\"}]",
        "\"deps\":[{\"name\":\"geometria\",\"version\":\"1.0.0\"},{\"name\":\"local\",\"version\":\"1.0.0\",\"path\":\"local.aba\"}]",
    );
    std::fs::write(cons.join("abada.pkg"), mixto).expect("manifiesto mixto");
    let (ok, out, err) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(ok, "fetch mixto debía salir: {}{}", out, err);
    assert!(out.contains("del registro: geometria@1.0.0"), "{}", out);
    assert!(out.contains("desde local.aba"), "{}", out);
    let lock = std::fs::read_to_string(cons.join("abada.lock")).expect("lock");
    assert!(lock.contains("\"source\":\"registry:geometria@1.0.0\""), "{}", lock);
    assert!(lock.contains("\"source\":\"local.aba\""), "{}", lock);
    let (ok2, out2, _) = cli(&["pkg", "verify", cons.to_str().expect("ruta")]);
    assert!(ok2 && out2.contains("2 dep(s)"), "{}{}", out2, "verify mixto");
    // las dos funciones viven: la del registro y la local
    for (fn_name, esperado) in [("uso", "24.000000"), ("dobles", "5.00")] {
        let (ok3, out3, err3) = cli(&["--exec", cons.join("main.aba").to_str().expect("ruta"), fn_name, "[]"]);
        assert!(ok3, "{} debía correr: {}{}", fn_name, out3, err3);
        assert_eq!(out3.strip_suffix('\n').unwrap_or(&out3), esperado);
    }
}

#[test]
fn m46_e0200_vendor_manipulado_tras_fetch() {
    let (_reg, _paq, cons) = mundo("e0200");
    let (ok, _, _) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(ok, "el fetch base debía salir");
    // la negativa M31 sigue viva por el camino NUEVO: toca el vendor
    let vendido = cons.join("vendor").join("geometria.aba");
    let src = std::fs::read_to_string(&vendido).expect("vendido");
    std::fs::write(&vendido, src.replace("a * b", "a + b")).expect("tamper vendor");
    let (ok2, _, err2) = cli(&["pkg", "verify", cons.to_str().expect("ruta")]);
    assert!(!ok2, "el vendor manipulado NO verifica");
    assert!(err2.contains("PKG-E0200"), "{}", err2);
}

// ─── C. list: el índice ordenado ──────────────────────────────────────────────

#[test]
fn m46_list_ordenado_y_registro_vacio() {
    let (reg, paq, _cons) = mundo("list");
    // segunda versión → dos entradas ordenadas
    let roto = GEOMETRIA.replace("return a * b;", "return b * a;");
    std::fs::write(paq.join("geometria.aba"), roto).expect("módulo 1.0.1");
    std::fs::write(
        paq.join("abada.pkg"),
        "{\"pkg\":\"geometria\",\"version\":\"1.0.1\",\"entry\":null,\"deps\":[]}\n",
    )
    .expect("manifiesto 1.0.1");
    let (ok, _, _) = cli(&["pkg", "publish", paq.to_str().expect("ruta"), reg.to_str().expect("ruta")]);
    assert!(ok, "1.0.1 debía publicar");
    let (ok2, out, _) = cli(&["pkg", "list", reg.to_str().expect("ruta")]);
    assert!(ok2, "{}", out);
    // orden canónico: 1.0.0 antes que 1.0.1 (BTreeMap)
    let i0 = out.find("geometria 1.0.0").expect("1.0.0 en el list");
    let i1 = out.find("geometria 1.0.1").expect("1.0.1 en el list");
    assert!(i0 < i1, "el orden del índice es canónico: {}", out);
    assert!(out.contains("1 paquete(s), 2 versión(es)"), "{}", out);
    // registro VACÍO (solo el dir): list es honesto
    let vacio = dir_de("list-vacio");
    let (ok3, _out3, _) = cli(&["pkg", "list", vacio.to_str().expect("ruta")]);
    assert!(!ok3, "un dir sin index.json NO es un registro");
}
