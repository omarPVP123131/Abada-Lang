//! Batería M54: SISTEMAS RÍGIDOS (el implícito que NO explota) + EL AJUSTE
//! NO LINEAL (el sistema se resuelve EXACTO en forma cerrada).
//!
//! La sexta pieza de la lección mathlib para el físico, en dos frentes:
//!
//! std.ode — la FAMILIA IMPLÍCITA: Euler hacia atrás con la ecuación
//! implícita resuelta EN FORMA CERRADA sobre Decimal (un solo redondeo
//! por paso, el 'div a escala 12/6):
//!   * decaimiento  y' = −k·y      → y₁ = y₀/(1 + k·h)      (den ≥ 1 DEMOSTRADO)
//!   * enfriamiento y' = −k(y − T) → y₁ = (y₀ + z·T)/(1 + z)
//!   * dos tanques  (I − hA)u₁ = u₀ por CRAMER 2×2 (det en checked → E0601)
//!   * pasos adaptativos: el estimador de paso doble |y_h − y_h/2| EXACTO
//!     + el presupuesto acotado (for demostrable: encoger o aceptar)
//! EL PAR DE ESTABILIDAD (el oráculo de la lección): a z = k·h = 4 el RK4
//! MULTIPLICA ×5 por paso (P(4) = 5 EXACTO) y evoluciona<12> sale del
//! dominio → Err(E0501); el implícito DIVIDE ÷5 por paso y evoluciona_
//! implicita<12> = 100/5¹² = 0.000000409600 EXACTO. El implícito es
//! A-estable POR TIPO (1 + k·h ≥ 1 excluye el 0), no por fe.
//!
//! std.fit — MICHAELIS-MENTEN v = a·s/(b + s): NO lineal en (a, b), pero
//! dos puntos determinan dos parámetros y la eliminación por cociente
//! resuelve el sistema EXACTO, cero iteraciones (la promesa "Newton
//! exacto" se entrega mejor: forma cerrada, un solo redondeo declarado):
//!   b = s₁·s₂·(v₂ − v₁)/(v₁·s₂ − v₂·s₁)   (checked: colineales → E0601)
//!   a = v₁·(b + s₁)/s₁                     (divisor s₁ > 0 DEMOSTRADO)
//! Honestidad: df = 0 — el ajuste INTERPOLA (la predicción reproduce los
//! dos puntos) y NO hay s_resid definida.
//!
//! Oráculos EXTERNOS (matemática, no host):
//!   * z = 4 → RK4 500.000000000000 (×5) vs implícito 20.000000000000 (÷5)
//!   * z = 0.25 → 80 → 64 → 51.2 → 40.96 EXACTOS ((4/5)^C)
//!   * tanques a=b=0.50, h=1: (100,0) → (75,25) → (62.5,37.5) → … →
//!     C=4 → (53.125000, 46.875000) — el total 100 SE CONSERVA
//!   * adaptiva tol=1: 4 encogimientos (8→0.5) y aceptación → 80; C=6 → 64
//!   * estimador a h=1: |66.666666666667 − 64| = 2.666666666667
//!   * MM: (2,30),(6,60) → b = 6.000000, a = 120.000000; v(2)=30, v(6)=60;
//!     colineales (2,30),(4,60) → Err(E0601); escalado ×2 → b = 12.000000
//!
//! Frentes: A. la ROM, B. los workbench verifican, C. oráculos por CLI,
//! D. el par de estabilidad + presupuesto adaptativo, E. generalidad.

use std::process::Command;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const RIG: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/rigido.aba");
const CIN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/cinetica.aba");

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

