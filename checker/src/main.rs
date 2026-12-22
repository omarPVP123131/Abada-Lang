//! Runner M2: tres modos.
//!
//! * Sin argumentos: suite del corpus M0 (AST manual) — regresión.
//! * Con rutas: parsea archivos `.aba` reales y los verifica; reporta con
//!   spans (línea:columna). `--json` emite diagnósticos como JSON (RFC-0003).
//! * RFC-0006 fase B: `--refuta <file> [--presupuesto N]` barre cada
//!   propiedad cuantificada y emite su certificado canónico (el kernel
//!   `abada-kernel` lo verifica con SU propio evaluador de Bruijn).
//! * M2: `--exec <file> <fn> <inputs>` ejecuta el oráculo (IR SSA);
//!   `--emit-ir <file>` lista el SSA; `--emit-c <file> [outdir]` emite C99;
//!   `--emit-json <file>` emite el SSA como JSON (M18, para tooling);
//!   `--bench <file> <fn> [N]` mide ns/iter del oráculo (M18).

use abada_checker::app::check;
use abada_checker::app::env::Env;
use abada_checker::tools::corpus::{self, Expect};
use abada_checker::domain::diag::Diagnostic;
use abada_checker::ir::backend_c;
use abada_checker::ir::interp;
use abada_checker::ir::lower::lower_module;

mod audit;

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if args.is_empty() {
        run_suite();
        return;
    }
    // --prove (M4, RFC-0002 §12): descarga las obligaciones `assume`
    // demostrables por intervalos exactos (sin solver externo).
    let prove = args.iter().any(|a| a == "--prove");
    let opt = args.iter().any(|a| a == "--opt");
    let args: Vec<String> = args.into_iter().filter(|a| a != "--prove" && a != "--opt").collect();
    match args[0].as_str() {
        "--exec" if args.len() >= 4 => exec_mode(&args[1], &args[2], &args[3], prove, opt),
        "--emit-ir" if args.len() >= 2 => emit_ir_mode(&args[1], opt),
        "--emit-c" if args.len() >= 2 => emit_c_mode(&args[1], args.get(2).map(|s| s.as_str()), prove, opt),
        "--emit-json" if args.len() >= 2 => emit_json_mode(&args[1], opt),
        "--bench" if args.len() >= 3 => {
            let n = args.get(3).and_then(|s| s.parse::<u32>().ok()).unwrap_or(200);
            bench_mode(&args[1], &args[2], n, opt)
        }
        "--manifest" if args.len() >= 2 => manifest_mode(&args[1], prove),
        "--refuta" if args.len() >= 2 => {
            let presupuesto: u64 = args
                .iter()
                .position(|a| a == "--presupuesto")
                .and_then(|i| args.get(i + 1))
                .and_then(|s| s.parse().ok())
                .unwrap_or(check::QUANT_BUDGET as u64);
            refuta_mode(&args[1], presupuesto)
        }
        "--audit" if args.len() >= 2 => {
            match audit::run(&args[1], prove) {
                Ok((report, ok)) => {
                    print!("{}", report);
                    if !ok {
                        std::process::exit(1);
                    }
                }
                Err(e) => {
                    eprintln!("{}", e);
                    std::process::exit(1);
                }
            }
        }
        "--fmt" if args.len() >= 2 => fmt_mode(&args[1]),
        "lsp" | "--lsp" => abada_checker::tools::lsp::run(),
        "pkg" if args.len() >= 2 => {
            let dir = args.get(2).map(|s| s.as_str()).unwrap_or("");
            match abada_checker::tools::pkg::run(&args[1], dir, args.get(3).map(|s| s.as_str())) {
                Ok(report) => print!("{}", report),
                Err(e) => {
                    eprintln!("{}", e);
                    std::process::exit(1);
                }
            }
        }
        _ => run_files(&args, prove),
    }
}

/// M6 — pipeline de PROYECTO: descubre la clausura de imports, verifica el
/// principal con las firmas exportadas de las dependencias inyectadas,
/// verifica cada dependencia auto-contenida, baja TODOS los módulos y los
/// fusiona en un único IR con nombres calificados `{módulo}.{fn}`.
fn load_project_ir(path: &str, prove: bool) -> Result<abada_checker::ir::IrModule, String> {
    use abada_checker::app::link;
    let project = link::discover(path)?;
    let flat: Vec<&abada_checker::lang::ast::Module> = link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, prove);
    if !out.ok {
        return Err(render_diags(&out.diags));
    }
    // Las dependencias también deben ser módulos válidos por sí mismas.
    for d in &flat {
        let o = check::check_module(d);
        if !o.ok {
            return Err(render_diags(&o.diags));
        }
    }
    let env = check::project_env(&project.main, &flat).map_err(|d| render_diags(&[d]))?;
    let main_ir = lower_module(&project.main, &env)?;
    let mut dep_irs = Vec::new();
    for d in &flat {
        let e = Env::build(d).map_err(|dd| render_diags(&[dd]))?;
        dep_irs.push(lower_module(d, &e)?);
    }
    abada_checker::ir::link::link(main_ir, dep_irs)
}

