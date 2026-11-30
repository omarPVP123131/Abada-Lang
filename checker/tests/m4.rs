//! Batería M4: universo Approx (RFC-0002 §2.6) — IEEE-754 f32/f64 con
//! unidades y dims verificadas igualmente, mezclas controladas con
//! `approx(e)` (Exact→Approx, total) y `exact_checked<P,F>` (Approx→Exact,
//! Result), `assume(cond)` descargable con `--prove` por intervalos
//! exactos (sin solver externo: Z3 PROHIBIDO), y golden C99 con la
//! TOLERANCIA documentada (§11: Exact bit a bit, Approx tolerancia).
//!
//! Frentes:
//! 1. **Universos**: E0701 prohíbe la mezcla implícita Exact↔Approx y de
//!    anchos f32/f64; E0301 unidades también en Approx; P3 flex solo en
//!    Add/Sub (en Mul/Div el literal es escalar adimensional).
//! 2. **Literales**: sufijo obligatorio (`1e5f64`); C-style rechazado.
//! 3. **Conversores**: approx total; exact_checked con E0101 (F ≤ D ≤ 38).
//! 4. **Oráculo**: media f64/f32, matmul flotante, half-even y E0702.
//! 5. **--prove**: la tautología se DESCARGA; la real queda en manifiesto.
//! 6. **Runtime**: E0710 assume incumplido (perfil dev), E0601 div por 0.
//! 7. **Golden C99**: tolerancia 1e-12 (f64) / 1e-5 (f32); el tramo Exact
//!    del módulo mixto sigue siendo bit a bit.

use std::rc::Rc;

use abaco_checker::app::check;
use abaco_checker::app::env::Env;
use abaco_checker::ir::backend_c::{self, HArg};
use abaco_checker::ir::interp::{self, Val};
use abaco_checker::ir::lower::lower_module;

const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");

fn load(file: &str) -> (abaco_checker::lang::ast::Module, Env) {
    let path = format!("{}/{}", EX, file);
    let src =
        std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("no se pudo leer {}: {}", path, e));
    let module = abaco_checker::syntax::parse_module(&src).expect("parse");
    let env = Env::build(&module).expect("entorno");
    (module, env)
}

