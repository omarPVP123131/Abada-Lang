//! Batería M6: linking multi-módulo (RFC-0003 §frontera multi-módulo).
//!
//! El principal declara `import <módulo>.*;`, el CLI descubre la clausura
//! entre archivos hermanos (`<dir>/<segmento>.aba`), las firmas `export`
//! de las dependencias se INYECTAN en el entorno del principal (comparación
//! estructural de tipos resueltos) y el IR se fusiona con nombres
//! calificados `{módulo}.{fn}` (símbolos C únicos vía `san()`).
//!
//! Reglas cubiertas:
//! 1. Solo `export` sin genéricos cruza la frontera; lo demás → `hidden`
//!    (diagnóstico E9990 al llamarlo).
//! 2. La sombra local manda: si el principal define `duplica`, esa gana.
//! 3. Ciclos de imports → error; profundidad acotada. `std.*` resuelve
//!    contra la stdlib embebida en el binario (M7; M6 lo tenía declarativo).
//! 4. El C emitido del módulo FUSIONADO enlaza: prototipos adelantados
//!    para todas las funciones (el principal se emite antes que sus deps).
//!
//! Frentes:
//! A. Captura de imports y descubrimiento de proyectos.
//! B. Inyección de firmas y visibilidad (E9990, sombra).
//! C. IR fusionado: nombres calificados, llamadas redirigidas, ejecución.
//! D. Backend C del módulo fusionado: compila, enlaza y corre (gcc).

use std::path::PathBuf;
use std::process::Command;

use abada_checker::app::check;
use abada_checker::app::env::Env;
use abada_checker::app::link;
use abada_checker::ir::backend_c;
use abada_checker::ir::interp::{self, Val};
use abada_checker::ir::link as ir_link;
use abada_checker::ir::lower::lower_module;
use abada_checker::lang::ast::Module;
use abada_checker::syntax::parse_module;

const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");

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

fn parse_ok(src: &str) -> Module {
    parse_module(src).expect("parse del módulo")
}

