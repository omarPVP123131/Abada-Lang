//! Batería M47: INTERVALOS CON UNIDADES Y COMO PARÁMETRO (v0.6.5) —
//! el marquee pendiente desde M43: la unidad es CONTRATO.
//!
//! `examples/caida.aba` (28º cliente) ejercita la superficie completa:
//!   literal `a..b` unitado    → los extremos PORTAN la misma unidad
//!                               (E0301 si divergen); el intervalo hereda
//!   anotación `intervalo[u]`  → la unidad es CONTRATO en retorno,
//!                               parámetros y let anotado (E0301)
//!   parámetro `intervalo`     → primera clase: IR (Shape::Iv), ABI C
//!                               (aba_iv), frame del intérprete
//!   'lo/'hi/'width            → proyectan CON la unidad
//!   Neg / Mul / 'div          → preservan y COMONEN unidades
//!                               (m/s²·s² → m; m/s²·s → m/s)
//!   adopción flex             → el literal desnudo adopta la unidad
//!                               del destino (espejo de Decimal)
//!   membresía `in` unitada    → el punto respeta la unidad del intervalo
//!
//! Oráculos: TODOS exactos por construcción (iv_mul/iv_div_out/
//! iv_neg + la composición de UnitVectors de abada-domain::units).
//!
//! Frentes: A. el cliente verifica, B. oráculos exactos, C. el contrato
//! negativo (E0301 con span), D. statics M43 kind-only intactos.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const CAIDA: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/caida.aba");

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
    out.trim().to_string()
}

/// Corpus negativo como literales (patrón m41/m43): archivo temporal por caso.
fn neg(name: &str, src: &str) -> (bool, String) {
    let dir = std::env::temp_dir().join("abada-m47-neg");
    std::fs::create_dir_all(&dir).expect("tmpdir");
    let path = dir.join(format!("{}.aba", name));
    std::fs::write(&path, src).expect("escribir corpus negativo");
    let (ok, out, _) = cli(&[path.to_str().expect("ruta")]);
    (ok, out)
}

/// Corpus positivo efímero para sondas que no viven en el cliente.
fn probe(name: &str, src: &str, fn_name: &str, inputs: &str) -> String {
    let dir = std::env::temp_dir().join("abada-m47-pos");
    std::fs::create_dir_all(&dir).expect("tmpdir");
    let path = dir.join(format!("{}.aba", name));
    std::fs::write(&path, src).expect("escribir sonda");
    exec(path.to_str().expect("ruta"), fn_name, inputs)
}

// ─── A. El cliente verifica ───────────────────────────────────────────────────