fn render_diags(diags: &[Diagnostic]) -> String {
    diags.iter().map(|d| d.render()).collect::<Vec<_>>().join("\n")
}

fn exec_mode(path: &str, fn_name: &str, inputs: &str, prove: bool, opt: bool) {
    match load_project_ir(path, prove)
        .map(|ir| if opt { abada_checker::ir::opt::optimize(ir) } else { ir })
    {
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(1);
        }
        Ok(ir) => {
            let args = match interp::parse_inputs(inputs) {
                Ok(a) => a,
                Err(e) => {
                    eprintln!("error en las entradas: {}", e);
                    std::process::exit(1);
                }
            };
            match interp::Interp::run_entry(&ir, fn_name, &args) {
                Ok(v) => println!("{}", v.show()),
                Err(e) => {
                    eprintln!("error de runtime: {}", e);
                    std::process::exit(1);
                }
            }
        }
    }
}

/// M26 — formateador canónico: parsea el archivo y re-emite su AST en
/// forma canónica por stdout. Formatear NO verifica: el texto canónico
/// se produce del AST parseado (el invariant parse∘fmt∘parse = parse
/// lo prueba m26.rs sobre el corpus completo).
fn fmt_mode(path: &str) {
    let src = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("no se pudo leer {}: {}", path, e);
            std::process::exit(1);
        }
    };
    // M48: el formatter conserva la trivia (comentarios `--`) — fmt_file
    // parsea Y re-emite los comentarios en su posición relativa.
    match abada_checker::tools::fmt::fmt_file(&src) {
        Ok(s) => print!("{}", s),
        Err(d) => {
            eprintln!("{}", d.render());
            std::process::exit(1);
        }
    }
}

fn emit_ir_mode(path: &str, opt: bool) {
    match load_project_ir(path, false)
        .map(|ir| if opt { abada_checker::ir::opt::optimize(ir) } else { ir })
    {
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(1);
        }
        Ok(ir) => print!("{}", abada_checker::ir::listing(&ir)),
    }
}

/// M18 — el SSA del proyecto como JSON (para tooling: diffs, analizadores).
/// Espejo del listing: misma información, formato máquina.
fn emit_json_mode(path: &str, opt: bool) {
    match load_project_ir(path, false)
        .map(|ir| if opt { abada_checker::ir::opt::optimize(ir) } else { ir })
    {
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(1);
        }
        Ok(ir) => print!("{}", abada_checker::ir::json::emit_json(&ir)),
    }
}

/// M18 — microbenchmark del oráculo: ejecuta `fn` (sin argumentos) N veces
/// y reporta ns/iter. Medición honesta: una corrida con warmup previo, sin
/// estadística sofisticada — el uso previsto es COMPARAR versiones del
/// checker, no certificar números absolutos.
fn bench_mode(path: &str, fname: &str, iters: u32, opt: bool) {
    let ir = match load_project_ir(path, false)
        .map(|ir| if opt { abada_checker::ir::opt::optimize(ir) } else { ir })
    {
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(1);
        }
        Ok(ir) => ir,
    };
    if ir.find(fname).is_none() {
        eprintln!("función ausente en el IR: {}", fname);
        std::process::exit(1);
    }
    if !ir.find(fname).expect("checkeado").params.is_empty() {
        eprintln!("--bench exige una función sin argumentos ({} toma parámetros)", fname);
        std::process::exit(1);
    }
    // Warmup sin medir (page-in del IR y de las tablas).
    if let Err(e) = interp::Interp::run_entry(&ir, fname, &[]) {
        eprintln!("runtime en el warmup: {}", e.msg);
        std::process::exit(1);
    }
    let t0 = std::time::Instant::now();
    for _ in 0..iters {
        if let Err(e) = interp::Interp::run_entry(&ir, fname, &[]) {
            eprintln!("runtime: {}", e.msg);
            std::process::exit(1);
        }
    }
    let dt = t0.elapsed();
    println!(
        "{}: {} iteraciones · {:.0} ns/iter · {:.2} ms total",
        fname,
        iters,
        dt.as_nanos() as f64 / iters.max(1) as f64,
        dt.as_secs_f64() * 1000.0
    );
}

