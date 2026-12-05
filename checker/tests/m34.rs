//! Batería M34: PROPERTY / ENSURES — el destilado de Lean para Ábada.
//!
//! En Lean el usuario CONSTRUYE la prueba con tácticas; el kernel la
//! comprueba. En Ábada la verificación ES el compilador: una `property`
//! nombra la proposición y el SOLVER de intervalos es la táctica que la
//! descarga — sin sesión interactiva, sin `sorry`.
//!
//! Semántica fijada (RFC-0002 §4.5):
//!   * `property N(params) : UNA comparación;` — E0208 si el cuerpo no es
//!     decidible por intervalos (no es una comparación lineal).
//!   * `ensures N(args);` en la FIRMA: los args de la cláusula son
//!     expresiones del espacio del CALLEE; el checker los enlaza a los
//!     intervalos declarados (`where`) y decide → nota DEMOSTRADA u
//!     obligación visible en el manifiesto.
//!   * En CADA CALL SITE la propiedad se instancia POSICIONALMENTE con los
//!     intervalos REALES de los argumentos (más finos que el `where`);
//!     violarla es **E0209** con contraejemplo de intervalos exactos.
//!   * El contrato es autocontenido en `FnInfo` → cruza módulos con
//!     `inject_external` (el importado también contrata).
//!
//! Frentes: A. gramática y formatter (invariante parse∘fmt∘parse),
//! B. descarga en la firma, C. descarga en call sites (OK y E0209 con
//! contraejemplo), D. errores de contrato E0206/E0207/E0208/E0210,
//! E. contratos entre módulos, F. CLI: contratos.aba verifica y ejecuta
//! con oráculo exacto (nomina = 103000.00).

use std::process::Command;

use abada_checker::app::check::{self, CheckOutcome};
use abada_checker::lang::ast::{ExprKind, Module};
use abada_checker::syntax::parse_module;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const CONTRATOS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/contratos.aba");

