//! Batería M8: genéricos cross-módulo + contraste de cotas (soundness).
//!
//! M6 documentó "genéricos no soportados entre módulos" y los escondía
//! (E9990). M8 levanta la limitación: la firma genérica exportada viaja
//! con sus `GenericParam` (nombre + cota) intactos, la ligadura ocurre
//! por unificación con las dims REALES de los argumentos y — el cierre
//! de soundness que faltaba INTRA-módulo también — las cotas del callee
//! SE CONTRASTAN en cada llamada:
//! * ligadura concreta fuera de [lo,hi] → E0402;
//! * paso simbólico exige que la cota del llamador la SUBSUMA (la prueba
//!   del cuerpo del callee solo vale dentro de su cota);
//! * las matrices FLOTANTES ahora unifican dims en `assignable_fval`
//!   (hueco preexistente: el corpus solo pasaba genéricos simbólicos).
//!
//! Frentes:
//! A. Inyección de firmas genéricas (sumaN/suma_exacta en el env).
//! B. Cotas: concreta violada (E0402), subsumpción simbólica (ok/err).
//! C. Ejecución cross-module: flotante, exacto y la ROM (`std.money`).
//! D. IR fusionado con el genérico calificado + C que compila y corre.

use std::path::PathBuf;

use abada_checker::app::check;
use abada_checker::app::env::{inject_external, Env};
use abada_checker::app::link;
use abada_checker::ir::backend_c;
use abada_checker::ir::interp::{self, Val};
use abada_checker::ir::link as ir_link;
use abada_checker::ir::lower::lower_module;
use abada_checker::syntax::parse_module;

const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
const STATSLIB: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples/statslib.aba");

/// Pipeline de proyecto completo (espejo de `load_project_ir` en main.rs).
fn load_project(path: &str) -> Result<abada_checker::ir::IrModule, String> {
    let project = link::discover(path)?;
    let flat = link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, false);
    if !out.ok {
        return Err(out
            .diags
            .iter()
            .map(|d| d.render())
            .collect::<Vec<_>>()
            .join("\n"));
    }
    for d in &flat {
        let o = check::check_module(d);
        assert!(o.ok, "la dependencia {} debía verificar", d.name);
    }
    let env = check::project_env(&project.main, &flat).map_err(|d| d.render())?;
    let main_ir = lower_module(&project.main, &env)?;
    let mut dep_irs = Vec::new();
    for d in &flat {
        let e = Env::build(d).expect("entorno de la dependencia");
        dep_irs.push(lower_module(d, &e).expect("bajada de la dependencia"));
    }
    ir_link::link(main_ir, dep_irs)
}

fn parse_ok(src: &str) -> abada_checker::lang::ast::Module {
    parse_module(src).expect("parse del módulo")
}

fn statslib_src() -> String {
    std::fs::read_to_string(STATSLIB).expect("statslib.aba")
}

/// Escribe archivos temporalmente y los borra al terminar.
struct TempSrc {
    paths: Vec<PathBuf>,
}

impl TempSrc {
    fn new(name: &str, files: &[(&str, String)]) -> Self {
        let dir = std::env::temp_dir().join(format!("aba_m8_{}_{}", name, std::process::id()));
        std::fs::create_dir_all(&dir).expect("dir temporal");
        let mut paths = Vec::new();
        for (fname, src) in files {
            let p = dir.join(fname);
            std::fs::write(&p, src).expect("escritura temporal");
            paths.push(p);
        }
        TempSrc { paths }
    }

    fn path(&self, i: usize) -> String {
        self.paths[i].to_string_lossy().to_string()
    }
}

impl Drop for TempSrc {
    fn drop(&mut self) {
        for p in &self.paths {
            let _ = std::fs::remove_file(p);
        }
        if let Some(d) = self.paths.first().and_then(|p| p.parent()) {
            let _ = std::fs::remove_dir(d);
        }
    }
}

/// Verifica el proyecto (main + clausura) y devuelve el render de los
/// diagnósticos si falla (para afirmar códigos concretos).
fn check_project_of(path: &str) -> Result<(), String> {
    let project = link::discover(path)?;
    let flat = link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, false);
    if out.ok {
        Ok(())
    } else {
        Err(out.diags.iter().map(|d| d.render()).collect::<Vec<_>>().join("\n"))
    }
}

// ─── A. Inyección de firmas genéricas ───────────────────────────────────────