fn emit_c_mode(path: &str, outdir: Option<&str>, prove: bool, opt: bool) {
    match load_project_ir(path, prove)
        .map(|ir| if opt { abada_checker::ir::opt::optimize(ir) } else { ir })
    {
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(1);
        }
        Ok(ir) => {
            let c = backend_c::emit_module(&ir);
            match outdir {
                None => print!("{}", c),
                Some(dir) => {
                    let file = format!("{}/{}.c", dir, ir.module);
                    if let Err(e) = std::fs::write(&file, c) {
                        eprintln!("no se pudo escribir {}: {}", file, e);
                        std::process::exit(1);
                    }
                    println!("escrito {}", file);
                    let header = backend_c::emit_header(&ir).unwrap_or_else(|e| {
                        eprintln!("header: {}", e);
                        String::new()
                    });
                    if !header.is_empty() {
                        let hfile = format!("{}/{}.h", dir, ir.module);
                        match std::fs::write(&hfile, header) {
                            Ok(()) => println!("escrito {}", hfile),
                            Err(e) => eprintln!("no se pudo escribir {}: {}", hfile, e),
                        }
                    }
                }
            }
        }
    }
}

/// Manifiesto de compilación M3: supuestos (assume), estrategias registradas,
/// presupuesto de memoria estática y frontera ABI.
fn manifest_mode(path: &str, prove: bool) {
    let loaded = load_project_ir(path, prove);
    let ir = match loaded {
        Ok(x) => x,
        Err(e) => {
            eprintln!("{}", e);
            std::process::exit(1);
        }
    };
    // Re-ejecuta el check del proyecto para reportar notes/assumes (el IR
    // ya fusionado no conserva las notas del checker).
    let out = {
        let project = abada_checker::app::link::discover(path);
        match project {
            Ok(p) => {
                let flat = abada_checker::app::link::flatten(&p.deps);
                check::check_project(&p.main, &flat, prove)
            }
            Err(e) => {
                eprintln!("{}", e);
                std::process::exit(1);
            }
        }
    };
    println!("══ MANIFIESTO DE COMPILACIÓN — {} ══", ir.module);
    println!("estrategias registradas: {} nota(s)", out.notes.len());
    for n in &out.notes {
        println!("  · {}", n);
    }
    println!("supuestos (assume): {} obligación(es) de prueba", out.assumes.len());
    for a in &out.assumes {
        println!(
            "  · [{} > fn {}] {}:{} — {}",
            ir.module, a.func, a.span.line, a.span.col, a.detail
        );
    }
    let budgets = abada_checker::ir::mem::budget(&ir);
    println!("presupuesto de memoria estática (buffers de pila, cero heap):");
    for b in &budgets {
        println!("  · {}", b.show());
        for (v, dims, bytes) in &b.breakdown {
            let bs = match bytes {
                Some(x) => format!("{} B", x),
                None => "sin cota (genérico libre)".to_string(),
            };
            println!("      {} ({}): {}", v, dims, bs);
        }
    }
    match abada_checker::ir::mem::module_total(&budgets) {
        Some(t) => println!("  total del módulo (peor caso simultáneo): {} B", t),
        None => println!("  total del módulo: indeterminado (hay genéricos libres en el peor caso)"),
    }
    println!("frontera ABI C99 (solo export, un check en la frontera):");
    for f in ir.fns.iter().filter(|f| f.export) {
        match backend_c::emit_abi_decl(&ir, f) {
            Ok(d) => println!("  {}", d),
            Err(e) => println!("  ? {}", e),
        }
    }
}

fn run_suite() {
    println!("Ábada M1 — prototipo del type-checker (cero dependencias externas)");
    println!("{}", "=".repeat(72));

    let cases = corpus::suite();
    let mut passed = 0usize;
    let total = cases.len();
    let mut muestra: Option<String> = None;
    let mut notas = 0usize;

    for case in &cases {
        let module = (case.build)();
        let out = check::check_module(&module);
        notas += out.notes.len();
        let (ok, detail) = match &case.expect {
            Expect::Accept => (out.ok, "aceptado".to_string()),
            Expect::Reject(code) => {
                let got = out.diags.first().map(|d| d.code);
                (
                    !out.ok && got == Some(*code),
                    format!(
                        "esperado {} · obtenido {}",
                        code.id(),
                        got.map(|c| c.id().to_string()).unwrap_or_else(|| "sin error".to_string())
                    ),
                )
            }
        };
        if ok {
            passed += 1;
        }
        let mark = if ok { "OK  " } else { "FALLA" };
        println!("[{}] {} · {}", mark, case.name, detail);
        if muestra.is_none() {
            if let Some(d) = out.diags.first() {
                muestra = Some(d.render());
            }
        }
    }

    println!("{}", "=".repeat(72));
    if let Some(r) = &muestra {
        println!("-- muestra de diagnóstico (primera mutación rechazada):");
        println!("{}", r);
    }
    println!(
        "manifiesto de compilación: {} notas registradas ('round/'div explícitos, widening exacto, checked)",
        notas
    );
    println!("RESULTADO: {}/{} casos correctos", passed, total);
    if passed != total {
        std::process::exit(1);
    }
    println!("M0 VERDE ✔ — corpus v0.3 tipado y mutaciones rechazadas con los códigos E0xxx esperados.");
}