#[test]
fn m47_el_cliente_verifica() {
    let (ok, out, _) = cli(&[CAIDA]);
    assert!(ok, "caida.aba debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
    assert!(out.contains("0 diagnóstico(s)"), "{}", out);
    // la superficie M47 está presente en el archivo
    let src = std::fs::read_to_string(CAIDA).expect("caida.aba");
    for aguja in [
        "intervalo[m/s^2]",
        "intervalo[m]",
        "intervalo[m/s]",
        "9.79[m/s^2]..9.81[m/s^2]",
        "in gravedad()",
        "-velocidad",
        "t * t",
        "let t2",
    ] {
        assert!(src.contains(aguja), "falta la construcción {}", aguja);
    }
}

// ─── B. Oráculos exactos ──────────────────────────────────────────────────────

#[test]
fn m47_literal_unitado_y_retorno_con_unidad() {
    // el literal unitado cruza la firma `-> intervalo[m/s^2]`
    assert_eq!(exec(CAIDA, "gravedad", "[]"), "9.79..9.81");
}

#[test]
fn m47_desplazamiento_compone_m() {
    // d = ½·g·t² → [½·9.79·2.00², ½·9.81·2.50²] = [19.5800000, 30.6562500] m
    assert_eq!(exec(CAIDA, "d_lo", "[]"), "19.5800000");
    assert_eq!(exec(CAIDA, "d_hi", "[]"), "30.6562500");
}

#[test]
fn m47_velocidad_compone_m_s() {
    // v = g·t → [19.5800, 24.5250] m/s; la proyección 'hi porta la unidad
    // (el contrato Decimal<38,4>[m/s] del retorno se verifica)
    assert_eq!(exec(CAIDA, "v_hi", "[]"), "24.5250");
}

#[test]
fn m47_neg_preserva_la_unidad() {
    // −[19.5800, 24.5250] = [−24.5250, −19.5800] m/s (hacia afuera)
    assert_eq!(exec(CAIDA, "rebote", "[]"), "-24.5250..-19.5800");
}

#[test]
fn m47_membresia_unitada() {
    // el punto 9.80 m/s² ∈ [9.79, 9.81] m/s² (runtime IvIn)
    assert_eq!(exec(CAIDA, "g_cedula", "[]"), "true");
}

#[test]
fn m47_adopcion_flex_del_literal_desnudo() {
    // el literal 9.0..11.0 (sin sufijo) ADOPTA la unidad [m] del contrato
    assert_eq!(exec(CAIDA, "medio_flex_e2e", "[]"), "10.00");
}

#[test]
fn m47_param_intervalo_primera_clase_e2e() {
    // el parámetro `intervalo` cruza IR/interp/ABI: eco(9..11) → medio → 10.00
    let src = concat!(
        "module m47p;\n",
        "function eco(r: intervalo) -> intervalo is\n",
        "begin\n    return r;\nend eco;\n",
        "function medio(r: intervalo) -> Decimal<38,4> is\n",
        "begin\n    return (r'lo + r'hi) * 0.5;\nend medio;\n",
        "function principal() -> Decimal<38,4> is\n",
        "begin\n    return medio(eco(9.0..11.0));\nend principal;\n",
    );
    assert_eq!(probe("p_e2e.aba", src, "principal", "[]"), "10.00");
}

#[test]
fn m47_div_comone_unidades() {
    // lon'div(dur, 2): [9,11] m / [2,3] s → [3.00, 5.50] m/s (hacia afuera)
    let src = concat!(
        "module m47d;\n",
        "unit m;\nunit s;\n",
        "function acc() -> intervalo[m/s] is\n",
        "begin\n",
        "    let l = 9.0[m]..11.0[m];\n",
        "    let d = 2.0[s]..3.0[s];\n",
        "    return l'div(d, 2);\n",
        "end acc;\n",
    );
    assert_eq!(probe("p_div.aba", src, "acc", "[]"), "3.00..5.50");
}

#[test]
fn m47_mul_compone_unidades() {
    // l·d: [9,11] m · [2,3] s → [18.00, 33.00] m·s
    let src = concat!(
        "module m47mul;\n",
        "unit m;\nunit s;\n",
        "function pos() -> intervalo[m*s] is\n",
        "begin\n",
        "    let l = 9.0[m]..11.0[m];\n",
        "    let d = 2.0[s]..3.0[s];\n",
        "    return l * d;\n",
        "end pos;\n",
    );
    assert_eq!(probe("p_mul.aba", src, "pos", "[]"), "18.00..33.00");
}

// ─── C. El contrato negativo (E0301 con span) ─────────────────────────────────

#[test]
fn m47_contrato_call_site_divergente() {
    // un intervalo [s] NO entra a un parámetro `intervalo[m]`
    let src = concat!(
        "module m47c1;\n",
        "unit m;\nunit s;\n",
        "function eco(r: intervalo[m]) -> intervalo[m] is\n",
        "begin\n    return r;\nend eco;\n",
        "function principal() -> intervalo[m] is\n",
        "begin\n    return eco(1.0[s]..2.0[s]);\nend principal;\n",
    );
    let (ok, out) = neg("c_callsite.aba", src);
    assert!(!ok, "el call-site divergente debía rechazarse");
    assert!(out.contains("E0301"), "{}", out);
    assert!(out.contains("no satisface el contrato"), "{}", out);
}

#[test]
fn m47_contrato_retorno_divergente() {
    // el param DESNUDO es kind-only: no se finge metro (no-flex dimensionless
    // NO satisface `intervalo[m]`)
    let src = concat!(
        "module m47c2;\n",
        "unit m;\nunit s;\n",
        "function passthrough(r: intervalo) -> intervalo[m] is\n",
        "begin\n    return r;\nend passthrough;\n",
        "function principal() -> intervalo[m] is\n",
        "begin\n    return passthrough(1.0[s]..2.0[s]);\nend principal;\n",
    );
    let (ok, out) = neg("c_retorno.aba", src);
    assert!(!ok, "el retorno divergente debía rechazarse");
    assert!(out.contains("E0301"), "{}", out);
}

#[test]
fn m47_extremos_de_unidades_divergentes() {
    // los extremos deben COMPARTIR unidad: 1.0[m]..2.0[s] → E0301
    let src = concat!(
        "module m47c3;\n",
        "unit m;\nunit s;\n",
        "function mix() -> intervalo is\n",
        "begin\n    return 1.0[m]..2.0[s];\nend mix;\n",
    );
    let (ok, out) = neg("c_extremos.aba", src);
    assert!(!ok, "los extremos divergentes debían rechazarse");
    assert!(out.contains("E0301"), "{}", out);
    assert!(out.contains("no comparten unidad"), "{}", out);
}

#[test]
fn m47_let_anotado_contrato_divergente() {
    // `let r: intervalo[m] = …[s]` viola el contrato de la anotación
    let src = concat!(
        "module m47c4;\n",
        "unit m;\nunit s;\n",
        "function cuerpo() -> intervalo[m] is\n",
        "begin\n",
        "    let r: intervalo[m] = 1.0[s]..2.0[s];\n",
        "    return r;\n",
        "end cuerpo;\n",
    );
    let (ok, out) = neg("c_let.aba", src);
    assert!(!ok, "el let anotado divergente debía rechazarse");
    assert!(out.contains("E0301"), "{}", out);
}

#[test]
fn m47_membresia_divergente() {
    // el punto [m] NO entra en un intervalo [m/s]: la unidad es contrato
    let src = concat!(
        "module m47c5;\n",
        "unit m;\nunit s;\n",
        "function dentro(x: Decimal<8,2>[m]) -> Boolean is\n",
        "begin\n",
        "    let r: intervalo[m/s] = 2.5[m/s]..3.5[m/s];\n",
        "    return x in r;\n",
        "end dentro;\n",
    );
    let (ok, out) = neg("c_membresia.aba", src);
    assert!(!ok, "la membresía divergente debía rechazarse");
    assert!(out.contains("E0301"), "{}", out);
    assert!(out.contains("no satisface la del intervalo"), "{}", out);
}

// ─── D. Los statics M43 quedan intactos (kind-only) ───────────────────────────

#[test]
fn m43_a_mas_a_verifica_y_corre() {
    // la sonda B de M43 intacta: `a() + a()` sobre resultados Iv VERIFICA
    // (statics kind-only) y ahora TAMBIÉN corre (M47 reparó el kind de la
    // llamada: RetKind::ScalarIv → Kind::Iv en lower_call)
    let src = concat!(
        "module m43b;\n",
        "function a() -> intervalo is\n",
        "begin\n    return 1.0..2.0;\nend a;\n",
        "function prueba() -> Decimal<38,2> is\n",
        "begin\n    let r = a() + a();\n    return r'hi;\nend prueba;\n",
    );
    assert_eq!(probe("p_m43b.aba", src, "prueba", "[]"), "4.0");
}

#[test]
fn m43_intervalo_desnudo_sigue_adimensional() {
    // el intervalo DESNUDO hereda la unidad común de extremos desnudos:
    // 1.0..2.0 → adimensional y entra a `intervalo` (M43 sin friction)
    let src = concat!(
        "module m43n;\n",
        "function a() -> intervalo is\n",
        "begin\n    return 1.0..2.0;\nend a;\n",
        "function principal() -> intervalo is\n",
        "begin\n    return a();\nend principal;\n",
    );
    assert_eq!(probe("p_desnudo.aba", src, "principal", "[]"), "1.0..2.0");
}

#[test]
fn m43_cliente_25_sigue_verificando() {
    // el cliente M43 (intervalo.aba) NO se rompe con M47
    let iv = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/intervalo.aba");
    let (ok, out, _) = cli(&[iv]);
    assert!(ok, "intervalo.aba debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
}