#[test]
fn m8_generico_exportado_se_inyecta() {
    let dep = parse_ok(&statslib_src());
    let dep_env = Env::build(&dep).expect("env statslib");
    let main = parse_ok(
        "module cliente;\nimport statslib.*;\nunit s;\nexport function f() -> Approx64 is begin return 0.0f64; end f;\n",
    );
    let mut env = Env::build(&main).expect("env cliente");
    assert!(!env.fns.contains_key("sumaN"), "antes de inyectar no está");
    inject_external(&mut env, &dep_env);
    let info = env.fns.get("sumaN").expect("sumaN inyectada");
    assert_eq!(info.generics.len(), 1, "la firma viaja con SU genérico");
    assert_eq!(info.generics[0].name, "C");
    assert_eq!(info.generics[0].bound, Some((1, 16)), "y con SU cota");
    // La privada sigue oculta (E9990 al llamarla).
    assert!(env.hidden.contains_key("compensa"));
}

#[test]
fn m8_llamada_generica_cross_module_aceptada() {
    // cliente.aba: totalN (flotante) y totalE (exacto) llaman genéricos de
    // la lib con C=3 LIGADO por unificación de dims reales.
    check_project_of(&format!("{}/cliente.aba", EX)).expect("cliente verifica");
}

#[test]
fn m8_privada_sigue_dando_e9990() {
    let t = TempSrc::new(
        "privada",
        &[
            ("statslib.aba", statslib_src()),
            (
                "principal.aba",
                "module principal;\nimport statslib.*;\nunit s;\nexport function f(x : Approx64[s]) -> Approx64[s] is begin return compensa(x); end f;\n".to_string(),
            ),
        ],
    );
    let err = check_project_of(&t.path(1)).expect_err("compensa es privada");
    assert!(err.contains("E9990") && err.contains("privada"), "{}", err);
}

// ─── B. Cotas del callee contra la ligadura ─────────────────────────────────

#[test]
fn m8_vinculo_concreto_viola_la_cota_e0402() {
    // 20 filas contra la cota 1..16 de sumaN: la prueba del cuerpo de
    // sumaN solo vale dentro de su cota → E0402 con la ligadura culpable.
    let t = TempSrc::new(
        "cota20",
        &[
            ("statslib.aba", statslib_src()),
            (
                "violacota.aba",
                "module violacota;\nimport statslib.*;\nunit s;\nexport function mal(v : Matrix<20, 1, Approx64[s]>) -> Approx64[s] is\nbegin\n    return sumaN(v);\nend mal;\n".to_string(),
            ),
        ],
    );
    let err = check_project_of(&t.path(1)).expect_err("C=20 viola 1..16");
    assert!(err.contains("E0402"), "{}", err);
    assert!(err.contains("C=20") && err.contains("1..16"), "{}", err);
}

#[test]
fn m8_paso_simbolico_con_cota_subsumada_ok() {
    // El llamador tiene SU genérico C acotado 1..16 — subsume la cota del
    // callee: el paso simbólico es demostrable.
    let t = TempSrc::new(
        "subsume",
        &[
            ("statslib.aba", statslib_src()),
            (
                "envuelve.aba",
                "module envuelve;\nimport statslib.*;\nunit s;\nexport function envuelve<C : Dim in 1..16>(v : Matrix<C, 1, Approx64[s]>) -> Approx64[s] is\nbegin\n    return sumaN(v);\nend envuelve;\n".to_string(),
            ),
        ],
    );
    check_project_of(&t.path(1)).expect("cota 1..16 ⊆ 1..16 subsume");
}

#[test]
fn m8_paso_simbolico_con_cota_mas_ancha_es_e0402() {
    // El llamador promete C ∈ 1..32 pero el callee solo probó 1..16:
    // el paso simbólico NO es demostrable → E0402.
    let t = TempSrc::new(
        "ancha",
        &[
            ("statslib.aba", statslib_src()),
            (
                "ancha.aba",
                "module ancha;\nimport statslib.*;\nunit s;\nexport function pasa<C : Dim in 1..32>(v : Matrix<C, 1, Approx64[s]>) -> Approx64[s] is\nbegin\n    return sumaN(v);\nend pasa;\n".to_string(),
            ),
        ],
    );
    let err = check_project_of(&t.path(1)).expect_err("1..32 ⊄ 1..16");
    assert!(err.contains("E0402"), "{}", err);
    assert!(err.contains("acótala"), "{}", err);
}