fn run_files(args: &[String], prove: bool) {
    let json = args.iter().any(|a| a == "--json");
    let paths: Vec<&String> = args.iter().filter(|a| !a.starts_with("--")).collect();

    let mut ok_total = true;
    let mut first_json = true;

    if json {
        print!("[");
    }

    for path in &paths {
        match project_parse_and_check(path, prove) {
            Ok((out_diags, notes)) => {
                if json {
                    eprintln!("[OK  ] {} · aceptado", path);
                } else {
                    println!(
                        "[OK  ] {} · aceptado · {} diagnóstico(s) · {} nota(s) en manifiesto",
                        path,
                        out_diags.len(),
                        notes
                    );
                }
                if json {
                    for d in &out_diags {
                        if !first_json {
                            print!(",");
                        }
                        first_json = false;
                        println!("{}", d.json());
                    }
                }
            }
            Err(diags) => {
                ok_total = false;
                if json {
                    eprintln!("[FALLA] {} · {} diagnóstico(s)", path, diags.len());
                } else {
                    println!("[FALLA] {} · {} diagnóstico(s)", path, diags.len());
                }
                if json {
                    for d in &diags {
                        if !first_json {
                            print!(",");
                        }
                        first_json = false;
                        println!("{}", d.json());
                    }
                } else {
                    for d in &diags {
                        println!("{}", d.render());
                    }
                }
            }
        }
    }

    if json {
        println!("]");
    }
    if !ok_total {
        std::process::exit(1);
    }
}

/// Parsea + verifica; devuelve diagnósticos semánticos en Ok o la lista
/// completa (parse + check) en Err.
/// M6 — verificación por archivo vía el pipeline de PROYECTO: descubre la
/// clausura de imports (archivos hermanos), verifica el principal con las
/// firmas `export` de las dependencias inyectadas. Los errores de
/// descubrimiento (ciclo, mismatch, profundidad) salen como E0100.
fn project_parse_and_check(
    path: &str,
    prove: bool,
) -> Result<(Vec<abada_checker::domain::diag::Diagnostic>, usize), Vec<abada_checker::domain::diag::Diagnostic>> {
    use abada_checker::domain::diag::DiagCode;
    let project = abada_checker::app::link::discover(path)
        .map_err(|e| vec![abada_checker::domain::diag::Diagnostic::new(DiagCode::E0100, e)])?;
    let flat = abada_checker::app::link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, prove);
    if out.ok {
        Ok((out.diags, out.notes.len()))
    } else {
        Err(out.diags)
    }
}

/// RFC-0006 fase B — el modo del conjeturador: barre cada propiedad
/// cuantificada del módulo y emite su certificado canónico (una línea
/// JSON por propiedad). La refutación es una RESPUESTA, no un error;
/// el kernel `abada-kernel <cert.json> <modulo.ab>` la verifica con SU
/// propio evaluador (dos lecturas independientes del mismo lenguaje).
fn refuta_mode(path: &str, presupuesto: u64) {
    let src = match std::fs::read_to_string(path) {
        Ok(s) => s,
        Err(e) => {
            eprintln!("error: no se puede leer {}: {}", path, e);
            std::process::exit(1);
        }
    };
    let m = match abada_checker::syntax::parse_module(&src) {
        Ok(m) => m,
        Err(d) => {
            print!("{}", d.render());
            std::process::exit(1);
        }
    };
    let out = check::check_project_opts(&m, &[], false, Some(check::Refuta { presupuesto }));
    println!(
        "══ REFUTADOR EXACTO — {} (presupuesto: {} hojas) ══",
        path, presupuesto
    );
    let mut hay = false;
    for n in &out.notes {
        if n.contains("--refuta") {
            println!("  · {}", n);
            hay = true;
        }
    }
    for c in &out.certs {
        println!("CERT: {}", c);
        hay = true;
    }
    if !hay {
        println!("  (sin propiedades cuantificadas — nada que barrer)");
    }
    if !out.ok {
        println!("\nel módulo tiene diagnósticos:");
        for d in &out.diags {
            print!("{}", d.render());
        }
        std::process::exit(1);
    }
}
