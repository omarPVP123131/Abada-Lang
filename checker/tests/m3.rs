//! Batería M3: frontera FFI, manifiesto de supuestos, presupuesto de
//! memoria estática y primer módulo real (física + factura en un solo
//! programa C).
//!
//! Frentes:
//! 1. **Checker**: `assume`/`saturate` descargan el estrechamiento con
//!    registro en el manifiesto (`presupuesto.aba` aceptado).
//! 2. **Frontera**: el oráculo rechaza al llamador que miente (dims
//!    inconsistentes o fuera de cota) — E0401 "frontera".
//! 3. **ABI C99**: header emitido con prototipos; wrapper con guardas; el
//!    binario compila y ABORTA con mensaje "frontera" si le mienten.
//! 4. **Golden presupuesto**: 4 vectores, oráculo y C99 bit a bit.
//! 5. **Memoria**: presupuesto por función y del módulo (buffers de pila).
//! 6. **Demo real**: dinamica + facturacion enlazados en un programa C.

use std::rc::Rc;

use abada_checker::app::check;
use abada_checker::app::env::Env;
use abada_checker::domain::diag::Span;
use abada_checker::ir::backend_c::{self, HArg};
use abada_checker::ir::interp::{self, Val};
use abada_checker::ir::kernel::DVal;
use abada_checker::ir::lower::lower_module;

const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
const GEN: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/gen");

fn load(file: &str) -> (abada_checker::lang::ast::Module, Env) {
    let path = format!("{}/{}", EX, file);
    let src = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("no se pudo leer {}: {}", path, e));
    let module = abada_checker::syntax::parse_module(&src).expect("parse");
    let env = Env::build(&module).expect("entorno");
    (module, env)
}