#[test]
fn m8_matriz_flotante_unifica_en_assignable_fval() {
    // El hueco que M8 cerró INTRA-módulo también: una matriz flotante con
    // dims CONCRETAS ligando el genérico de un callee del mismo módulo.
    let src = "module intra;\nunit s;\nexport function sumaN<C : Dim in 1..16>(v : Matrix<C, 1, Approx64[s]>) -> Approx64[s] is\nbegin\n    var acc : Approx64[s] = 0.0f64;\n    for i in 1..C loop\n        acc := acc + v[i, 1];\n    end loop;\n    return acc;\nend sumaN;\nexport function totalN(v : Matrix<3, 1, Approx64[s]>) -> Approx64[s] is\nbegin\n    return sumaN(v);\nend totalN;\n";
    let m = parse_ok(src);
    let out = check::check_module(&m);
    assert!(
        out.ok,
        "{:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
}

// ─── C. Ejecución cross-module ──────────────────────────────────────────────

#[test]
fn m8_ejecuta_generico_flotante_y_exacto() {
    let ir = load_project(&format!("{}/cliente.aba", EX)).expect("proyecto");
    let m = Val::mat(3, 1, vec![Val::Real64(1.0), Val::Real64(2.0), Val::Real64(3.0)]);
    let r = interp::Interp::run_entry(&ir, "totalN", &[m]).expect("corrida");
    assert_eq!(r.show(), "6");
    let m = Val::mat(3, 1, vec![Val::dec(1500, 3), Val::dec(2500, 3), Val::dec(3000, 3)]);
    let r = interp::Interp::run_entry(&ir, "totalE", &[m]).expect("corrida");
    assert_eq!(r.show(), "7.000");
}

#[test]
fn m8_rom_generica_ejecuta() {
    // La stdlib EMBEBIDA (M7) también exporta genéricos y se consumen
    // igual: sumatoria con C=3 ligado por unificación.
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let m = Val::mat(3, 1, vec![Val::dec(1000, 2), Val::dec(2000, 2), Val::dec(3000, 2)]);
    let r = interp::Interp::run_entry(&ir, "total_partes", &[m]).expect("corrida");
    assert_eq!(r.show(), "60.00");
}

// ─── D. IR fusionado + backend C ────────────────────────────────────────────

#[test]
fn m8_ir_fusionado_califica_el_generico() {
    let ir = load_project(&format!("{}/cliente.aba", EX)).expect("proyecto");
    let f = ir.find("statslib.sumaN").expect("statslib.sumaN en el IR");
    assert_eq!(f.generic_names, vec!["C"]);
    assert!(f.export, "el genérico fusionado conserva export");
    assert!(
        f.dim_sources.iter().any(|d| d.name == "C"),
        "sus dims vienen de los args (dim_sources)"
    );
    let totaln = ir.find("totalN").expect("totalN");
    let llama = totaln
        .blocks
        .iter()
        .flat_map(|b| b.ins.iter())
        .any(|i| matches!(i, abada_checker::ir::Ins::Call { func, .. } if func == "statslib.sumaN"));
    assert!(llama, "la llamada debe apuntar al genérico calificado");
}

#[test]
fn m8_c_fusionado_generico_compila_enlaza_y_corre() {
    let ir = load_project(&format!("{}/cliente.aba", EX)).expect("proyecto");
    let c = backend_c::emit_module(&ir);
    let dir = std::env::temp_dir().join(format!("aba_m8_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let cpath = dir.join("cliente.c");
    let hpath = dir.join("cliente.h");
    let mpath = dir.join("main.c");
    let bpath = dir.join("prog");
    std::fs::write(&cpath, &c).expect("escribir C");
    std::fs::write(&hpath, backend_c::emit_header(&ir).expect("header")).expect("escribir H");
    // totalN NO es genérica: su wrapper ABI aplana la matriz a
    // (datos, filas, cols) y dentro pasa las dims al genérico calificado.
    std::fs::write(
        &mpath,
        "#include <stdio.h>\n\
         #include \"cliente.h\"\n\
         int main(void) {\n\
             static double datos[3] = {1.0, 2.0, 3.0};\n\
             printf(\"%g\\n\", abada_cliente_totalN(datos, 3, 1));\n\
             return 0;\n\
         }\n",
    )
    .expect("escribir driver");
    let comp = std::process::Command::new("cc")
        .arg(&cpath)
        .arg(&mpath)
        .arg("-I")
        .arg(&dir)
        .arg("-o")
        .arg(&bpath)
        .output()
        .expect("invocar cc");
    assert!(
        comp.status.success(),
        "el C con genéricos cross-module debe compilar y enlazar: {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = std::process::Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "6");
    let _ = std::fs::remove_dir_all(&dir);
}
