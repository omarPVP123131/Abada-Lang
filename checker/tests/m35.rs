//! Batería M35: ABACO AUDIT — la superficie de confianza (el destilado de
//! `#print axioms` de Lean) + WATERMARK de assumes en abada.lock.
//!
//! "Lo que no está demostrado no se presume" hecho comando: el audit
//! consulta TODO lo que el manifiesto registra — huella del kernel EMBEBIDA
//! en el binario, veredicto del check, contratos M34 descargados, obligaciones
//! assume por su nombre, estrategias 'round/'div/checked, externals
//! (csv/rom/vendor), rng determinista — y da un veredicto.
//!
//! El watermark cierra la honestidad en la cadena de suministro: `pkg
//! install` verifica cada dep CON SU CLAUSURA y firma sus obligaciones
//! assume en el lock (count + digest FNV-1a 64 + muestra) — quien descarga
//! sabe EXACTAMENTE qué agujeros declarados trae el vendido.
//!
//! Frentes: A. audit del corpus auditoria.aba (obligación declarada + 'round
//! + ensures demostrada), B. reproducibilidad byte a byte, C. huella del
//! kernel estable, D. contratos.aba en CONFIANZA COMPLETA, E. rng de
//! simstat, F. --prove descarga y el veredicto VOLTEA, G. clausura rota,
//! H–K. watermark del lock (EXACTO con FNV computado en el test) y su
//! reporte en verify/audit, L. oráculos exactos por CLI.

use std::path::PathBuf;
use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const AUDITORIA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/auditoria.aba");
const CONTRATOS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/contratos.aba");
const SIMSTAT: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/simstat.aba");

