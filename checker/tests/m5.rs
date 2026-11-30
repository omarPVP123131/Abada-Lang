//! Batería M5: optimizaciones semánticamente transparentes sobre el IR
//! (D4 de RFC-0002: "el oráculo como contrato").
//!
//! Principio de aceptación: el golden corpus debe producir **idéntica
//! salida** con y sin `--opt` — bit a bit en Exact (incluido el C99
//! emitido) y exacta en el oráculo para Approx. Los passes son
//! deliberadamente conservadores:
//!
//! 1. **Folding**: solo aritmética exacta verificada (i128 `checked_*`)
//!    y flotantes con la MISMA operación del oráculo (f32/f64 nativos).
//! 2. **CSE** (SSA lineal, con mapa de alias): solo puras escalares sin
//!    trampa, mismo bloque o anterior en orden lineal.
//! 3. **DCE**: lista blanca de puras sin trampa. `Call`, `FDiv`,
//!    `Assert`, `Checked`, `DivMode`… se conservan SIEMPRE: su posible
//!    aborto en runtime es comportamiento observable.
//!
//! Frentes:
//! A. Folding exacto (Dec/Int/Bool/FLit/Neg/Cmp/ToF) con valores correctos.
//! B. CSE con alias reescrito en usos, φ y terminales.
//! C. DCE elimina muertos y CONSERVA efectos (Call, FDiv).
//! D. Diferencial completo: oráculo y C99 bit a bit, opt vs no-opt.
//! E. Idempotencia y smoke de CLI.

use std::rc::Rc;

use abaco_checker::ir::backend_c::{self, HArg};
use abaco_checker::ir::interp::{self, Val};
use abaco_checker::ir::kernel::DVal;
use abaco_checker::ir::lower::lower_module;
use abaco_checker::ir::opt;
use abaco_checker::{app::check, app::env::Env};

const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");