fn cli(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(BIN).args(args).output().expect("invocar CLI");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

fn parse_ok(src: &str) -> Module {
    parse_module(src).expect("parse")
}

fn check_src(src: &str) -> CheckOutcome {
    let m = parse_ok(src);
    check::check_module_prove(&m, false)
}

fn diags_str(out: &CheckOutcome) -> String {
    out.diags
        .iter()
        .map(|d| format!("[{:?}] {} ({:?})\n", d.code, d.detail, d.span))
        .collect()
}

fn tiene_codigo(out: &CheckOutcome, code: &str) -> bool {
    out.diags.iter().any(|d| format!("{:?}", d.code) == code)
}

fn tmpdir(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("m34-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tmp");
    dir
}

/// Base compartida: unidades, tipos y las DOS propiedades del corpus.
const BASE: &str = "\
module t;
unit USD;
type S = Decimal<8, 2>[USD] where 0.00 .. 99999.99;
type P = Decimal<9, 2>[USD] where 0.00 .. 999999.99;
property no_negativo (x : S) : x >= 0.00[USD];
property cubre (ingreso : P, gasto : P) : ingreso >= gasto;
";

// ─── A. Gramática y formatter ────────────────────────────────────────────────

#[test]
fn m34_parse_property_y_ensures() {
    let src = format!(
        "{}\
export function f (a : S) -> Decimal<9, 2>[USD]
    ensures no_negativo(a);
is
begin
    return a;
end f;
",
        BASE
    );
    let m = parse_ok(&src);
    assert_eq!(m.properties.len(), 2, "no_negativo + cubre del BASE");
    let p = &m.properties[0];
    assert_eq!(p.name, "no_negativo");
    assert_eq!(p.params.len(), 1);
    assert_eq!(p.params[0].0, "x");
    assert!(matches!(p.body.kind, ExprKind::Cmp { .. }), "el cuerpo es UNA comparación");
    assert!(p.span.line >= 5, "span real de la propiedad (línea ≥ 5): {:?}", p.span);
    assert_eq!(m.functions[0].ensures.len(), 1);
    assert_eq!(m.functions[0].ensures[0].prop, "no_negativo");
    assert_eq!(m.functions[0].ensures[0].args.len(), 1);
}

#[test]
fn m34_fmt_roundtrip_con_contratos() {
    let src = format!(
        "{}\
export function reparte (ingreso : P, gasto : P) -> Decimal<9, 2>[USD]
    ensures no_negativo(ingreso);
    ensures cubre(ingreso, gasto);
is
begin
    let queda = ingreso - gasto;
    return queda;
end reparte;
",
        BASE
    );
    let m1 = parse_ok(&src);
    let f1 = abada_checker::lang::fmt::fmt_module(&m1);
    assert!(f1.contains("property no_negativo"), "{}", f1);
    assert!(f1.contains("property cubre"), "{}", f1);
    assert!(f1.contains("ensures no_negativo(ingreso);"), "{}", f1);
    assert!(f1.contains("ensures cubre(ingreso, gasto);"), "{}", f1);
    // INVARIANTE M26 se conserva CON contratos: parse∘fmt∘parse = parse.
    let m2 = parse_ok(&f1);
    let f2 = abada_checker::lang::fmt::fmt_module(&m2);
    assert_eq!(f1, f2, "idempotencia del formatter con property/ensures");
    let mut a = m1;
    abada_checker::lang::fmt::strip_spans(&mut a);
    let mut b = m2;
    abada_checker::lang::fmt::strip_spans(&mut b);
    assert_eq!(format!("{:?}", a), format!("{:?}", b), "AST sin spans idéntico");
}

// ─── B. Descarga en la FIRMA ─────────────────────────────────────────────────

#[test]
fn m34_demostrada_en_la_firma() {
    // el `where 0.00 .. 99999.99` de S DEMUESTRA x >= 0.00 para todo el dominio
    let src = format!(
        "{}\
export function f (a : S) -> Decimal<9, 2>[USD]
    ensures no_negativo(a);
is
begin
    return a;
end f;
",
        BASE
    );
    let out = check_src(&src);
    assert!(out.ok, "debía verificar: {}", diags_str(&out));
    assert!(
        out.notes.iter().any(|n| n.contains("property no_negativo DEMOSTRADA en la firma")),
        "nota DEMOSTRADA ausente: {:?}",
        out.notes
    );
}

#[test]
fn m34_relacional_obligacion_visible_en_la_firma() {
    // ingreso >= gasto NO es demostrable con los where COMPLETOS (se
    // solapan) → NO es error: queda como obligación que descarga cada
    // call site (la honestidad del manifiesto)
    let src = format!(
        "{}\
export function reparte (ingreso : P, gasto : P) -> Decimal<9, 2>[USD]
    ensures cubre(ingreso, gasto);
is
begin
    let queda = ingreso - gasto;
    return queda;
end reparte;
",
        BASE
    );
    let out = check_src(&src);
    assert!(out.ok, "la obligación NO es error: {}", diags_str(&out));
    assert!(
        out.notes.iter().any(|n| n.contains("property cubre NO demostrable en la firma")),
        "nota de obligación ausente: {:?}",
        out.notes
    );
}

// ─── C. Descarga en CALL SITES ───────────────────────────────────────────────

#[test]
fn m34_call_site_satisface_la_propiedad() {
    let src = format!(
        "{}\
export function reparte (ingreso : P, gasto : P) -> Decimal<9, 2>[USD]
    ensures cubre(ingreso, gasto);
is
begin
    let queda = ingreso - gasto;
    return queda;
end reparte;

export function cliente () -> Decimal<9, 2>[USD]
is
begin
    return reparte(80000.00[USD], 30000.00[USD]);
end cliente;
",
        BASE
    );
    let out = check_src(&src);
    assert!(out.ok, "80000.00 >= 30000.00 debía descargarse: {}", diags_str(&out));
}

#[test]
fn m34_call_site_viola_es_e0209_con_contraejemplo() {
    let src = format!(
        "{}\
export function reparte (ingreso : P, gasto : P) -> Decimal<9, 2>[USD]
    ensures cubre(ingreso, gasto);
is
begin
    let queda = ingreso - gasto;
    return queda;
end reparte;

export function cliente () -> Decimal<9, 2>[USD]
is
begin
    return reparte(30000.00[USD], 80000.00[USD]);
end cliente;
",
        BASE
    );
    // la llamada está en la línea 18 del fuente (BASE = 6 líneas + 11 del bloque)
    let out = check_src(&src);
    assert!(!out.ok, "la violación debía rechazarse");
    assert!(tiene_codigo(&out, "E0209"), "códigos: {}", diags_str(&out));
    let d = out.diags.iter().find(|d| format!("{:?}", d.code) == "E0209").expect("E0209");
    assert!(d.detail.contains("viola la propiedad `cubre`"), "{}", d.detail);
    assert!(d.detail.contains("contraejemplo"), "{}", d.detail);
    assert!(d.detail.contains("30000.00") && d.detail.contains("80000.00"), "{}", d.detail);
    let s = d.span.expect("span real del call site");
    assert_eq!(s.line, 18, "span en la línea de la llamada: {:?}", s);
}

// ─── D. Errores de contrato ──────────────────────────────────────────────────

#[test]
fn m34_e0206_propiedad_desconocida() {
    let src = format!(
        "{}\
export function f (a : S) -> Decimal<9, 2>[USD]
    ensures fantasma(a);
is
begin
    return a;
end f;
",
        BASE
    );
    let out = check_src(&src);
    assert!(!out.ok);
    assert!(tiene_codigo(&out, "E0206"), "{}", diags_str(&out));
}

#[test]
fn m34_e0207_aridad_incorrecta() {
    let src = format!(
        "{}\
export function f (a : S) -> Decimal<9, 2>[USD]
    ensures cubre(a, a, a);
is
begin
    return a;
end f;
",
        BASE
    );
    let out = check_src(&src);
    assert!(!out.ok);
    assert!(tiene_codigo(&out, "E0207"), "cubre exige 2 args: {}", diags_str(&out));
}

#[test]
fn m34_e0208_cuerpo_no_es_comparacion() {
    let src = "\
module t;
unit USD;
type S = Decimal<8, 2>[USD] where 0.00 .. 99999.99;
property mala (x : S) : x + 1.00;
";
    let out = check_src(src);
    assert!(!out.ok);
    assert!(tiene_codigo(&out, "E0208"), "solo comparaciones decidibles: {}", diags_str(&out));
}

#[test]
fn m34_e0210_propiedad_duplicada() {
    let src = "\
module t;
unit USD;
type S = Decimal<8, 2>[USD] where 0.00 .. 99999.99;
property p (x : S) : x >= 0.00[USD];
property p (y : S) : y >= 0.00[USD];
";
    let out = check_src(src);
    assert!(!out.ok);
    assert!(tiene_codigo(&out, "E0210"), "{}", diags_str(&out));
}

// ─── E. El contrato CRUZA MÓDULOS ────────────────────────────────────────────

#[test]
fn m34_ensures_cruza_modulos_con_el_import() {
    let dir = tmpdir("cross");
    let lib = "\
module lib;
unit USD;
type P = Decimal<9, 2>[USD] where 0.00 .. 999999.99;
property cubre (ingreso : P, gasto : P) : ingreso >= gasto;
export function reparte (ingreso : P, gasto : P) -> Decimal<9, 2>[USD]
    ensures cubre(ingreso, gasto);
is
begin
    let queda = ingreso - gasto;
    return queda;
end reparte;
";
    // la llamada violadora está en la línea 7 de main
    let main = "\
module main;
import lib.*;
unit USD;
export function cliente () -> Decimal<9, 2>[USD]
is
begin
    return reparte(30000.00[USD], 80000.00[USD]);
end cliente;
";
    std::fs::write(dir.join("lib.aba"), lib).expect("lib");
    let main_path = dir.join("main.aba");
    std::fs::write(&main_path, main).expect("main");

    let project = abada_checker::app::link::discover(main_path.to_str().expect("ruta"))
        .expect("descubrir proyecto");
    let flat = abada_checker::app::link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, false);
    assert!(!out.ok, "el contrato del importado debía fallar el call site");
    assert!(tiene_codigo(&out, "E0209"), "{}", diags_str(&out));
    let d = out.diags.iter().find(|d| format!("{:?}", d.code) == "E0209").expect("E0209");
    assert_eq!(d.span.map(|s| s.line), Some(7), "span en el módulo LLAMADOR");
}