fn load_checked(file: &str) -> (abaco_checker::lang::ast::Module, Env, check::CheckOutcome) {
    // M32: el check es de PROYECTO (la clausura de imports como el CLI):
    // simstat consume std.random desde M32 — las firmas de la ROM se
    // inyectan al entorno antes de verificar/bajar.
    let path = format!("{}/{}", EX, file);
    let project = abaco_checker::app::link::discover(&path)
        .unwrap_or_else(|e| panic!("clausura de {}: {}", file, e));
    let flat = abaco_checker::app::link::flatten(&project.deps);
    let env = check::project_env(&project.main, &flat).expect("entorno de proyecto");
    let out = check::check_project(&project.main, &flat, false);
    assert!(
        out.ok,
        "{} debía verificar: {:?}",
        file,
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
    (project.main, env, out)
}

fn load_ir(file: &str) -> abaco_checker::ir::IrModule {
    let (m, env, _) = load_checked(file);
    lower_module(&m, &env).expect("bajada")
}

fn check_src(src: &str) -> check::CheckOutcome {
    let module = abaco_checker::syntax::parse_module(src).expect("parse");
    check::check_module(&module)
}

fn diag_code(out: &check::CheckOutcome) -> Option<abaco_checker::domain::diag::DiagCode> {
    out.diags.first().map(|d| d.code)
}

fn r64(v: f64) -> HArg {
    HArg::Real64(v)
}

fn r32(v: f32) -> HArg {
    HArg::Real32(v)
}

fn rmat(rows: i64, cols: i64, data: &[f64]) -> HArg {
    HArg::RealMat { rows, cols, data: data.to_vec() }
}

fn harg_to_val(h: &HArg) -> Val {
    match h {
        HArg::Scalar(d) => Val::Dec(*d),
        HArg::Fuente(d) => Val::Fuente(Rc::new(Val::Dec(*d))),
        HArg::Real64(v) => Val::Real64(*v),
        HArg::Real32(v) => Val::Real32(*v),
        HArg::RealMat { rows, cols, data } => {
            Val::mat(*rows, *cols, data.iter().map(|v| Val::Real64(*v)).collect())
        }
        HArg::Mat { rows, cols, s, data } => {
            Val::mat(*rows, *cols, data.iter().map(|m| Val::dec(*m, *s)).collect())
        }
    }
}

/// Módulo mínimo con una función flotante arbitraria (plantilla de pruebas).
fn float_mod(body: &str, sig: &str) -> String {
    format!(
        "module t;\nunit s;\nunit m;\n{}\nbegin\n{}\nend f;\n",
        sig, body
    )
}

// ─── 1. simstat.aba: el corpus M4 completo verifica ────────────────────────

#[test]
fn m4_simstat_acepta_con_obligaciones() {
    let (_m, _env, out) = load_checked("simstat.aba");
    // Dos assume(cond): la tautología y la obligación real.
    assert_eq!(out.assumes.len(), 2, "dos obligaciones assume (sin --prove)");
    assert!(out.assumes.iter().all(|a| a.kind == "cond"), "ambas son kind cond");
}

#[test]
fn m4_prove_descarga_tautologia_por_intervalos() {
    let path = format!("{}/simstat.aba", EX);
    let project = abaco_checker::app::link::discover(&path).expect("clausura");
    let flat = abaco_checker::app::link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, true);
    assert!(out.ok);
    // La tautología (0.0 ≤ 1.0) se descarga; la obligación real queda.
    assert_eq!(out.assumes.len(), 1, "solo la obligación no demostrable queda");
    assert!(
        out.notes.iter().any(|n| n.contains("DESCARGADO por --prove")),
        "falta la nota de descarga: {:?}",
        out.notes
    );
    assert!(out.assumes[0].detail.contains("x"), "la que queda es x ≥ 0");
    // Sin --prove ambas quedan (perfil release solo registra).
    let out0 = check::check_project(&project.main, &flat, false);
    assert_eq!(out0.assumes.len(), 2);
}

// ─── 2. E0701: mezcla implícita de universos y de anchos ───────────────────

#[test]
fn m4_e0701_mezcla_exact_approx() {
    let src = float_mod(
        "    let x = 0.050000 + 1.0f64;\n    return x;",
        "function f(a : Decimal<6, 6>[s]) -> Approx64[s] is",
    );
    let out = check_src(&src);
    assert!(!out.ok, "la mezcla implícita Exact/Approx debe rechazarse");
    assert_eq!(diag_code(&out).map(|c| c.id()), Some("E0701"));
}

#[test]
fn m4_e0701_ancho_mixto_f32_f64() {
    let src = float_mod(
        "    let x = a + b;\n    return x;",
        "function f(a : Approx64[s], b : Approx32[s]) -> Approx64[s] is",
    );
    let out = check_src(&src);
    assert!(!out.ok, "mezclar f32 con f64 debe rechazarse");
    assert_eq!(diag_code(&out).map(|c| c.id()), Some("E0701"));
}

#[test]
fn m4_e0301_unidades_tambien_en_approx() {
    let src = float_mod(
        "    let x = a + b;\n    return x;",
        "function f(a : Approx64[s], b : Approx64[m]) -> Approx64[s] is",
    );
    let out = check_src(&src);
    assert!(!out.ok, "unidades incompatibles en Approx → E0301");
    assert_eq!(diag_code(&out).map(|c| c.id()), Some("E0301"));
}

// ─── 3. P3: flex adopta en Add/Sub; escalar en Mul/Div ─────────────────────

