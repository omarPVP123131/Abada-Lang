//! Batería M2: IR SSA + intérprete de referencia + backend C99.
//!
//! Tres frentes:
//! 1. **Bajada**: los tres ejemplos canónicos bajan a SSA válido (φ de bucle,
//!    unicidad de definiciones, dims resueltas desde los argumentos).
//! 2. **Golden corpus v1**: 22 casos concretos con valor esperado EXACTO —
//!    el intérprete (oráculo) debe reproducirlos uno a uno.
//! 3. **Testing diferencial**: para cada caso golden se emite C99, se
//!    compila con `cc`, se ejecuta y su salida debe coincidir BIT A BIT con
//!    el oráculo (RFC-0002 §11: mismo programa, dos motores, un resultado).

use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};

use abaco_checker::app::check;
use abaco_checker::app::env::Env;
use abaco_checker::ir::backend_c::{self, HArg};
use abaco_checker::ir::interp::{self, Val};
use abaco_checker::ir::kernel::DVal;
use abaco_checker::ir::lower::lower_module;
use abaco_checker::ir::Kind;

const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");

// ─── carga y bajada ─────────────────────────────────────────────────────────

fn load_ir(file: &str) -> abaco_checker::ir::IrModule {
    let path = format!("{}/{}", EX, file);
    let src = std::fs::read_to_string(&path).unwrap_or_else(|e| panic!("no se pudo leer {}: {}", path, e));
    let module = abaco_checker::syntax::parse_module(&src).expect("parse");
    let env = Env::build(&module).expect("entorno");
    let out = check::check_module(&module);
    assert!(out.ok, "{} debía verificar limpio: {:?}", file, out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
    lower_module(&module, &env).expect("bajada a SSA")
}

// ─── golden corpus v1 ───────────────────────────────────────────────────────

struct Golden {
    file: &'static str,
    func: &'static str,
    args: Vec<HArg>,
    /// Salida canónica EXACTA (formato compartido oráculo ↔ C99).
    expected: &'static str,
    /// Nota para el corpus documentado.
    why: &'static str,
}

use HArg::{Fuente, Mat, Scalar};

fn sc(m: i128, s: u8) -> HArg {
    Scalar(DVal { m, s })
}

fn mat1(rows: i64, cols: i64, s: u8, data: &[i128]) -> HArg {
    Mat { rows, cols, s, data: data.to_vec() }
}

fn fuente(m: i128, s: u8) -> HArg {
    Fuente(DVal { m, s })
}

fn harg_to_val(h: &HArg) -> Val {
    match h {
        Scalar(d) => Val::Dec(*d),
        Fuente(d) => Val::Fuente(Rc::new(Val::Dec(*d))),
        backend_c::HArg::Real64(v) => Val::Real64(*v),
        backend_c::HArg::Real32(v) => Val::Real32(*v),
        backend_c::HArg::RealMat { rows, cols, data } => {
            Val::mat(*rows, *cols, data.iter().map(|v| Val::Real64(*v)).collect())
        }
        Mat { rows, cols, s, data } => {
            Val::mat(*rows, *cols, data.iter().map(|m| Val::dec(*m, *s)).collect())
        }
    }
}

fn golden_corpus() -> Vec<Golden> {
    vec![
        // ── dinamica.aba ──
        Golden {
            file: "dinamica.aba",
            func: "calcular_dinamica",
            args: vec![mat1(3, 1, 3, &[1000, 2500, 800]), mat1(1, 3, 3, &[2000, 0, -9807])],
            expected: "[2.0000, 0.0000, -9.8070; 5.0000, 0.0000, -24.5175; 1.6000, 0.0000, -7.8456]",
            why: "matmul N×1·1×3 verificado + 'round(4, half_even) sobre matriz",
        },
        Golden {
            file: "dinamica.aba",
            func: "calcular_dinamica",
            args: vec![mat1(1, 1, 3, &[24691]), mat1(1, 3, 3, &[50, 0, 0])],
            expected: "[1.2346, 0.0000, 0.0000]",
            why: "empate exacto 1.234550 → half_even redondea a PAR (1.2346)",
        },
        Golden {
            file: "dinamica.aba",
            func: "masa_total",
            args: vec![mat1(4, 1, 3, &[1000000, 150, 2500, 45000])],
            expected: "1047.650",
            why: "sum acotado por N; Decimal<11,3>[kg] demostrado",
        },
        Golden {
            file: "dinamica.aba",
            func: "trabajo_total",
            args: vec![mat1(2, 1, 4, &[100000, -25000]), mat1(2, 1, 3, &[3000, 4000])],
            expected: "Ok(20.0000000)",
            why: "var acc con φ de bucle; 30 − 10 = 20 dentro de Trabajo",
        },
        Golden {
            file: "dinamica.aba",
            func: "trabajo_total",
            args: vec![
                mat1(8, 1, 4, &[999999999999; 8]),
                mat1(8, 1, 3, &[99999999; 8]),
            ],
            expected: "Err(E0501)",
            why: "acumulador 8×10^20 excede Trabajo → checked devuelve Err",
        },
        Golden {
            file: "dinamica.aba",
            func: "demo_gravedad",
            args: vec![mat1(8, 1, 3, &[1000, 2500, 800, 12750, 3300, 150, 45000, 7125])],
            expected: "[0.0000, 0.0000, -9.8070; 0.0000, 0.0000, -24.5175; 0.0000, 0.0000, -7.8456; 0.0000, 0.0000, -125.0392; 0.0000, 0.0000, -32.3631; 0.0000, 0.0000, -1.4710; 0.0000, 0.0000, -441.3150; 0.0000, 0.0000, -69.8749]",
            why: "3 empates half_even a par (-125.0392, -1.4710) + 1 subida (-69.8749)",
        },
        // ── facturacion.aba ──
        Golden {
            file: "facturacion.aba",
            func: "aplicar_iva",
            args: vec![sc(100000, 2), sc(16, 2)],
            expected: "Ok(1160.00)",
            why: "'round(2) ANTES de checked; IVA 16% exacto",
        },
        Golden {
            file: "facturacion.aba",
            func: "aplicar_iva",
            args: vec![sc(99999999999999, 2), sc(100, 2)],
            expected: "Err(E0501)",
            why: "total bruto excede PrecioUSD → Result erróneo en frontera",
        },
        Golden {
            file: "facturacion.aba",
            func: "tasa_por_volumen",
            args: vec![sc(15000000, 2)],
            expected: "0.10",
            why: "rama ≥ 100000.00[USD]",
        },
        Golden {
            file: "facturacion.aba",
            func: "tasa_por_volumen",
            args: vec![sc(10000000, 2)],
            expected: "0.10",
            why: "frontera exacta: >= incluye el límite",
        },
        Golden {
            file: "facturacion.aba",
            func: "tasa_por_volumen",
            args: vec![sc(5000000, 2)],
            expected: "0.12",
            why: "rama elsif ≥ 10000.00[USD]",
        },
        Golden {
            file: "facturacion.aba",
            func: "tasa_por_volumen",
            args: vec![sc(4200, 2)],
            expected: "0.16",
            why: "rama else",
        },
        Golden {
            file: "facturacion.aba",
            func: "convertir_eur_a_usd",
            args: vec![sc(250000, 2), fuente(912345, 6)],
            expected: "2280.86",
            why: "Fuente<T>.valor() + cancelación [EUR]·[USD/EUR] + 'round(2)",
        },
        Golden {
            file: "facturacion.aba",
            func: "convertir_eur_a_usd",
            args: vec![sc(100, 2), fuente(5, 6)],
            expected: "0.00",
            why: "empate exacto 0.005 → half_even a PAR (baja a 0.00)",
        },
        Golden {
            file: "facturacion.aba",
            func: "cobro_total",
            args: vec![mat1(3, 1, 2, &[1999, 500, 75]), mat1(3, 1, 0, &[2, 1, 4])],
            expected: "Ok(55.66)",
            why: "Hadamard+sum=47.98, tasa 0.16, bruto 55.6568 → 55.66",
        },
        // ── patrones.aba ──
        Golden {
            file: "patrones.aba",
            func: "mitad",
            args: vec![sc(10100, 2)],
            expected: "50.50",
            why: "'div(2.00, 2, half_even) con divisor demostrado ≠ 0",
        },
        Golden {
            file: "patrones.aba",
            func: "mitad",
            args: vec![sc(3, 2)],
            expected: "0.02",
            why: "0.03/2 = 0.015 → empate, mantisa impar sube a 0.02",
        },
        Golden {
            file: "patrones.aba",
            func: "mitad_cuota",
            args: vec![sc(50000, 2), sc(16, 2)],
            expected: "Ok(40.00)",
            why: "checked + ? + 'abs + 'div en cadena completa",
        },
        Golden {
            file: "patrones.aba",
            func: "mitad_cuota",
            args: vec![sc(-5000, 2), sc(16, 2)],
            expected: "Err(E0501)",
            why: "checked ocurre ANTES de 'abs: negativo queda fuera de MontoUSD y ? propaga",
        },
        Golden {
            file: "patrones.aba",
            func: "mitad_cuota",
            args: vec![sc(999999999999, 2), sc(100, 2)],
            expected: "Err(E0501)",
            why: "BaseUSD sin cota × tasa 1.00 desborda MontoUSD → Err",
        },
        Golden {
            file: "patrones.aba",
            func: "vector_columna",
            args: vec![mat1(1, 3, 2, &[150, -225, 0])],
            expected: "[1.50; -2.25; 0.00]",
            why: "'transpose (1×N) → (N×1) con escala intacta",
        },
        Golden {
            file: "patrones.aba",
            func: "diferencia",
            args: vec![sc(330, 2), sc(-120, 2)],
            expected: "4.50",
            why: "resta exacta + 'abs",
        },
        Golden {
            file: "patrones.aba",
            func: "diferencia",
            args: vec![sc(100, 2), sc(300, 2)],
            expected: "2.00",
            why: "'abs del resultado negativo",
        },
    ]
}

// ─── 1. bajada a SSA ────────────────────────────────────────────────────────

#[test]
fn m2_bajada_valida_de_los_tres_ejemplos() {
    for f in ["dinamica.aba", "facturacion.aba", "patrones.aba"] {
        let ir = load_ir(f);
        assert!(!ir.fns.is_empty(), "{} sin funciones", f);
        assert_eq!(ir.module, f.trim_end_matches(".aba"));
    }
}

#[test]
fn m2_phi_de_bucle_en_trabajo_total() {
    let ir = load_ir("dinamica.aba");
    let f = ir.find("trabajo_total").unwrap();
    // Forma canónica: cabecera con 2 φ (índice + acumulador) y arista latch.
    let header = f.blocks.iter().find(|b| b.phis.len() == 2).expect("cabecera con φ de índice y acumulador");
    assert_eq!(header.phis.len(), 2);
    // Ambos φ tienen entrada de entrada y de latch.
    for p in &header.phis {
        assert_eq!(p.inputs.len(), 2, "φ v{} debe tener aristas entrada+latch", p.dst);
        assert_ne!(p.inputs[0].0, p.inputs[1].0);
    }
    // El genérico N se resuelve desde las filas de `fuerzas`.
    let ds = &f.dim_sources[0];
    assert_eq!(ds.name, "N");
    assert_eq!(f.params[ds.param as usize].0, "fuerzas");
    assert_eq!(ds.side, abaco_checker::ir::Side::Rows);
}

#[test]
fn m2_dims_resueltas_por_argumento_y_generico_explicito() {
    let ir = load_ir("dinamica.aba");
    // vector_columna en patrones resuelve N por COLUMNAS.
    let irp = load_ir("patrones.aba");
    let vc = irp.find("vector_columna").unwrap();
    assert_eq!(vc.dim_sources[0].side, abaco_checker::ir::Side::Cols);
    // demo_gravedad llama calcular_dinamica<8> con genérico explícito.
    let dg = ir.find("demo_gravedad").unwrap();
    let call = dg
        .blocks
        .iter()
        .flat_map(|b| b.ins.iter())
        .find_map(|i| match i {
            abaco_checker::ir::Ins::Call { func, generics, .. } if func == "calcular_dinamica" => {
                Some(generics.clone())
            }
            _ => None,
        })
        .expect("llamada con genérico explícito");
    assert_eq!(call, vec![8]);
}

#[test]
fn m2_kinds_y_escalas_anotados() {
    let ir = load_ir("patrones.aba");
    let mitad = ir.find("mitad").unwrap();
    // El parámetro monto: Decimal<12,2> → escalar escala 2.
    assert_eq!(mitad.kind_of(0), Kind::Dec);
    assert_eq!(mitad.scale_of(0), 2);
    let vc = irp_vector_columna();
    assert_eq!(vc.kind_of(0), Kind::Mat);
    assert_eq!(vc.scale_of(0), 2); // escala del ELEMENTO
}

fn irp_vector_columna() -> abaco_checker::ir::IrFn {
    let ir = load_ir("patrones.aba");
    let f = ir.find("vector_columna").unwrap();
    // Devuelve una vista "clonable" mínima: reconstruye lo necesario.
    abaco_checker::ir::IrFn {
        name: f.name.clone(),
        export: f.export,
        kinds: f.kinds.clone(),
        scales: f.scales.clone(),
        params: f.params.clone(),
        ret: f.ret,
        ret_scale: f.ret_scale,
        blocks: f.blocks.clone(),
        dim_sources: f.dim_sources.clone(),
        generic_names: f.generic_names.clone(),
        ret_rows: f.ret_rows.clone(),
        ret_cols: f.ret_cols.clone(),
        mat_dims: f.mat_dims.clone(),
        generic_bounds: f.generic_bounds.clone(),
        ntmps: f.ntmps,
    }
}

// ─── 2. golden corpus v1: el oráculo reproduce cada valor exacto ────────────

#[test]
fn m2_golden_oracle_reproduce_corpus_v1() {
    let corpus = golden_corpus();
    for (i, g) in corpus.iter().enumerate() {
        let ir = load_ir(g.file);
        let args: Vec<Val> = g.args.iter().map(harg_to_val).collect();
        let got = interp::Interp::run_entry(&ir, g.func, &args)
            .unwrap_or_else(|e| panic!("caso {} ({} {}): runtime {}", i, g.file, g.func, e));
        assert_eq!(got.show(), g.expected, "caso {} ({} {}): {}", i, g.file, g.func, g.why);
    }
}

// ─── 3. testing diferencial: el C99 emitido coincide BIT A BIT ──────────────

static CASE_N: AtomicUsize = AtomicUsize::new(0);

fn cc_disponible() -> bool {
    std::process::Command::new("cc")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn m2_golden_c99_coincide_bit_a_bit_con_el_oraculo() {
    if !cc_disponible() {
        eprintln!("cc no disponible: prueba diferencial omitida (el corpus oráculo ya verificó la semántica)");
        return;
    }
    let corpus = golden_corpus();
    for (i, g) in corpus.iter().enumerate() {
        let ir = load_ir(g.file);
        let prog = backend_c::emit_program(&ir, g.func, &g.args)
            .unwrap_or_else(|e| panic!("caso {}: emisión C falló: {}", i, e));
        let n = CASE_N.fetch_add(1, Ordering::SeqCst);
        let dir = std::env::temp_dir().join(format!("aba_m2_{}_{}", std::process::id(), n));
        std::fs::create_dir_all(&dir).unwrap();
        let cpath = dir.join("prog.c");
        let bpath = dir.join("prog");
        std::fs::write(&cpath, &prog).unwrap();
        let cc = std::process::Command::new("cc")
            .args(["-std=c99", "-O1"])
            .arg(&cpath)
            .arg("-o")
            .arg(&bpath)
            .output()
            .expect("cc ejecutable");
        if !cc.status.success() {
            panic!("caso {}: el C emitido no compila:\n{}\n── C en {}", i, String::from_utf8_lossy(&cc.stderr), cpath.display());
        }
        let run = std::process::Command::new(&bpath).output().expect("binario ejecutable");
        assert!(run.status.success(), "caso {}: el binario C abortó: {}", i, String::from_utf8_lossy(&run.stderr));
        let got = String::from_utf8_lossy(&run.stdout).trim().to_string();
        assert_eq!(got, g.expected, "caso {} ({} {}): C99 ≠ oráculo", i, g.file, g.func);
        let _ = std::fs::remove_dir_all(&dir);
    }
}

// ─── 4. unidad: formato canónico y entradas del CLI ────────────────────────

#[test]
fn m2_formato_canonico_val() {
    assert_eq!(Val::dec(5800, 2).show(), "58.00");
    assert_eq!(Val::dec(-5, 3).show(), "-0.005");
    assert_eq!(Val::dec(0, 2).show(), "0.00");
    assert_eq!(Val::mat(2, 2, vec![Val::dec(1, 0), Val::dec(2, 0), Val::dec(3, 0), Val::dec(4, 0)]).show_mat(), "[1, 2; 3, 4]");
    assert_eq!(Val::ResOk(Rc::new(Val::dec(200000000, 7))).show(), "Ok(20.0000000)");
    assert_eq!(Val::ResErr("E0501".into()).show(), "Err(E0501)");
}

#[test]
fn m2_parse_inputs_del_cli() {
    use interp::parse_inputs;
    let a = parse_inputs("[1000.00, 0.16]").unwrap();
    assert_eq!(a.len(), 2);
    assert_eq!(a[0].show(), "1000.00");
    assert_eq!(a[1].show(), "0.16");

    // Matriz por filas con ';'.
    let m = parse_inputs("[[1.000; 2.500; 0.800], [2.000, 0.000, -9.807]]").unwrap();
    assert_eq!(m.len(), 2);
    assert_eq!(m[0].show_mat(), "[1.000; 2.500; 0.800]");
    assert_eq!(m[1].show_mat(), "[2.000, 0.000, -9.807]");

    // Sin envoltorio raíz: un solo valor.
    assert_eq!(parse_inputs("42").unwrap()[0].show(), "42");
    // Negativos con escala.
    assert_eq!(parse_inputs("[-12.75]").unwrap()[0].show(), "-12.75");
    // Entradas mal formadas.
    assert!(parse_inputs("[1.0,").is_err());
    assert!(parse_inputs("[[1,2];[3]]").is_err()); // filas desiguales
}

// ─── 5. unidad: el backend emite los espejos exactos ────────────────────────

#[test]
fn m2_backend_emite_espejos_del_kernel() {
    let ir = load_ir("patrones.aba");
    let c = backend_c::emit_module(&ir);
    for marca in [
        "static aba_i128 aba_divround(aba_i128 num, aba_i128 den, int mode)",
        "ABA_HALF_EVEN",
        "aba_print_dec(aba_i128 m, int s)",
        "#error",
        "aba_patrones_mitad",
        "restrict",
    ] {
        assert!(c.contains(marca), "el C emitido debe contener: {}", marca);
    }
}

#[test]
fn m2_run_entry_funcion_ausente_y_arity() {
    let ir = load_ir("patrones.aba");
    let e = interp::Interp::run_entry(&ir, "no_existe", &[]).unwrap_err();
    assert!(e.msg.contains("ausente"));
    let e = interp::Interp::run_entry(&ir, "mitad", &[]).unwrap_err();
    assert!(e.msg.contains("espera 1 argumentos"), "{}", e.msg);
}