fn lower_src(src: &str) -> abada_checker::ir::IrModule {
    let module = parse_ok(src);
    let env = Env::build(&module).expect("entorno");
    let out = check::check_module(&module);
    assert!(out.ok, "el módulo debía verificar: {:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
    lower_module(&module, &env).expect("bajada")
}

/// Escribe archivos temporalmente con nombres únicos y los borra al terminar.
struct TempSrc {
    paths: Vec<PathBuf>,
}

impl TempSrc {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("aba_m6_{}_{}", name, std::process::id()));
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

// ─── A. Captura de imports y descubrimiento ─────────────────────────────────

#[test]
fn m7_std_import_en_el_ast() {
    let m = parse_ok(
        "module cliente;\nimport statslib.*;\nunit u;\nexport function f(x : Approx64) -> Approx64 is begin return x; end f;\n",
    );
    // El parser captura el primer segmento del import (el módulo).
    assert_eq!(m.imports, vec!["statslib"]);
}

#[test]
fn m7_std_money_resuelve_embebido() {
    // M7 (evolución de la regla M6): `std.*` resuelve contra la STDLIB
    // EMBEBIDA en el binario — sin archivo hermano y sin buscar en disco.
    let dir = std::env::temp_dir().join(format!("aba_m6_std_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let p = dir.join("principal.aba");
    std::fs::write(
        &p,
        "module principal;\nimport std.money;\nunit s;\nexport function f(x : Approx64) -> Approx64 is begin return x; end f;\n",
    )
    .expect("escritura");
    let project = link::discover(&p.to_string_lossy()).expect("std.money vive en la ROM");
    assert_eq!(project.deps.len(), 1, "std.money entra a la clausura");
    assert_eq!(project.deps[0].module.name, "std.money");
    assert_eq!(project.deps[0].path.to_string_lossy(), "stdlib://std.money.aba");
    let flat = link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, false);
    assert!(out.ok, "{:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
    let _ = std::fs::remove_dir(&dir);
}

#[test]
fn m6_descubre_hermanos_y_flatten() {
    let project = link::discover(&format!("{}/cliente.aba", EX)).expect("clausura");
    assert_eq!(project.main.name, "cliente");
    let flat = link::flatten(&project.deps);
    assert_eq!(flat.len(), 1, "statslib debe entrar a la clausura");
    assert_eq!(flat[0].name, "statslib");
}

#[test]
fn m6_ciclo_de_imports_es_error() {
    let t = TempSrc::new(
        "ciclo",
        &[
            (
                "cicloa.aba",
                "module cicloa;\nimport ciclob.*;\nunit u;\nexport function fa(x : Approx64) -> Approx64 is begin return x; end fa;\n",
            ),
            (
                "ciclob.aba",
                "module ciclob;\nimport cicloa.*;\nunit u;\nexport function fb(x : Approx64) -> Approx64 is begin return x; end fb;\n",
            ),
        ],
    );
    let err = link::discover(&t.path(0)).expect_err("el ciclo debe fallar");
    assert!(err.contains("ciclo"), "el error debe mencionar el ciclo: {}", err);
}

#[test]
fn m6_import_real_ausente_es_e0100() {
    // Un import que NO empieza por `std.` exige archivo hermano: su
    // ausencia es E0100, no un silencio.
    let t = TempSrc::new(
        "ausente",
        &[(
            "principal.aba",
            "module principal;\nimport fantasma.*;\nunit u;\nexport function f(x : Approx64) -> Approx64 is begin return x; end f;\n",
        )],
    );
    let err = link::discover(&t.path(0)).expect_err("el módulo ausente debe fallar");
    assert!(err.contains("E0100"), "{}", err);
    assert!(err.contains("fantasma"), "debe nombrar al módulo buscado: {}", err);
}

#[test]
fn m6_nombre_de_modulo_debe_cuadrar_con_el_import() {
    let t = TempSrc::new(
        "mismatch",
        &[
            (
                "principal.aba",
                "module principal;\nimport impostor.*;\nunit u;\nexport function f(x : Approx64) -> Approx64 is begin return x; end f;\n",
            ),
            (
                "impostor.aba",
                "module otro_nombre;\nunit u;\nexport function g(x : Approx64) -> Approx64 is begin return x; end g;\n",
            ),
        ],
    );
    let err = link::discover(&t.path(0)).expect_err("el nombre debe cuadrar");
    assert!(
        err.contains("otro_nombre"),
        "el error debe nombrar el módulo real: {}",
        err
    );
}

// ─── B. Inyección de firmas y visibilidad ───────────────────────────────────

fn statslib_module() -> Module {
    let src = std::fs::read_to_string(format!("{}/statslib.aba", EX)).expect("statslib");
    parse_ok(&src)
}

#[test]
fn m6_export_inyectado_permite_llamar() {
    let main = parse_ok(
        "module cliente;\nimport statslib.*;\nunit s;\nexport function uso(x : Approx64[s]) -> Approx64[s] is begin return media(x, 3.0f64); end uso;\n",
    );
    let dep = statslib_module();
    let out = check::check_project(&main, &[&dep], false);
    assert!(out.ok, "{:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
}

#[test]
fn m6_privada_da_e9990_con_hint() {
    let main = parse_ok(
        "module cliente;\nimport statslib.*;\nunit s;\nexport function uso(x : Approx64[s]) -> Approx64[s] is begin return compensa(x); end uso;\n",
    );
    let dep = statslib_module();
    let out = check::check_project(&main, &[&dep], false);
    assert!(!out.ok, "llamar una privada debe fallar");
    let rendered: Vec<String> = out.diags.iter().map(|d| d.render()).collect();
    assert!(rendered.iter().any(|r| r.contains("E9990")), "{}", rendered.join("\n"));
    assert!(
        rendered.iter().any(|r| r.contains("statslib") && r.contains("privada")),
        "el hint debe nombrar al módulo y la causa: {}",
        rendered.join("\n")
    );
}

#[test]
fn m6_sombra_local_manda_en_el_link() {
    // El principal define SU propia `duplica` (×2): la del módulo importado
    // no pisa la local ni en el check ni en el IR fusionado.
    let main = parse_ok(
        "module cliente;\nimport statslib.*;\nunit s;\nexport function pipeline(a : Approx64[s]) -> Approx64[s] is begin return duplica(a); end pipeline;\nexport function duplica(a : Approx64[s]) -> Approx64[s] is begin return a * 2.0f64; end duplica;\n",
    );
    let dep = statslib_module();
    let out = check::check_project(&main, &[&dep], false);
    assert!(out.ok, "{:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
    let env = check::project_env(&main, &[&dep]).expect("entorno del proyecto");
    let main_ir = lower_module(&main, &env).expect("bajada");
    let e = Env::build(&dep).expect("entorno dep");
    let dep_ir = lower_module(&dep, &e).expect("bajada dep");
    let fused = ir_link::link(main_ir, vec![dep_ir]).expect("fusión");
    // pipeline(2) = duplica local(2) = 4 — no 6 (la ×3 de la lib).
    let r = interp::Interp::run_entry(&fused, "pipeline", &[Val::Real64(2.0)]).expect("corrida");
    assert_eq!(r.show(), "4");
}

// ─── C. IR fusionado: nombres calificados y ejecución ───────────────────────

#[test]
fn m6_ir_fusionado_califica_y_redirige() {
    let ir = load_project(&format!("{}/cliente.aba", EX)).expect("proyecto");
    // Las funciones de la dependencia entran calificadas.
    assert!(ir.find("statslib.media").is_some(), "debe existir statslib.media");
    assert!(ir.find("statslib.duplica").is_some(), "debe existir statslib.duplica");
    // La privada también se fusiona (necesaria para enlazar) pero marcada.
    let compensa = ir.find("statslib.compensa").expect("compensa en el IR");
    assert!(!compensa.export, "la privada no se exporta");
    // El principal conserva sus nombres SIN calificar (sombra local = ya
    // decidió el checker); solo las dependencias entran calificadas.
    assert!(ir.find("pipeline").is_some(), "el principal no se califica");
    let pipeline = ir.find("pipeline").expect("pipeline");
    let llama = pipeline.blocks.iter().flat_map(|b| b.ins.iter()).any(|i| {
        matches!(i, abada_checker::ir::Ins::Call { func, .. } if func == "statslib.media")
    });
    assert!(llama, "la llamada debe apuntar al nombre calificado");
}

#[test]
fn m6_ejecuta_pipeline_cross_module() {
    let ir = load_project(&format!("{}/cliente.aba", EX)).expect("proyecto");
    let r = interp::Interp::run_entry(&ir, "pipeline", &[Val::Real64(2.0), Val::Real64(4.0)])
        .expect("corrida");
    assert_eq!(r.show(), "6"); // media(2,4)=3 × duplica(3)=6
}

#[test]
fn m6_ejecuta_result_cross_module() {
    let ir = load_project(&format!("{}/cliente.aba", EX)).expect("proyecto");
    // Decimal exacto: mantisa 1500 a escala 3 ("1.500") y 2500 ("2.500").
    let r = interp::Interp::run_entry(&ir, "cierra", &[Val::dec(1500, 3), Val::dec(2500, 3)])
        .expect("corrida");
    assert_eq!(r.show(), "Ok(2.000)");
}

#[test]
fn m6_ejecuta_matriz_cross_module() {
    let ir = load_project(&format!("{}/cliente.aba", EX)).expect("proyecto");
    let m = Val::mat(
        4,
        1,
        vec![
            Val::Real64(1.0),
            Val::Real64(2.0),
            Val::Real64(3.0),
            Val::Real64(4.0),
        ],
    );
    let r = interp::Interp::run_entry(&ir, "total", &[m]).expect("corrida");
    assert_eq!(r.show(), "10"); // suma4(1+2+3+4)
}

// ─── D. Backend C del módulo fusionado ──────────────────────────────────────

#[test]
fn m6_header_sin_colisiones_de_simbolos() {
    let ir = load_project(&format!("{}/cliente.aba", EX)).expect("proyecto");
    let h = backend_c::emit_header(&ir).expect("header");
    assert!(h.contains("abada_cliente_cierra"), "{}", h);
    assert!(
        h.contains("abada_cliente_statslib_media"),
        "los exports de la dependencia quedan calificados: {}",
        h
    );
}

#[test]
fn m6_c_fusionado_compila_enlaza_y_corre() {
    let ir = load_project(&format!("{}/cliente.aba", EX)).expect("proyecto");
    let c = backend_c::emit_module(&ir);
    let dir = std::env::temp_dir().join(format!("aba_m6_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let cpath = dir.join("cliente.c");
    let mpath = dir.join("main.c");
    let bpath = dir.join("prog");
    std::fs::write(&cpath, &c).expect("escribir C");
    std::fs::write(
        &mpath,
        "#include <stdio.h>\n\
         double abada_cliente_statslib_media(double a, double b);\n\
         int main(void) { printf(\"%g\\n\", abada_cliente_statslib_media(3.0, 5.0)); return 0; }\n",
    )
    .expect("escribir driver");
    let comp = Command::new("cc")
        .arg(&cpath)
        .arg(&mpath)
        .arg("-o")
        .arg(&bpath)
        .output()
        .expect("invocar cc");
    assert!(
        comp.status.success(),
        "el módulo FUSIONADO debe compilar y enlazar: {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = Command::new(&bpath).output().expect("ejecutar binario");
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "4");
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m6_libreria_standalone_sigue_valida() {
    // statslib auto-contenida: sin imports, verifica sola y baja sola.
    let dep = statslib_module();
    let out = check::check_module(&dep);
    assert!(out.ok, "{:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
    let ir = lower_src(&std::fs::read_to_string(format!("{}/statslib.aba", EX)).unwrap());
    assert!(ir.find("duplica").is_some());
}