fn cli(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(BIN).args(args).output().expect("invocar CLI");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn dir_de(tag: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("m35-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tmp");
    dir
}

/// La dep CON un agujero declarado: `assume(x >= 1.00)` — la firma (el
/// where completo del tipo) NO lo demuestra; el call site de main SÍ
/// (2.50 >= 1.00 con intervalos reales).
const HELPER: &str = "module helper;\ntype Monto = Decimal<4, 2>;\nexport function duplica(x : Monto) -> Decimal<5, 2> is\nbegin\n    assume(x >= 1.00);\n    return x + x;\nend duplica;\n";
const MAIN: &str = "module main;\nimport helper.*;\ntype Monto = Decimal<4, 2>;\nexport function usa() -> Decimal<5, 2> is\nbegin\n    return duplica(2.50);\nend usa;\n";

fn paquete(tag: &str, entry: Option<&str>, helper: &str) -> PathBuf {
    let dir = dir_de(tag);
    std::fs::create_dir_all(dir.join("lib")).expect("lib");
    std::fs::write(dir.join("lib/helper.aba"), helper).expect("helper");
    std::fs::write(dir.join("main.aba"), MAIN).expect("main");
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

// ─── A. El audit del corpus auditoria.aba ────────────────────────────────────

#[test]
fn m35_audit_del_corpus_auditoria() {
    let (ok, out, err) = cli(&["--audit", AUDITORIA]);
    assert!(ok, "el audit de un fuente que verifica es exit 0: {}{}", out, err);
    assert!(out.contains("══ AUDIT — auditoria ══"), "{}", out);
    // el contrato M34 demostrado en la firma
    assert!(
        out.contains("contratos:    1 ensures · 1 descargada(s) en firma · 0 obligación(es) de call site"),
        "{}",
        out
    );
    // la obligación assume DECLARADA, por su nombre y con línea
    assert!(out.contains("assumes:      1 obligación(es) de prueba"), "{}", out);
    assert!(out.contains("  · retiene: base ≥ 1000.00[u] (línea 35)"), "{}", out);
    // la estrategia explícita registrada
    assert!(
        out.contains("estrategias:  'round=1 · 'div=0 · checked=0 · saturate=0 · auto-descargado=0"),
        "{}",
        out
    );
    assert!(out.contains("rng:          ausente"), "{}", out);
    assert!(
        out.contains("veredicto:    OBLIGACIONES DECLARADAS: 1 — honestidad sobre presunción (--prove las intenta descargar)"),
        "{}",
        out
    );
}

// ─── B. Reproducibilidad del reporte ─────────────────────────────────────────

#[test]
fn m35_audit_reproducible_byte_a_byte() {
    let (ok1, out1, _) = cli(&["--audit", AUDITORIA]);
    let (ok2, out2, _) = cli(&["--audit", AUDITORIA]);
    assert!(ok1 && ok2);
    assert_eq!(out1, out2, "el audit es determinista (la confianza se puede diff)");
}

// ─── C. La huella del kernel embebida ────────────────────────────────────────

#[test]
fn m35_audit_huella_del_kernel_embebida() {
    let (_, out, _) = cli(&["--audit", AUDITORIA]);
    let linea = out.lines().find(|l| l.starts_with("kernel:")).expect("línea kernel");
    // dos huellas FNV-1a 64 (16 hex), distintas entre sí, con sus nombres
    assert_eq!(linea.matches("fnv64:").count(), 2, "{}", linea);
    assert!(linea.contains(" (kernel.rs)"), "{}", linea);
    assert!(linea.contains(" (backend_c.rs)"), "{}", linea);
    assert!(linea.contains("espejo C bajo prueba diferencial (M11/M32)"), "{}", linea);
    let first = linea.find("fnv64:").expect("primera huella");
    let kh = &linea[first + 6..first + 22];
    assert!(kh.chars().all(|c| c.is_ascii_hexdigit()), "huella kernel: {}", linea);
    let rest = &linea[first + 22..];
    let second_rel = rest.find("fnv64:").expect("segunda huella");
    let ch = &rest[second_rel + 6..second_rel + 22];
    assert!(ch.chars().all(|c| c.is_ascii_hexdigit()), "huella backend: {}", linea);
    assert_ne!(kh, ch, "kernel y backend difieren: {}", linea);
}

// ─── D. contratos.aba: confianza completa ────────────────────────────────────

#[test]
fn m35_audit_contratos_confianza_completa() {
    let (ok, out, _) = cli(&["--audit", CONTRATOS]);
    assert!(ok, "{}", out);
    assert!(
        out.contains("contratos:    3 ensures · 2 descargada(s) en firma · 1 obligación(es) de call site"),
        "liquidar aporta 2 demostradas y reparte 1 de call site: {}",
        out
    );
    assert!(out.contains("assumes:      0 obligación(es) de prueba"), "{}", out);
    assert!(out.contains("veredicto:    CONFIANZA COMPLETA — 0 obligaciones sin descargar"), "{}", out);
}

// ─── E. simstat: el rng determinista declarado ───────────────────────────────

#[test]
fn m35_audit_simstat_rng_y_rom() {
    let (ok, out, _) = cli(&["--audit", SIMSTAT]);
    assert!(ok, "{}", out);
    assert!(
        out.contains("rng:          std.random — LCG determinista con semilla fija (reproducible bit a bit)"),
        "{}",
        out
    );
    assert!(out.contains("rom=2 módulo(s) std.*"), "simstat importa std.random y std.stat: {}", out);
    assert!(out.contains("check:        OK"), "{}", out);
}

// ─── F. --prove descarga y el veredicto VOLTEA ───────────────────────────────

#[test]
fn m35_audit_prove_voltea_el_veredicto() {
    let dir = dir_de("prove");
    // a >= 0.00 ES demostrable por intervalos: el where de S arranca en 0.00
    let src = "module t;\ntype S = Decimal<8, 2> where 0.00 .. 9999.99;\nexport function f (a : S) -> Decimal<8, 2> is\nbegin\n    assume(a >= 0.00);\n    return a;\nend f;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    let p = path.to_str().expect("ruta");
    // SIN --prove: la obligación queda declarada
    let (ok, out, _) = cli(&["--audit", p]);
    assert!(ok, "{}", out);
    assert!(out.contains("assumes:      1 obligación(es) de prueba"), "{}", out);
    assert!(out.contains("veredicto:    OBLIGACIONES DECLARADAS: 1"), "{}", out);
    // CON --prove: el solver de intervalos la descarga → CONFIANZA COMPLETA
    let (ok, out, _) = cli(&["--audit", p, "--prove"]);
    assert!(ok, "{}", out);
    assert!(out.contains("assumes:      0 obligación(es) de prueba"), "{}", out);
    assert!(out.contains("auto-descargado=1"), "{}", out);
    assert!(out.contains("veredicto:    CONFIANZA COMPLETA — 0 obligaciones sin descargar"), "{}", out);
}

// ─── G. La clausura rota es error del audit ──────────────────────────────────

#[test]
fn m35_audit_clausura_rota_es_error() {
    let (ok, out, err) = cli(&["--audit", "/no/existe/t.aba"]);
    assert!(!ok, "un fuente que no descubre debía fallar: {}", out);
    assert!(err.contains("E0100"), "{}", err);
}

// ─── H. El watermark: el lock EXACTO con FNV computado en el test ────────────

#[test]
fn m35_pkg_watermark_lock_exacto() {
    use abada_checker::tools::pkg::fnv1a64;
    let dir = paquete("wm", Some("main.aba"), HELPER);
    let (ok, report, err) = cli(&["pkg", "install", dir.to_str().expect("ruta")]);
    assert!(ok, "install debía pasar: {}{}", report, err);
    assert!(
        report.contains("marca de assumes: helper 1 obligación(es)"),
        "install reporta la marca: {}",
        report
    );
    // el digest es FNV-1a 64 de las obligaciones "func: detail" ordenadas:
    // exactamente UNA — computada por el MISMO show() que el checker
    let digest = fnv1a64("duplica: x ≥ 1.00");
    let hash = fnv1a64(HELPER);
    let esperado = format!(
        "{{\"pkg\":\"demo\",\"version\":\"1.0.0\",\"entries\":[{{\"name\":\"helper\",\"version\":\"1.0.0\",\"hash\":\"{}\",\"source\":\"lib/helper.aba\"}}],\"assumes\":[{{\"module\":\"helper\",\"count\":1,\"digest\":\"{}\",\"first\":\"duplica: x ≥ 1.00\"}}]}}",
        hash, digest
    );
    let lock = std::fs::read_to_string(dir.join("abada.lock")).expect("lock");
    assert_eq!(lock, esperado, "el lock firmado es EXACTO (determinismo completo)");
}

// ─── I. verify reporta las marcas del vendido ────────────────────────────────

#[test]
fn m35_pkg_verify_reporta_la_marca() {
    let dir = paquete("vm", Some("main.aba"), HELPER);
    let (ok, _, _) = cli(&["pkg", "install", dir.to_str().expect("ruta")]);
    assert!(ok);
    let (ok, report, err) = cli(&["pkg", "verify", dir.to_str().expect("ruta")]);
    assert!(ok, "el proyecto verifica (el call site descarga el contrato): {}{}", report, err);
    assert!(report.contains("ok: 1 dep(s) con hash íntegro · proyecto verifica"), "{}", report);
    assert!(
        report.contains("· assumes en el lock: 1 obligación(es) en 1 módulo(s) — el vendido declara agujeros (audítalos antes de confiar)"),
        "{}",
        report
    );
}

// ─── J. Sin agujeros: el lock trae la marca vacía ────────────────────────────

#[test]
fn m35_pkg_sin_assumes_marca_vacia() {
    const LIMPIO: &str = "module helper;\ntype Monto = Decimal<4, 2>;\nexport function duplica(x : Monto) -> Decimal<5, 2> is\nbegin\n    return x + x;\nend duplica;\n";
    let dir = paquete("limpio", Some("main.aba"), LIMPIO);
    let (ok, report, _) = cli(&["pkg", "install", dir.to_str().expect("ruta")]);
    assert!(ok, "{}", report);
    assert!(!report.contains("marca de assumes"), "sin agujeros no hay marca: {}", report);
    let lock = std::fs::read_to_string(dir.join("abada.lock")).expect("lock");
    assert!(lock.contains("\"assumes\":[]"), "{}", lock);
    let (ok, report, _) = cli(&["pkg", "verify", dir.to_str().expect("ruta")]);
    assert!(ok, "{}", report);
    assert!(!report.contains("assumes en el lock"), "{}", report);
}

// ─── K. El audit ve el vendor del paquete ────────────────────────────────────

#[test]
fn m35_audit_del_paquete_muestra_el_vendor() {
    let dir = paquete("av", Some("main.aba"), HELPER);
    let (ok, _, _) = cli(&["pkg", "install", dir.to_str().expect("ruta")]);
    assert!(ok);
    let main = dir.join("main.aba").to_str().expect("ruta").to_string();
    let (ok, out, _) = cli(&["--audit", &main]);
    assert!(ok, "{}", out);
    assert!(
        out.contains("vendor: lock presente · ok: 1 dep(s) con hash íntegro · proyecto verifica"),
        "el audit consulta pkg verify de verdad: {}",
        out
    );
    assert!(out.contains("· assumes en el lock"), "{}", out);
}

// ─── L. Los oráculos exactos del corpus por CLI ──────────────────────────────

#[test]
fn m35_oraculos_exactos_del_corpus() {
    let (ok, out, err) = cli(&["--exec", AUDITORIA, "liquido", "50000.00"]);
    assert!(ok, "{}", err);
    assert_eq!(out.trim(), "49900.00", "liquido = 50000.00 - 100.00");
    let (ok, out, err) = cli(&["--exec", AUDITORIA, "retiene", "50000.00"]);
    assert!(ok, "{}", err);
    assert_eq!(out.trim(), "7500.00", "retiene = (50000.00 * 0.15)'round(2, half_even)");
}