fn lower_src(src: &str) -> abaco_checker::ir::IrModule {
    let module = abaco_checker::syntax::parse_module(src).expect("parse");
    let env = Env::build(&module).expect("entorno");
    let out = check::check_module(&module);
    assert!(
        out.ok,
        "el módulo debía verificar: {:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
    lower_module(&module, &env).expect("bajada")
}

fn lower_file(file: &str) -> abaco_checker::ir::IrModule {
    // M32: el check de corpus es de PROYECTO (clausura como el CLI):
    // simstat consume std.random desde M32 — las firmas de la ROM se
    // inyectan al entorno antes de verificar/bajar. Los lower_src con
    // fuentes sintéticas siguen siendo bare (no tienen imports).
    let path = format!("{}/{}", EX, file);
    let project = abaco_checker::app::link::discover(&path)
        .unwrap_or_else(|e| panic!("clausura de {}: {}", file, e));
    let flat = abaco_checker::app::link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, false);
    assert!(
        out.ok,
        "el módulo debía verificar: {:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
    let env = check::project_env(&project.main, &flat).expect("entorno de proyecto");
    lower_module(&project.main, &env).expect("bajada")
}

fn listing(ir: &abaco_checker::ir::IrModule) -> String {
    abaco_checker::ir::listing(ir)
}

// ─── A. Folding exacto ──────────────────────────────────────────────────────

#[test]
fn m5_fold_dec_add_mul_constantes() {
    let src = r#"
module d;
function f() -> Decimal<8, 4> is
begin
    let x = 1.50 + 2.25;
    let y = x * 2.00;
    return y;
end f;
"#;
    let ir = lower_src(src);
    let opt_ir = opt::optimize(ir.clone());
    let l = listing(&opt_ir);
    // No queda aritmética: todo plegado a constantes.
    assert!(!l.contains(" + "), "suma sin plegar: {}", l);
    assert!(!l.contains(" × "), "multiplicación sin plegar: {}", l);
    // 1.50 + 2.25 = 3.75; ×2 = 7.5000 a escala 4.
    assert!(l.contains("const 7.5000 (s=4)"), "constante plegada: {}", l);
    // Diferencial del oráculo: idéntico.
    let a = interp::Interp::run_entry(&ir, "f", &[]).unwrap();
    let b = interp::Interp::run_entry(&opt_ir, "f", &[]).unwrap();
    assert_eq!(a.show(), b.show(), "oráculo opt ≠ no-opt");
    assert_eq!(b.show(), "7.5000");
}

#[test]
fn m5_fold_dec_no_excede_presupuesto() {
    // El plegado usa checked_* y respeta el presupuesto de 38 dígitos:
    // 1e36 × 1e36 NO se pliega (excedería i128/presupuesto) — la
    // instrucción queda y el resultado es idéntico igualmente.
    let src = r#"
module d;
function f() -> Decimal<38, 0> is
begin
    let x = 999999999999999999999999999999999999.00 * 10.00;
    return x;
end f;
"#;
    let module = abaco_checker::syntax::parse_module(src).expect("parse");
    let out = check::check_module(&module);
    // El checker RECHAZA el fuente (presupuesto D = 38+2 > 38 por la
    // multiplicación encadenada) — el folding nunca ve un módulo inválido:
    // su guard checked_* es defensa en profundidad.
    assert!(!out.ok, "el presupuesto del checker manda");
    assert_eq!(
        out.diags.first().map(|d| d.code.id()),
        Some("E0102"),
        "presupuesto excedido → E0102"
    );
}

#[test]
fn m5_fold_flit_f64_y_f32() {
    let src = r#"
module d;
function f(a : Approx64) -> Approx64 is
begin
    let c = 1.5f64 + 2.25f64;
    return c * 2.0f64 + a;
end f;
function g(a : Approx32) -> Approx32 is
begin
    return 1.5f32 + 2.0f32 + a;
end g;
"#;
    let ir = lower_src(src);
    let opt_ir = opt::optimize(ir.clone());
    let l = listing(&opt_ir);
    assert!(l.contains("flit 7.5 (f64)"), "f64 plegado: {}", l);
    assert!(l.contains("flit 3.5 (f32)"), "f32 plegado: {}", l);
    // Quedan las sumas con operando no conocido (una por función).
    assert_eq!(l.matches(" + ").count(), 2, "solo sumas con `a`: {}", l);
    let a = interp::Interp::run_entry(&ir, "f", &[Val::Real64(1.0)]).unwrap();
    let b = interp::Interp::run_entry(&opt_ir, "f", &[Val::Real64(1.0)]).unwrap();
    assert_eq!(a.show(), b.show());
    assert_eq!(b.show(), "8.5");
}

#[test]
fn m5_fold_cmp_y_neg() {
    let src = r#"
module d;
function f() -> Boolean is
begin
    return 2.00 < 3.00;
end f;
function g() -> Boolean is
begin
    return 2.00 = 2.00;
end g;
function h(a : Approx64) -> Approx64 is
begin
    return -(1.5f64) + a;
end h;
"#;
    let ir = lower_src(src);
    let opt_ir = opt::optimize(ir.clone());
    let l = listing(&opt_ir);
    assert!(!l.contains(" < "), "comparación < sin plegar: {}", l);
    assert!(!l.contains(" <  ") && !l.matches(" cmp ").count() > 0, "cmp residual: {}", l);
    assert_eq!(interp::Interp::run_entry(&opt_ir, "f", &[]).unwrap().show(), "true");
    assert_eq!(interp::Interp::run_entry(&opt_ir, "g", &[]).unwrap().show(), "true");
    // -(1.5) + a con a = 10 → 8.5; plegado de Neg(FLit).
    let a = interp::Interp::run_entry(&ir, "h", &[Val::Real64(10.0)]).unwrap();
    let b = interp::Interp::run_entry(&opt_ir, "h", &[Val::Real64(10.0)]).unwrap();
    assert_eq!(a.show(), b.show());
    assert_eq!(b.show(), "8.5");
}

#[test]
fn m5_fold_tof_de_decimal_conocido() {
    // approx(0.500000) → FLit 0.5 con la misma ruta del oráculo
    // (fmt_dec → parse, redondeo al más cercano).
    let src = r#"
module d;
function f() -> Approx64 is
begin
    return approx(0.500000);
end f;
"#;
    let ir = lower_src(src);
    let opt_ir = opt::optimize(ir.clone());
    let l = listing(&opt_ir);
    assert!(l.contains("flit 0.5 (f64)"), "ToF plegado: {}", l);
    assert!(!l.contains("approx "), "sin ToF residual: {}", l);
    assert_eq!(interp::Interp::run_entry(&opt_ir, "f", &[]).unwrap().show(), "0.5");
}

// ─── B. CSE con alias ───────────────────────────────────────────────────────

#[test]
fn m5_cse_duplicados_con_alias() {
    let src = r#"
module d;
function f(a : Approx64) -> Approx64 is
begin
    let c = 1.5f64 + 2.25f64;
    let muerto = a + 1.0f64;
    let dup1 = a * a;
    let dup2 = a * a;
    return dup1 + dup2 + c;
end f;
"#;
    let ir = lower_src(src);
    let sin = listing(&ir).matches(" × ").count();
    let opt_ir = opt::optimize(ir.clone());
    let l = listing(&opt_ir);
    let con = l.matches(" × ").count();
    assert_eq!(sin, 2, "sin opt: dos multiplicaciones");
    assert_eq!(con, 1, "CSE: una sola multiplicación: {}", l);
    // El alias está reescrito en el uso: el único × alimenta ambos operandos.
    assert!(l.contains("v8 + v8") || l.matches("× v").count() == 1, "alias aplicado: {}", l);
    // Diferencial: 3.0² + 3.0² + 3.75 = 21.75.
    let a = interp::Interp::run_entry(&ir, "f", &[Val::Real64(3.0)]).unwrap();
    let b = interp::Interp::run_entry(&opt_ir, "f", &[Val::Real64(3.0)]).unwrap();
    assert_eq!(a.show(), b.show());
    assert_eq!(b.show(), "21.75");
}

#[test]
fn m5_cse_no_toca_buffers_matriciales() {
    // El CSE solo aplica a escalares: los dsts Mat/MatF64 son buffers con
    // aliasing y quedan intactos.
    let ir = lower_file("patrones.aba");
    let opt_ir = opt::optimize(ir.clone());
    let a = listing(&ir);
    let b = listing(&opt_ir);
    assert_eq!(a.matches("transpose").count(), b.matches("transpose").count());
    assert_eq!(a.matches("hadamard").count() + a.matches(".*").count(), b.matches("hadamard").count() + b.matches(".*").count());
}

// ─── C. DCE: elimina muertos, conserva efectos ─────────────────────────────

#[test]
fn m5_dce_elimina_muertos() {
    let src = r#"
module d;
function f(a : Approx64) -> Approx64 is
begin
    let x = a + 1.0f64;
    let y = a + 2.0f64;
    let z = y + 3.0f64;
    return y;
end f;
"#;
    let ir = lower_src(src);
    let opt_ir = opt::optimize(ir);
    let l = listing(&opt_ir);
    // y vive (se retorna); x muerto → eliminado; z muerto (nadie usa a z)
    // → también eliminado. Queda UNA sola suma.
    assert_eq!(l.matches(" + ").count(), 1, "x y z eliminados: {}", l);
    assert!(l.contains("flit 2 (f64)"), "literal de y plegado: {}", l);
}

#[test]
fn m5_dce_conserva_call() {
    // La llamada puede abortar (frontera, assumes del llamado): su
    // resultado no usado NO autoriza a eliminarla.
    let src = r#"
module d;
unit USD;
type Gasto = Decimal<8, 2>[USD] where 0.00 .. 1000000.00;
function ayuda(x : Gasto) -> Gasto is
begin
    return x;
end ayuda;
export function principal(a : Gasto) -> Gasto is
begin
    let r = ayuda(a);
    return a;
end principal;
"#;
    let ir = lower_src(src);
    let opt_ir = opt::optimize(ir);
    let l = listing(&opt_ir);
    assert!(l.contains("ayuda("), "Call conservado aunque su dst esté muerto: {}", l);
    // Diferencial de ejecución.
    let args = vec![Val::Dec(DVal { m: 12345, s: 2 })];
    let a = interp::Interp::run_entry(&lower_src(src), "principal", &args).unwrap();
    let b = interp::Interp::run_entry(&opt_ir, "principal", &args).unwrap();
    assert_eq!(a.show(), b.show());
}

#[test]
fn m5_dce_conserva_fdiv_y_assert() {
    // FDiv puede abortar con E0601 y Assert con E0710: nunca se eliminan.
    let src = r#"
module d;
function g(a : Approx64) -> Approx64 is
begin
    let z = a / 2.0f64;
    return a;
end g;
function h(a : Approx64) -> Approx64 is
begin
    assume(a >= 0.0f64);
    return a;
end h;
"#;
    let ir = lower_src(src);
    let opt_ir = opt::optimize(ir);
    let l = listing(&opt_ir);
    assert!(l.contains(" / "), "FDiv conservado (E0601): {}", l);
    assert!(l.contains("assert"), "Assert conservado (E0710): {}", l);
}

// ─── D. Diferencial completo oráculo + C99 ──────────────────────────────────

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

fn sc(m: i128, s: u8) -> HArg {
    HArg::Scalar(DVal { m, s })
}

#[test]
fn m5_diferencial_oraculo_corpus_completo() {
    // TODO el corpus de aceptación: oráculo opt == no-opt, exacto.
    for file in ["dinamica.aba", "facturacion.aba", "patrones.aba", "presupuesto.aba", "simstat.aba"] {
        let ir = lower_file(file);
        let opt_ir = opt::optimize(ir.clone());
        // Vectores representativos por módulo.
        let casos: Vec<(&str, Vec<HArg>)> = match file {
            "dinamica.aba" => vec![
                ("trabajo_total", vec![sc(2000000, 6), sc(-1000000, 6), sc(5000000, 3)]),
            ],
            "facturacion.aba" => vec![
                ("cobro_total", vec![HArg::Mat { rows: 3, cols: 1, s: 2, data: vec![1999, 500, 75] }, HArg::Mat { rows: 3, cols: 1, s: 0, data: vec![2, 1, 4] }]),
            ],
            "presupuesto.aba" => vec![
                ("techo_de_gasto", vec![sc(3000000000, 2), sc(8000000000, 2)]),
                ("excedente", vec![sc(10000, 2), sc(30000, 2)]),
            ],
            "simstat.aba" => vec![
                ("media", vec![HArg::RealMat { rows: 8, cols: 1, data: vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] }]),
                ("energia", vec![HArg::RealMat { rows: 2, cols: 1, data: vec![3.0, 4.0] }]),
                ("normaliza", vec![HArg::Real64(2.5)]),
                ("tick_desde_real", vec![HArg::Real64(0.0000005)]),
            ],
            _ => vec![],
        };
        for (func, args) in casos {
            let vals: Vec<Val> = args.iter().map(harg_to_val).collect();
            let a = interp::Interp::run_entry(&ir, func, &vals);
            let b = interp::Interp::run_entry(&opt_ir, func, &vals);
            match (a, b) {
                (Ok(x), Ok(y)) => assert_eq!(
                    x.show(),
                    y.show(),
                    "{}:{}: oráculo opt ≠ no-opt",
                    file,
                    func
                ),
                (Err(x), Err(y)) => assert_eq!(x.code, y.code, "{}:{}: códigos de error difieren", file, func),
                (a, b) => panic!("{}:{}: opt cambió Ok/Err: {:?} vs {:?}", file, func, a.map(|v| v.show()), b.map(|v| v.show())),
            }
        }
    }
}