// ─── F. CLI: el corpus contratos.aba ─────────────────────────────────────────

#[test]
fn m34_cli_verifica_y_ejecuta_oraculo_exacto() {
    let (ok, out, _) = cli(&[CONTRATOS]);
    assert!(ok, "contratos.aba debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
    assert!(out.contains("0 diagnóstico(s)"), "{}", out);
    // ORÁCULO EXACTO: 50000.00 + 3000.00 = 53000.00 (pago)
    //                 80000.00 - 30000.00 = 50000.00 (ajuste)
    //                 total = 103000.00
    let (ok, out, err) = cli(&["--exec", CONTRATOS, "nomina", ""]);
    assert!(ok, "--exec nomina debía correr: {}", err);
    assert_eq!(out.trim(), "103000.00", "oráculo exacto del corpus");
}

#[test]
fn m34_cli_negativa_e0209_con_contraejemplo() {
    let dir = tmpdir("cli");
    let roto = "\
module roto;
unit USD;
type P = Decimal<9, 2>[USD] where 0.00 .. 999999.99;
property cubre (ingreso : P, gasto : P) : ingreso >= gasto;
export function reparte (ingreso : P, gasto : P) -> Decimal<9, 2>[USD]
    ensures cubre(ingreso, gasto);
is
begin
    let queda = ingreso - gasto;
    return queda;
end reparte;

export function cliente () -> Decimal<9, 2>[USD]
is
begin
    return reparte(30000.00[USD], 80000.00[USD]);
end cliente;
";
    let path = dir.join("roto.aba");
    std::fs::write(&path, roto).expect("roto");
    let (ok, out, _) = cli(&[path.to_str().expect("ruta")]);
    assert!(!ok, "el CLI debía fallar: {}", out);
    assert!(out.contains("E0209"), "{}", out);
    assert!(out.contains("viola la propiedad `cubre`"), "{}", out);
    assert!(out.contains("30000.00") && out.contains("80000.00"), "{}", out);
}
