//! Batería M42: EL DEMO MAESTRO de v0.6.0 — las seis lecciones del
//! destilado de Lean para el físico, en UN solo programa.
//!
//! `examples/fisico.aba` (24º cliente) compone TODO lo construido desde
//! M34 con oráculos ya probados en sus hitos:
//!   §1  (M34) property/ensures — la propiedad en la firma del callee
//!   §3a (M36) std.physics — E = m·c² = 89875517873681764 J exacto
//!   §3b (M37) std.errprop — ρ = 4.0000 ± 0.0050 g/cm³ (GUM §5.1.2)
//!   §3c (M38) std.fit — la recta: 0.4000/100.0000/5.0000/0.1000/6.5000
//!   §3d (M39) std.ode — RK4: 97.628570982400 (1 paso) y 90.846401631470 (4)
//!   §4  (M40) la frontera — el péndulo 2.007089923 [s] con unidades
//!             cruzando el puente
//!   §5  (M41) mensajes-sugerencia — cada E0xxx del archivo sugeriría
//!             su corrección (demostrado por la batería m41)
//!
//! Frentes: A. el workbench verifica con las CUATRO ROM importadas,
//! B. cada sección con sus oráculos, C. la familia de 9 ROM persiste.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const FISICO: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/fisico.aba");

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

// ─── A. El workbench verifica con las CUATRO ROM del físico ──────────────────

#[test]
fn m42_el_fisico_verifica_con_las_cuatro_rom() {
    let (ok, out, _) = cli(&[FISICO]);
    assert!(ok, "fisico.aba debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
    assert!(out.contains("0 diagnóstico(s)"), "{}", out);
    // las cuatro importaciones del destilado resuelven contra la ROM embebida
    let src = std::fs::read_to_string(FISICO).expect("fisico.aba");
    for rom in ["std.physics.*", "std.errprop.*", "std.fit.*", "std.ode.*"] {
        assert!(src.contains(&format!("import {};", rom)), "falta import {}", rom);
    }
}

#[test]
fn m42_la_familia_de_nueve_rom_persiste() {
    let names = abada_checker::app::stdlib::names();
    assert_eq!(
        names.len(),
        9,
        "money·si·stat·linalg·random·physics·errprop·fit·ode: {:?}",
        names
    );
    for n in names {
        let src = abada_checker::app::stdlib::lookup(n).expect(n);
        assert!(src.contains(&format!("module {};", n)), "{} autoconsistente", n);
    }
}

// ─── B. Cada sección con sus oráculos ────────────────────────────────────────

#[test]
fn m42_seccion1_y_3a_energia_con_ensures_en_la_firma() {
    // §1: la propiedad NOMBRA el dominio y ensures la DESCARGA en la
    // firma del callee (el corpus lo declara); §3a: E = m·c² EXACTO
    let src = std::fs::read_to_string(FISICO).expect("fisico.aba");
    assert!(src.contains("property masa_no_negativa"), "{}", "§1: la property");
    assert!(src.contains("ensures masa_no_negativa(m);"), "{}", "§1: ensures en la firma");
    // c² = 89875517873681764 (cuadrado exacto de 299792458 — definición SI)
    assert_eq!(exec(FISICO, "energia_reposo", "1"), "89875517873681764");
}

#[test]
fn m42_seccion3b_la_medicion_gum() {
    // ρ = 200.0000[g]/50.0000[cm3] = 4.0000 y su incertidumbre
    // u_ρ = √((0.02000·0.15)² + (0.08000·0.05)²) = 0.005 EXACTO
    assert_eq!(exec(FISICO, "densidad_punto", ""), "4.0000");
    assert_eq!(exec(FISICO, "u_densidad", ""), "0.0050000000");
}

#[test]
fn m42_seccion3c_la_recta_de_calibracion() {
    // m = 4000/10000 y b = 1000000/10000 — el ajuste RECUPERA la física
    assert_eq!(exec(FISICO, "cal_pendiente", ""), "Ok(0.4000)");
    assert_eq!(exec(FISICO, "cal_intercepto", ""), "Ok(100.0000)");
}

#[test]
fn m42_seccion3c_la_dispersion_y_sus_incertidumbres() {
    // s = √(50/2) = 5 · u_m = 5/√2500 = 0.1 · u_b = 5·√1.69 = 6.5
    assert_eq!(exec(FISICO, "cal_s_residuo", ""), "Ok(5.0000)");
    assert_eq!(exec(FISICO, "cal_u_pendiente", ""), "Ok(0.1000)");
    assert_eq!(exec(FISICO, "cal_u_intercepto", ""), "Ok(6.5000)");
}

#[test]
fn m42_seccion3d_rk4_paso_exacto() {
    // y₁ = 100·P(0.024) EXACTO a 12 decimales; 4 pasos por el lazo demostrable
    assert_eq!(exec(FISICO, "actividad_1paso", ""), "Ok(97.628570982400)");
    assert_eq!(exec(FISICO, "actividad_4pasos", ""), "Ok(90.846401631470)");
}

#[test]
fn m42_seccion4_el_pendulo_puente() {
    // T = 2π√(L/g) con las unidades CRUZANDO la única frontera:
    // [m]/[m/s²] = [s²] → √ corta la unidad → 2.007089923 [s]
    assert_eq!(exec(FISICO, "pendulo", ""), "Ok(2.007089923)");
}

// ─── C. El §5 en la experiencia: un error del archivo sugiere su corrección ──

#[test]
fn m42_seccion5_un_error_sugeriria_su_correccion() {
    // §5 (M41): si el físico se equivoca, el checker le dice CÓMO —
    // una unidad mal compuesta llega con la sugerencia canónica del código
    let dir = std::env::temp_dir().join(format!("m42-sug-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tmp");
    let path = dir.join("sug.aba");
    std::fs::write(
        &path,
        "module t;\nunit m;\nunit s;\nexport function p () -> Decimal<4, 1>[m] is\nbegin\n    return 1.0[m] + 1.0[s];\nend p;\n",
    )
    .expect("sug");
    let (ok, out, _) = cli(&[path.to_str().expect("ruta")]);
    assert!(!ok, "la mezcla de unidades debía fallar");
    assert!(out.contains("E0301"), "{}", out);
    // la ayuda ESPECÍFICA del sitio manda sobre la canónica (la regla M41
    // demostrada en vivo): el error SIEMPRE llega con su corrección
    assert!(out.contains("ayuda:"), "{}", out);
    assert!(out.contains("corrige"), "{}", out);
}