#[test]
fn m4_flex_adota_unidad_en_suma() {
    let src = float_mod(
        "    return a + 1.0f64;",
        "function f(a : Approx64[s]) -> Approx64[s] is",
    );
    let out = check_src(&src);
    assert!(out.ok, "literal sin sufijo adopta [s] en la suma (P3): {:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
}

#[test]
fn m4_div_por_literal_conserva_unidad() {
    // sum(t)/8.0f64 sigue siendo [s]: el literal divide, no convierte.
    let src = float_mod(
        "    return a / 8.0f64;",
        "function f(a : Approx64[s]) -> Approx64[s] is",
    );
    let out = check_src(&src);
    assert!(out.ok, "división por escalar conserva la unidad: {:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
}

#[test]
fn m4_mul_combina_unidades_dimensionales() {
    // [m/s] * [s] → [m]: álgebra dimensional activa en Approx.
    let src = float_mod(
        "    return a * b;",
        "function f(a : Approx64[m/s], b : Approx64[s]) -> Approx64[m] is",
    );
    let out = check_src(&src);
    assert!(out.ok, "mul dimensional m/s · s = m: {:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
}

// ─── 4. Literales: sufijo obligatorio, C-style prohibido ───────────────────

#[test]
fn m4_literal_c_style_rechazado() {
    let src = float_mod(
        "    return a + 1.5;",
        "function f(a : Approx64[s]) -> Approx64[s] is",
    );
    let out = check_src(&src);
    assert!(!out.ok, "literal C-style (sin sufijo flotante explícito… en contexto de mezcla) debe caer en E0701/E0900");
    let code = diag_code(&out).map(|c| c.id()).unwrap_or_default();
    assert!(code == "E0701" || code == "E0900", "código: {}", code);
}

#[test]
fn m4_literal_sufijo_notacion_cientifica() {
    let src = float_mod(
        "    return a + 1e2f64;",
        "function f(a : Approx64[s]) -> Approx64[s] is",
    );
    let out = check_src(&src);
    assert!(out.ok, "1e2f64 con sufijo es válido: {:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
}

// ─── 5. Conversores approx / exact_checked ─────────────────────────────────

#[test]
fn m4_approx_es_total_y_una_sola_vez() {
    let ok = float_mod(
        "    return approx(a);",
        "function f(a : Decimal<6, 6>[s]) -> Approx64[s] is",
    );
    let out = check_src(&ok);
    assert!(out.ok, "approx(Exact) es total: {:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());

    let doble = float_mod(
        "    return approx(approx(a));",
        "function f(a : Decimal<6, 6>[s]) -> Approx64[s] is",
    );
    let out = check_src(&doble);
    assert!(!out.ok, "approx sobre Approx → E9990");
    assert_eq!(diag_code(&out).map(|c| c.id()), Some("E9990"));
}

#[test]
fn m4_exact_checked_parametros_y_e0101() {
    let ok = float_mod(
        "    return exact_checked<12, 6>(a);",
        "function f(a : Approx64[s]) -> Result<Decimal<12, 6>[s]> is",
    );
    let out = check_src(&ok);
    assert!(out.ok, "exact_checked válido: {:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());

    // F > D: exige F ≤ D ≤ 38 (E0101).
    let mal = float_mod(
        "    return exact_checked<4, 6>(a);",
        "function f(a : Approx64[s]) -> Result<Decimal<4, 6>[s]> is",
    );
    let out = check_src(&mal);
    assert!(!out.ok);
    assert_eq!(diag_code(&out).map(|c| c.id()), Some("E0101"));

    // D > 38 también.
    let grande = float_mod(
        "    return exact_checked<40, 6>(a);",
        "function f(a : Approx64[s]) -> Result<Decimal<40, 6>[s]> is",
    );
    let out = check_src(&grande);
    assert!(!out.ok);
    assert_eq!(diag_code(&out).map(|c| c.id()), Some("E0101"));

    // Sin genéricos: aridad → E9990.
    let solo = float_mod(
        "    return exact_checked(a);",
        "function f(a : Approx64[s]) -> Result<Decimal<12, 6>[s]> is",
    );
    let out = check_src(&solo);
    assert!(!out.ok);
    assert_eq!(diag_code(&out).map(|c| c.id()), Some("E9990"));
}

#[test]
fn m4_checked_prohibido_en_approx_e9990() {
    // checked no aplica en Approx (sin intervalos): hint exact_checked.
    let src = float_mod(
        "    return checked(a);",
        "function f(a : Approx64[s]) -> Approx64[s] is",
    );
    let out = check_src(&src);
    assert!(!out.ok);
    assert_eq!(diag_code(&out).map(|c| c.id()), Some("E9990"));
}

// ─── 6. Oráculo: aritmética flotante, matmul, half-even, E0702 ─────────────

fn run_oracle(ir: &abaco_checker::ir::IrModule, func: &str, args: &[HArg]) -> Val {
    let args: Vec<Val> = args.iter().map(harg_to_val).collect();
    interp::Interp::run_entry(ir, func, &args)
        .unwrap_or_else(|e| panic!("oráculo {}: {}", func, e))
}

#[test]
fn m4_oraculo_media_f64() {
    let ir = load_ir("simstat.aba");
    let got = run_oracle(&ir, "media", &[rmat(8, 1, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0])]);
    let (v, w) = got.as_real("media").expect("Real64");
    assert_eq!(w, 64);
    assert!((v - 4.5).abs() <= 1e-12, "media = {} ≠ 4.5", v);
}

#[test]
fn m4_oraculo_media_f32() {
    let ir = load_ir("simstat.aba");
    let got = run_oracle(&ir, "media_f32", &[r32(1.5), r32(2.5)]);
    let (v, w) = got.as_real("media_f32").expect("Real32");
    assert_eq!(w, 32);
    assert!((v - 2.0).abs() <= 1e-6, "media_f32 = {} ≠ 2.0", v);
}

#[test]
fn m4_oraculo_matmul_flotante_orden_ascendente() {
    let ir = load_ir("simstat.aba");
    // v'·v con v = [3, 4] → 9 + 16 = 25 [m²/s²]; reducción ascendente.
    let got = run_oracle(&ir, "energia", &[rmat(2, 1, &[3.0, 4.0])]);
    let (v, _) = got.as_real("energia").expect("Real64");
    assert!((v - 25.0).abs() <= 1e-12, "energia = {} ≠ 25", v);
}

#[test]
fn m4_oraculo_half_even_y_e0702() {
    let ir = load_ir("simstat.aba");
    // half-even: 0.0000005 → escala 6 → 0.5 → redondea a 0 (par).
    let got = run_oracle(&ir, "tick_desde_real", &[r64(0.0000005)]);
    match got {
        Val::ResOk(inner) => {
            assert_eq!(inner.show(), "0.000000", "half-even al par");
        }
        other => panic!("se esperaba Ok, fue {:?}", other.show()),
    }
    // 1e10 con escala 6 → 14 dígitos > 12 → E0702.
    let got = run_oracle(&ir, "tick_desde_real", &[r64(1e10)]);
    assert_eq!(got.show(), "Err(E0702)", "1e10 no cabe en Decimal<12,6>");
    // Pipeline mixto exacto→flotante→exacto.
    let got = run_oracle(&ir, "resumen", &[HArg::Mat { rows: 1, cols: 1, s: 6, data: vec![3141592] }]);
    assert_eq!(got.show(), "Ok(6.283184)", "3.141592 × 2 exacto tras ir y volver");
    // No representable: 123456789.123456 ×2 → 15 dígitos > 12 → E0702.
    let got = run_oracle(
        &ir,
        "resumen",
        &[HArg::Mat { rows: 1, cols: 1, s: 6, data: vec![123456789123456] }],
    );
    assert_eq!(got.show(), "Err(E0702)", "el doble excede el presupuesto de 12 dígitos");
}

// ─── 7. Runtime: assume cond en dev, división por cero ─────────────────────

#[test]
fn m4_e0710_assume_incumplido_en_runtime() {
    let ir = load_ir("simstat.aba");
    // Perfil dev inserta el assert: normaliza(-1.0) rompe x ≥ 0 → E0710.
    let args: Vec<Val> = vec![Val::Real64(-1.0)];
    let err = interp::Interp::run_entry(&ir, "normaliza", &args).expect_err("debe fallar");
    assert_eq!(err.code, "E0710", "assume incumplido → E0710");
    // Cumplida pasa.
    let ok = run_oracle(&ir, "normaliza", &[r64(2.5)]);
    let (v, _) = ok.as_real("normaliza").expect("Real64");
    assert!((v - 2.5).abs() <= 1e-12);
}

#[test]
fn m4_e0601_division_flotante_por_cero() {
    let src = r#"
module d;
unit s;
function f(a : Approx64[s]) -> Approx64[s] is
begin
    return a / 0.0f64;
end f;
"#;
    let module = abaco_checker::syntax::parse_module(src).expect("parse");
    let env = Env::build(&module).expect("entorno");
    let out = check::check_module(&module);
    assert!(out.ok, "div/0 flotante es RUNTIME (E0601), no compile-time");
    let ir = lower_module(&module, &env).expect("bajada");
    let err = interp::Interp::run_entry(&ir, "f", &[Val::Real64(1.0)]).expect_err("debe fallar");
    assert_eq!(err.code, "E0601", "división flotante por cero → E0601");
}

// ─── 8. Golden C99 con TOLERANCIA (§11) ────────────────────────────────────

fn cc_disponible() -> bool {
    std::process::Command::new("cc")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

/// Caso golden Approx: (func, args, valor_oráculo, tolerancia_abs).
struct Golden4 {
    func: &'static str,
    args: Vec<HArg>,
    oracle: f64,
    tol: f64,
}

fn golden_approx() -> Vec<Golden4> {
    vec![
        Golden4 {
            func: "media",
            args: vec![rmat(8, 1, &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0])],
            oracle: 4.5,
            tol: 1e-12,
        },
        Golden4 { func: "media_f32", args: vec![r32(1.5), r32(2.5)], oracle: 2.0, tol: 1e-5 },
        Golden4 { func: "energia", args: vec![rmat(2, 1, &[3.0, 4.0])], oracle: 25.0, tol: 1e-12 },
        Golden4 { func: "normaliza", args: vec![r64(2.5)], oracle: 2.5, tol: 1e-12 },
        Golden4 {
            func: "tiempo_a_real",
            args: vec![HArg::Mat { rows: 8, cols: 1, s: 6, data: vec![50000, 0, 0, 0, 0, 0, 0, 0] }],
            oracle: 0.05,
            tol: 1e-15,
        },
    ]
}

#[test]
fn m4_oraculo_golden_approx() {
    let ir = load_ir("simstat.aba");
    for (i, g) in golden_approx().iter().enumerate() {
        let got = run_oracle(&ir, g.func, &g.args);
        let (v, _) = got.as_real(g.func).expect("Real");
        assert!(
            (v - g.oracle).abs() <= g.tol,
            "caso {} ({}): {} ≠ {} (tol {})",
            i,
            g.func,
            v,
            g.oracle,
            g.tol
        );
    }
}

#[test]
fn m4_golden_c99_approx_con_tolerancia() {
    if !cc_disponible() {
        eprintln!("cc no disponible: prueba omitida");
        return;
    }
    let ir = load_ir("simstat.aba");
    for (i, g) in golden_approx().iter().enumerate() {
        let prog = backend_c::emit_program(&ir, g.func, &g.args).expect("emisión");
        let dir = std::env::temp_dir().join(format!("aba_m4_gold_{}_{}", std::process::id(), i));
        std::fs::create_dir_all(&dir).unwrap();
        let cpath = dir.join("prog.c");
        std::fs::write(&cpath, &prog).unwrap();
        let bpath = dir.join("prog");
        let cc = std::process::Command::new("cc")
            .arg("-std=c99")
            .arg(&cpath)
            .arg("-o")
            .arg(&bpath)
            .output()
            .unwrap();
        assert!(
            cc.status.success(),
            "caso {}: C no compila:\n{}",
            i,
            String::from_utf8_lossy(&cc.stderr)
        );
        let run = std::process::Command::new(&bpath).output().unwrap();
        assert!(run.status.success(), "caso {}: abortó: {}", i, String::from_utf8_lossy(&run.stderr));
        let out = String::from_utf8_lossy(&run.stdout).trim().to_string();
        let vc: f64 = out
            .parse()
            .unwrap_or_else(|e| panic!("caso {}: salida C no numérica «{}»: {}", i, out, e));
        assert!(
            (vc - g.oracle).abs() <= g.tol,
            "caso {} ({}): C99 {} ≠ oráculo {} (tol {})",
            i,
            g.func,
            vc,
            g.oracle,
            g.tol
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

#[test]
fn m4_golden_c99_tramo_exacto_bit_a_bit() {
    // El tramo EXACTO del módulo mixto (resumen: exact→float→exact) sigue
    // siendo bit a bit: Ok(6.283184) idéntico en oráculo y C99.
    if !cc_disponible() {
        eprintln!("cc no disponible: prueba omitida");
        return;
    }
    let ir = load_ir("simstat.aba");
    let args = vec![HArg::Mat { rows: 1, cols: 1, s: 6, data: vec![3141592] }];
    let oracle = run_oracle(&ir, "resumen", &args);
    assert_eq!(oracle.show(), "Ok(6.283184)");
    let prog = backend_c::emit_program(&ir, "resumen", &args).expect("emisión");
    let dir = std::env::temp_dir().join(format!("aba_m4_exact_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cpath = dir.join("prog.c");
    std::fs::write(&cpath, &prog).unwrap();
    let bpath = dir.join("prog");
    let cc = std::process::Command::new("cc")
        .arg("-std=c99")
        .arg(&cpath)
        .arg("-o")
        .arg(&bpath)
        .output()
        .unwrap();
    assert!(cc.status.success(), "C no compila:\n{}", String::from_utf8_lossy(&cc.stderr));
    let run = std::process::Command::new(&bpath).output().unwrap();
    assert!(run.status.success(), "abortó: {}", String::from_utf8_lossy(&run.stderr));
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).trim(),
        "Ok(6.283184)",
        "el tramo Exact debe ser bit a bit (§11)"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m4_golden_c99_assume_incumplido_aborta() {
    // Espejo C de E0710: el assert emitido por assume aborta en runtime.
    if !cc_disponible() {
        eprintln!("cc no disponible: prueba omitida");
        return;
    }
    let ir = load_ir("simstat.aba");
    let prog = backend_c::emit_program(&ir, "normaliza", &[r64(-1.0)]).expect("emisión");
    let dir = std::env::temp_dir().join(format!("aba_m4_assume_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cpath = dir.join("prog.c");
    std::fs::write(&cpath, &prog).unwrap();
    let bpath = dir.join("prog");
    let cc = std::process::Command::new("cc")
        .arg("-std=c99")
        .arg(&cpath)
        .arg("-o")
        .arg(&bpath)
        .output()
        .unwrap();
    assert!(cc.status.success(), "C no compila:\n{}", String::from_utf8_lossy(&cc.stderr));
    let run = std::process::Command::new(&bpath).output().unwrap();
    assert!(!run.status.success(), "assume incumplido DEBE abortar en C (perfil dev)");
    assert!(
        String::from_utf8_lossy(&run.stderr).contains("assume"),
        "el abort menciona assume: {}",
        String::from_utf8_lossy(&run.stderr)
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── 9. ABI: la firma flotante sale al header ──────────────────────────────

#[test]
fn m4_abi_decl_flotante_en_header() {
    let ir = load_ir("simstat.aba");
    let f = ir.find("tiempo_a_real").expect("fn export");
    let decl = backend_c::emit_abi_decl(&ir, f).expect("decl");
    assert!(decl.contains("double abaco_simstat_tiempo_a_real"), "firma: {}", decl);
    assert!(decl.contains("const aba_i128 *"), "matriz exacta por puntero");
    let header = backend_c::emit_header(&ir).expect("header");
    assert!(header.contains("ABA_ABI_VERSION"), "header con versión");
}