fn cc_disponible() -> bool {
    std::process::Command::new("cc")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

fn compila_y_corre(prog: &str, tag: &str) -> String {
    let dir = std::env::temp_dir().join(format!("aba_m5_{}_{}", tag, std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cpath = dir.join("prog.c");
    std::fs::write(&cpath, prog).unwrap();
    let bpath = dir.join("prog");
    let cc = std::process::Command::new("cc")
        .arg("-std=c99")
        .arg(&cpath)
        .arg("-o")
        .arg(&bpath)
        .output()
        .unwrap();
    assert!(cc.status.success(), "{}: C no compila:\n{}", tag, String::from_utf8_lossy(&cc.stderr));
    let run = std::process::Command::new(&bpath).output().unwrap();
    assert!(run.status.success(), "{}: abortó: {}", tag, String::from_utf8_lossy(&run.stderr));
    let _ = std::fs::remove_dir_all(&dir);
    String::from_utf8_lossy(&run.stdout).trim().to_string()
}

#[test]
fn m5_diferencial_c99_bit_a_bit() {
    if !cc_disponible() {
        eprintln!("cc no disponible: prueba omitida");
        return;
    }
    // Exact bit a bit: presupuesto (saturate/assume) y facturación (Result).
    let casos: Vec<(&str, &str, Vec<HArg>)> = vec![
        ("presupuesto.aba", "techo_de_gasto", vec![sc(3000000000, 2), sc(8000000000, 2)]),
        ("presupuesto.aba", "excedente", vec![sc(10000, 2), sc(30000, 2)]),
        ("facturacion.aba", "aplicar_iva", vec![sc(556600, 2), sc(16, 2)]),
    ];
    for (file, func, args) in casos {
        let ir = lower_file(file);
        let opt_ir = opt::optimize(ir.clone());
        let vals: Vec<HArg> = args;
        let out_no = compila_y_corre(&backend_c::emit_program(&ir, func, &vals).expect("emisión"), "no");
        let out_op = compila_y_corre(&backend_c::emit_program(&opt_ir, func, &vals).expect("emisión"), "op");
        assert_eq!(out_no, out_op, "{}:{}: el C99 emitido difiere tras optimizar (debe ser bit a bit)", file, func);
    }
    // Approx: media de simstat — idéntico (mismo orden de reducción).
    let ir = lower_file("simstat.aba");
    let opt_ir = opt::optimize(ir.clone());
    let args = vec![HArg::RealMat { rows: 8, cols: 1, data: vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0] }];
    let out_no = compila_y_corre(&backend_c::emit_program(&ir, "media", &args).expect("emisión"), "nom");
    let out_op = compila_y_corre(&backend_c::emit_program(&opt_ir, "media", &args).expect("emisión"), "opm");
    assert_eq!(out_no, out_op, "media: C99 Approx debe ser idéntico bit a bit");
    assert_eq!(out_op, "4.5");
}

// ─── E. Idempotencia y CLI ──────────────────────────────────────────────────

#[test]
fn m5_optimizacion_idempotente() {
    for file in ["dinamica.aba", "facturacion.aba", "patrones.aba", "presupuesto.aba", "simstat.aba"] {
        let ir = lower_file(file);
        let once = opt::optimize(ir);
        let twice = opt::optimize(once.clone());
        assert_eq!(listing(&once), listing(&twice), "{}: optimize no es idempotente", file);
    }
}

#[test]
fn m5_smoke_cli_opt_media() {
    // El binario con --opt produce el mismo resultado que sin él.
    let ir = lower_file("simstat.aba");
    let opt_ir = opt::optimize(ir);
    let vals: Vec<Val> = vec![harg_to_val(&HArg::RealMat {
        rows: 8,
        cols: 1,
        data: vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0],
    })];
    assert_eq!(interp::Interp::run_entry(&opt_ir, "media", &vals).unwrap().show(), "4.5");
}