fn load_checked(file: &str) -> (abada_checker::lang::ast::Module, Env, check::CheckOutcome) {
    let (m, env) = load(file);
    let out = check::check_module(&m);
    assert!(out.ok, "{} debía verificar: {:?}", file, out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
    (m, env, out)
}

fn load_ir(file: &str) -> abada_checker::ir::IrModule {
    let (m, env, out) = load_checked(file);
    let _ = out;
    lower_module(&m, &env).expect("bajada")
}

fn sc(m: i128, s: u8) -> HArg {
    HArg::Scalar(DVal { m, s })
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

// ─── 1. checker: assume y saturate descargan con registro ──────────────────

#[test]
fn m3_presupuesto_acepta_con_manifiesto() {
    let (_m, _env, out) = load_checked("presupuesto.aba");
    // saturate: advertencia registrada.
    assert!(
        out.notes.iter().any(|n| n.contains("saturate registrado")),
        "falta la advertencia de saturate en el manifiesto"
    );
    // assume: obligación estructurada con función, detalle y span.
    assert_eq!(out.assumes.len(), 1, "una obligación assume registrada");
    let a = &out.assumes[0];
    assert_eq!(a.func, "excedente");
    assert_eq!(a.detail, "assume(delta)");
    assert_ne!(a.span, Span::synthetic(), "el span debe ser real (línea:columna)");
    assert!(a.span.line >= 30, "span del assume apunta al fuente: {}", a.span.line);
}

#[test]
fn m3_sin_estrategia_sigue_rechazando_e0501() {
    // El estrechamiento SIN assume/saturate/checked sigue siendo E0501:
    // techo_de_gasto sin saturate no cabe (suma hasta 2e10 > techo 1e10).
    let src = r#"
module sinestrategia;
unit USD;
type Gasto = Decimal<12, 2>[USD] where 0.00 .. 9999999999.99;
function suma(a : Gasto, b : Gasto) -> Gasto is
begin
    return a + b;
end suma;
"#;
    let module = abada_checker::syntax::parse_module(src).expect("parse");
    let env = Env::build(&module).expect("env");
    let out = check::check_module(&module);
    assert!(!out.ok, "sin estrategia debe rechazarse");
    assert_eq!(out.diags[0].code.id(), "E0501");
    let _ = env;
}

// ─── 2. frontera: el oráculo rechaza al llamador que miente ────────────────

#[test]
fn m3_frontera_cota_de_generico_en_oraculo() {
    let ir = load_ir("dinamica.aba");
    // masa_total exige N ∈ 1..1024: con N = 2000, el llamador miente.
    let data = vec![Val::dec(1000, 3); 2000];
    let args = vec![Val::mat(2000, 1, data)];
    let e = interp::Interp::run_entry(&ir, "masa_total", &args).unwrap_err();
    assert_eq!(e.code, "E0401", "{}", e.msg);
    assert!(e.msg.contains("frontera"), "{}", e.msg);
    assert!(e.msg.contains("1..1024"), "{}", e.msg);
}

#[test]
fn m3_frontera_dims_ligadas_a_valores_distintos() {
    let ir = load_ir("dinamica.aba");
    // fuerzas 3×1 pero distancias 5×1: N no puede ser ambos.
    let args = vec![
        Val::mat(3, 1, vec![Val::dec(10000, 4), Val::dec(10000, 4), Val::dec(10000, 4)]),
        Val::mat(5, 1, vec![Val::dec(1000, 3); 5]),
    ];
    let e = interp::Interp::run_entry(&ir, "trabajo_total", &args).unwrap_err();
    assert_eq!(e.code, "E0401");
    assert!(e.msg.contains("valores distintos"), "{}", e.msg);
}

#[test]
fn m3_frontera_explicito_contra_datos_reales() {
    // demo_gravedad llama calcular_dinamica<8>; si el argumento tuviera otras
    // filas, la igualdad explícito↔datos debe fallar en frontera.
    let ir = load_ir("dinamica.aba");
    let (m, env, _) = load_checked("dinamica.aba");
    let _ = (m, env);
    let args = vec![Val::mat(3, 1, vec![Val::dec(1000, 3); 3])]; // 3 filas ≠ <8> del cuerpo
    let e = interp::Interp::run_entry(&ir, "demo_gravedad", &args).unwrap_err();
    assert!(e.msg.contains("valores distintos"), "{}", e.msg);
}

// ─── 3. ABI C99: header + guardas que abortan al mentiroso ─────────────────

#[test]
fn m3_header_abi_con_prototipos_y_version() {
    let ir = load_ir("dinamica.aba");
    let h = backend_c::emit_header(&ir).expect("header");
    assert!(h.contains("#define ABA_ABI_VERSION 1"));
    assert!(h.contains("aba_res abada_dinamica_trabajo_total("));
    assert!(h.contains("void abada_dinamica_calcular_dinamica("));
    assert!(h.contains("ABA_ABI_DINAMICA_H"));
    // Los genéricos derivables NO aparecen como parámetro (viene de los datos).
    assert!(!h.contains("n_N_PARTICULAS"), "N_PARTICULAS se deriva de masas_rows");
    let irp = load_ir("patrones.aba");
    let hp = backend_c::emit_header(&irp).expect("header patrones");
    assert!(hp.contains("aba_i128 abada_patrones_mitad(aba_i128 monto);"));
}

#[test]
fn m3_wrapper_abi_guardas_en_el_c() {
    let ir = load_ir("dinamica.aba");
    let c = backend_c::emit_module(&ir);
    assert!(
        c.contains("if (!(g_N == distancias_rows)) aba_abort(\"frontera"),
        "guarda de consistencia de dims ausente"
    );
    assert!(
        c.contains("frontera: la dim N sale de la cota declarada 1..1024"),
        "guarda de cota ausente"
    );
}

fn cc_disponible() -> bool {
    std::process::Command::new("cc").arg("--version").output().map(|o| o.status.success()).unwrap_or(false)
}

#[test]
fn m3_binario_abi_aborta_al_llamador_mentiroso() {
    if !cc_disponible() {
        eprintln!("cc no disponible: prueba diferencial omitida");
        return;
    }
    let ir = load_ir("dinamica.aba");
    let c = backend_c::emit_module(&ir);
    let dir = std::env::temp_dir().join(format!("aba_m3_border_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let cpath = dir.join("dinamica.c");
    let mpath = dir.join("main.c");
    std::fs::write(&cpath, &c).unwrap();
    // El llamador miente: fuerzas con 2000 filas (cota 1..1024).
    std::fs::write(
        &mpath,
        r#"
#include <stdint.h>
typedef __int128 aba_i128;
typedef struct { int ok; int err; aba_i128 m; } aba_res;
aba_res abada_dinamica_trabajo_total(const aba_i128 *, int64_t, int64_t, const aba_i128 *, int64_t, int64_t);
static aba_i128 f[3], d[5];
int main(void) {
    aba_res r = abada_dinamica_trabajo_total(f, 2000, 1, d, 5, 1);
    return r.ok ? 0 : 2;
}
"#,
    )
    .unwrap();
    let bpath = dir.join("prog");
    let cc = std::process::Command::new("cc")
        .arg("-std=c11")
        .arg(&cpath)
        .arg(&mpath)
        .arg("-o")
        .arg(&bpath)
        .output()
        .expect("cc");
    assert!(cc.status.success(), "el C con ABI no compila:\n{}", String::from_utf8_lossy(&cc.stderr));
    let run = std::process::Command::new(&bpath).output().expect("run");
    assert!(!run.status.success(), "el mentiroso debía abortar");
    let err = String::from_utf8_lossy(&run.stderr);
    assert!(err.contains("frontera"), "stderr: {}", err);
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── 4. golden presupuesto: oráculo y C99 ──────────────────────────────────

struct Golden3 {
    func: &'static str,
    args: Vec<HArg>,
    expected: &'static str,
    why: &'static str,
}

fn golden_presupuesto() -> Vec<Golden3> {
    vec![
        Golden3 {
            func: "techo_de_gasto",
            args: vec![sc(300000000000, 2), sc(800000000000, 2)],
            expected: "9999999999.99",
            why: "1.1e10 excede el techo → saturate recorta al rango del destino",
        },
        Golden3 {
            func: "techo_de_gasto",
            args: vec![sc(10000, 2), sc(20000, 2)],
            expected: "300.00",
            why: "sin recorte: 300.00 cabe",
        },
        Golden3 {
            func: "excedente",
            args: vec![sc(50000, 2), sc(30000, 2)],
            expected: "Ok(200.00)",
            why: "delta = 200.00 cumple la obligación declarada (0 ≤ delta)",
        },
        Golden3 {
            func: "excedente",
            args: vec![sc(10000, 2), sc(30000, 2)],
            expected: "Ok(-200.00)",
            why: "obligación INCUMPLIDA: assume NO chequea en runtime — la descarga es de prueba (M4 --prove)",
        },
    ]
}

#[test]
fn m3_golden_oraculo_presupuesto() {
    let ir = load_ir("presupuesto.aba");
    for (i, g) in golden_presupuesto().iter().enumerate() {
        let args: Vec<Val> = g.args.iter().map(harg_to_val).collect();
        let got = interp::Interp::run_entry(&ir, g.func, &args)
            .unwrap_or_else(|e| panic!("caso {} ({}): {}", i, g.func, e));
        assert_eq!(got.show(), g.expected, "caso {} ({}): {}", i, g.func, g.why);
    }
}

#[test]
fn m3_golden_c99_presupuesto_bit_a_bit() {
    if !cc_disponible() {
        eprintln!("cc no disponible: prueba omitida");
        return;
    }
    let ir = load_ir("presupuesto.aba");
    for (i, g) in golden_presupuesto().iter().enumerate() {
        let prog = backend_c::emit_program(&ir, g.func, &g.args).expect("emisión");
        let dir = std::env::temp_dir().join(format!("aba_m3_gold_{}_{}", std::process::id(), i));
        std::fs::create_dir_all(&dir).unwrap();
        let cpath = dir.join("prog.c");
        std::fs::write(&cpath, &prog).unwrap();
        let bpath = dir.join("prog");
        let cc = std::process::Command::new("cc").arg("-std=c99").arg(&cpath).arg("-o").arg(&bpath).output().unwrap();
        assert!(cc.status.success(), "caso {}: C no compila:\n{}", i, String::from_utf8_lossy(&cc.stderr));
        let run = std::process::Command::new(&bpath).output().unwrap();
        assert!(run.status.success(), "caso {}: abortó: {}", i, String::from_utf8_lossy(&run.stderr));
        assert_eq!(
            String::from_utf8_lossy(&run.stdout).trim(),
            g.expected,
            "caso {} ({}): C99 ≠ oráculo",
            i,
            g.func
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ─── 5. presupuesto de memoria estática ────────────────────────────────────

#[test]
fn m3_memoria_demo_gravedad_acotada() {
    let ir = load_ir("dinamica.aba");
    let budgets = abada_checker::ir::mem::budget(&ir);
    let dg = budgets.iter().find(|b| b.fn_name == "demo_gravedad").unwrap();
    // buffers: gravedad 1×3 + retorno de calcular_dinamica<8> 8×3 = 27 celdas.
    assert_eq!(dg.cells, Some(27), "celdas de demo_gravedad");
    let esperado = 27 * 16 + (dg.n_regs as u64) * 16;
    assert_eq!(dg.bytes, Some(esperado));
    // calcular_dinamica tiene genérico SIN cota (N_PARTICULAS : Dim):
    let cd = budgets.iter().find(|b| b.fn_name == "calcular_dinamica").unwrap();
    assert_eq!(cd.cells, None, "sin cota declarada el presupuesto es indefinido");
    // trabajo_total no tiene buffers de matriz (solo escalares).
    let tt = budgets.iter().find(|b| b.fn_name == "trabajo_total").unwrap();
    assert_eq!(tt.cells, Some(0));
    assert_eq!(tt.bytes, Some((tt.n_regs as u64) * 16));
}

#[test]
fn m3_memoria_presupuesto_pequeno() {
    let ir = load_ir("presupuesto.aba");
    let budgets = abada_checker::ir::mem::budget(&ir);
    let total = abada_checker::ir::mem::module_total(&budgets).expect("módulo acotado");
    assert_eq!(total, 112, "2 funciones: (4+3) registros × 16 B, sin buffers de matriz");
}

// ─── 6. primer módulo real: física + factura en un programa C ──────────────

#[test]
fn m3_demo_real_end_to_end() {
    if !cc_disponible() {
        eprintln!("cc no disponible: demo omitida");
        return;
    }
    let ir_d = load_ir("dinamica.aba");
    let ir_f = load_ir("facturacion.aba");
    let dir = std::env::temp_dir().join(format!("aba_m3_demo_{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::write(dir.join("dinamica.c"), backend_c::emit_module(&ir_d)).unwrap();
    std::fs::write(dir.join("dinamica.h"), backend_c::emit_header(&ir_d).unwrap()).unwrap();
    std::fs::write(dir.join("facturacion.c"), backend_c::emit_module(&ir_f)).unwrap();
    std::fs::write(dir.join("facturacion.h"), backend_c::emit_header(&ir_f).unwrap()).unwrap();

    // El demo vive en el workspace: gen/demo_real.c (editable, documentado).
    let demo_src = std::fs::read_to_string(format!("{}/demo_real.c", GEN))
        .unwrap_or_else(|e| panic!("falta gen/demo_real.c: {} (es parte del entregable M3)", e));
    let dpath = dir.join("demo_real.c");
    // El demo incluye "dinamica.h"/"facturacion.h" con comillas: copia al dir.
    std::fs::write(&dpath, &demo_src).unwrap();

    let bpath = dir.join("demo");
    let cc = std::process::Command::new("cc")
        .arg("-std=c11")
        .arg(&dpath)
        .arg(dir.join("dinamica.c"))
        .arg(dir.join("facturacion.c"))
        .arg("-o")
        .arg(&bpath)
        .output()
        .expect("cc");
    assert!(cc.status.success(), "el demo real no compila:\n{}", String::from_utf8_lossy(&cc.stderr));
    let run = std::process::Command::new(&bpath).output().expect("run demo");
    assert!(run.status.success(), "el demo abortó: {}", String::from_utf8_lossy(&run.stderr));
    let out = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    let esperado = "\
F[1][x] = 0.0500
trabajo = Ok(363.1200000)
factura = Ok(421.22)
";
    assert_eq!(out, esperado, "salida del primer módulo real");
    let _ = std::fs::remove_dir_all(&dir);
}