fn dir_de(tag: &str) -> std::path::PathBuf {
    let dir = std::env::temp_dir().join(format!("m54-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).expect("tmp");
    dir
}

// ─── A. La ROM ───────────────────────────────────────────────────────────────

#[test]
fn m54_rom_familia_implicita_en_ode() {
    let src = abada_checker::app::stdlib::lookup("std.ode").expect("lookup");
    assert!(src.contains("module std.ode;"));
    assert!(
        src.contains("paso_implicito_decaimiento")
            && src.contains("paso_implicito_enfriamiento")
            && src.contains("paso_sistema_y")
            && src.contains("paso_sistema_v")
            && src.contains("evoluciona_sistema_v")
            && src.contains("evoluciona_implicita")
            && src.contains("evoluciona_adaptiva")
            && src.contains("error_local"),
        "la familia implícita está en la ROM"
    );
}

#[test]
fn m54_rom_mm_en_fit() {
    let src = abada_checker::app::stdlib::lookup("std.fit").expect("lookup");
    assert!(src.contains("module std.fit;"));
    assert!(
        src.contains("mm_b") && src.contains("mm_a"),
        "Michaelis-Menten está en la ROM"
    );
    // La honestidad del df = 0 está DOCUMENTADA en la fuente.
    assert!(src.contains("df = 0"), "el ajuste declara que interpola");
}

// ─── B. Los workbench verifican ──────────────────────────────────────────────

#[test]
fn m54_rigido_verifica() {
    let (ok, out, _) = cli(&[RIG]);
    assert!(ok, "rigido.aba debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
    assert!(out.contains("0 diagnóstico(s)"), "{}", out);
}

#[test]
fn m54_cinetica_verifica() {
    let (ok, out, _) = cli(&[CIN]);
    assert!(ok, "cinetica.aba debía verificar: {}", out);
    assert!(out.contains("[OK"), "{}", out);
    assert!(out.contains("0 diagnóstico(s)"), "{}", out);
}

// ─── C. Oráculos exactos por CLI ─────────────────────────────────────────────

#[test]
fn m54_rk4_explota_z4() {
    // P(4) = 1 − 4 + 8 − 64/6 + 256/24 = 5 EXACTO → el RK4 MULTIPLICA ×5:
    // y₁ = 500.000000000000 (el decaimiento real habría dado 1.83…).
    assert_eq!(exec(RIG, "rk4_explota", "[]"), "Ok(500.000000000000)");
}

#[test]
fn m54_implicito_z4_decae() {
    // El MISMO y₀, k, h: el implícito DIVIDE ÷5 → 20.000000000000 EXACTO.
    assert_eq!(exec(RIG, "implicito_z4", "[]"), "Ok(20.000000000000)");
}

#[test]
fn m54_cadena_implicita_z025() {
    // z = 0.25: C=4 → (4/5)⁴·100 = 40.960000000000 EXACTO (la cadena 80→64
    // →51.2→40.96 cabe en escala 12).
    assert_eq!(exec(RIG, "cadena_4h", "[]"), "Ok(40.960000000000)");
}

#[test]
fn m54_enfriamiento_implicito() {
    // (90 + 0.25·20)/1.25 = 95/1.25 = 76.000000000000 EXACTO.
    assert_eq!(exec(RIG, "cafe_implicito", "[]"), "Ok(76.000000000000)");
}

#[test]
fn m54_sistema_cramer_y_4pasos() {
    // (100, 0) → 4 pasos de Cramer exacto: 100 → 75 → 62.5 → 56.25 → 53.125.
    assert_eq!(exec(RIG, "tanques_4pasos_y", "[]"), "Ok(53.125000)");
}

#[test]
fn m54_sistema_cramer_v_4pasos() {
    // El total SE CONSERVA: 46.875000 + 53.125000 = 100 (la suma de las
    // filas de Cramer) y el equilibrio 50/50 se acerca (1/2)^C.
    assert_eq!(exec(RIG, "tanques_4pasos_v", "[]"), "Ok(46.875000)");
}

#[test]
fn m54_sistema_degenerado_e0601() {
    // b·h = 1 + a·h (0.50/1.50/1.00 → det = 0) → Err(E0601) honesto:
    // el sistema no tiene solución única, NUNCA un número inventado.
    assert_eq!(exec(RIG, "tanques_degenerados", "[]"), "Err(E0601)");
}

#[test]
fn m54_adaptiva_5_acepta() {
    // tol = 1.000000: rondas 1–4 encogen (8→4→2→1→0.5; e = 8.88…, 8.33…,
    // 5.55…, 2.66… > tol), ronda 5 acepta (e = 0.987654320988) → 80.000000000000.
    assert_eq!(exec(RIG, "adaptiva_5", "[]"), "Ok(80.000000000000)");
}

#[test]
fn m54_estimador_paso_doble() {
    // |y_h − y_h/2·2| a h=1: |66.666666666667 − 64| = 2.666666666667 —
    // la resta del estimador no redondea nada (afín: y − y cancela).
    assert_eq!(exec(RIG, "estimador", "[]"), "Ok(2.666666666667)");
}

#[test]
fn m54_mm_b_oraculo() {
    // b = s₁·s₂·(v₂−v₁)/(v₁·s₂−v₂·s₁) = 2·6·30/(30·6−60·2) = 3600/60 = 6.
    assert_eq!(exec(CIN, "ajuste_b", "[]"), "Ok(6.000000)");
}

#[test]
fn m54_mm_a_oraculo() {
    // a = v₁·(b+s₁)/s₁ = 30·8/2 = 120 — v = 120·s/(6+s) reproduce ambos.
    assert_eq!(exec(CIN, "ajuste_a", "[]"), "Ok(120.000000)");
}

#[test]
fn m54_mm_prediccion_interpola() {
    // df = 0: el modelo ajustado REPRODUCE los dos puntos EXACTO.
    assert_eq!(exec(CIN, "prediccion_s2", "[]"), "Ok(30.000)");
    assert_eq!(exec(CIN, "prediccion_s6", "[]"), "Ok(60.000)");
}

#[test]
fn m54_mm_colineales_e0601() {
    // v₁/s₁ = v₂/s₂ (30/2 = 60/4) → denominador 0 → Err(E0601) honesto
    // (el mismo veneno de la recta de M38: el sistema no tiene solución).
    assert_eq!(exec(CIN, "colineales", "[]"), "Err(E0601)");
}

// ─── D. El par de estabilidad + el presupuesto adaptativo ────────────────────

#[test]
fn m54_el_par_de_estabilidad() {
    // EL ORÁCULO DE LA LECCIÓN, en un módulo mínimo: mismo y₀, k, h (z=4),
    // C=12 — el RK4 multiplica ×5 por paso y SALE DEL DOMINIO (100·5¹² ≈
    // 2.4×10⁸ > 10⁷) → Err(E0501) por el canal honesto; el implícito divide
    // ÷5 por paso y 100/5¹² = 0.000000409600 EXACTO a escala 12.
    let dir = dir_de("par");
    let src = "module t;\nimport std.ode.*;\nexport function rk4_12 () -> Result<Decimal<20, 12>> is\nbegin\n    return evoluciona<12>(100.000000000000, 2.00, 2.00);\nend rk4_12;\nexport function imp_12 () -> Result<Decimal<20, 12>> is\nbegin\n    return evoluciona_implicita<12>(100.000000000000, 2.00, 2.00);\nend imp_12;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    let p = path.to_str().expect("ruta");
    assert_eq!(exec(p, "rk4_12", "[]"), "Err(E0501)", "el RK4 explota a z=4");
    assert_eq!(
        exec(p, "imp_12", "[]"),
        "Ok(0.000000409600)",
        "el implícito decae EXACTO donde el explícito explota"
    );
}

#[test]
fn m54_adaptiva_6_inline() {
    // C=6: la ronda 6 acepta de nuevo (e = 0.790123456790 ≤ tol desde y=80)
    // → 64.000000000000 — el presupuesto adapta el paso, no el reloj.
    let dir = dir_de("adap6");
    let src = "module t;\nimport std.ode.*;\nexport function a6 () -> Result<Decimal<20, 12>> is\nbegin\n    return evoluciona_adaptiva<6>(100.000000000000, 0.50, 8.00, 1.000000);\nend a6;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    assert_eq!(
        exec(path.to_str().expect("ruta"), "a6", "[]"),
        "Ok(64.000000000000)"
    );
}

// ─── E. Generalidad ──────────────────────────────────────────────────────────

#[test]
fn m54_mm_generalidad_escalado() {
    // Los datos ×2 en s y v (4, 60), (12, 120) → b se escala ×2: 12.000000
    // (v = a·s/(b+s) es homogénea de grado 0 en (s, v) → b escala con s).
    let dir = dir_de("mmgen");
    let src = "module t;\nimport std.fit.*;\nexport function b12 () -> Result<Decimal<21, 6>> is\nbegin\n    return mm_b(4.000, 60.000, 12.000, 120.000);\nend b12;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    assert_eq!(
        exec(path.to_str().expect("ruta"), "b12", "[]"),
        "Ok(12.000000)"
    );
}

#[test]
fn m54_sistema_conservacion_2pasos() {
    // La conservación EXACTA en un módulo mínimo: 2 pasos → (62.5, 37.5),
    // la suma vale 100.000000 — la identidad de las filas de Cramer.
    let dir = dir_de("cons");
    let src = "module t;\nimport std.ode.*;\nexport function y2 () -> Result<Decimal<14, 6>> is\nbegin\n    return evoluciona_sistema<2>(100.000000, 0.000000, 0.50, 0.50, 1.00);\nend y2;\nexport function v2 () -> Result<Decimal<14, 6>> is\nbegin\n    return evoluciona_sistema_v<2>(100.000000, 0.000000, 0.50, 0.50, 1.00);\nend v2;\n";
    let path = dir.join("t.aba");
    std::fs::write(&path, src).expect("t");
    let p = path.to_str().expect("ruta");
    assert_eq!(exec(p, "y2", "[]"), "Ok(62.500000)");
    assert_eq!(exec(p, "v2", "[]"), "Ok(37.500000)");
}
