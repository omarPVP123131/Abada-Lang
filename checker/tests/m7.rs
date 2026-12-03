//! Batería M7: stdlib embebida en el binario (`std.money` como ROM).
//!
//! `std.*` deja de ser declarativo (M6) y resuelve contra la stdlib que
//! viaja DENTRO del ejecutable (`include_str!`, cero deps, binario único).
//! El descubridor nunca busca `std.*` en disco; un `std.*` no registrado
//! es E0100. Las cláusulas `where` ENCADENAN entre módulos: la demostración
//! de rango del llamador es la que acepta la llamada a la stdlib.
//!
//! Frentes:
//! A. Registro ROM + parser de nombres de módulo punteados.
//! B. Descubrimiento: std embebido, std desconocido (E0100), corpus real.
//! C. Semántica de std.money: half-even, truncado, tasa, 'div, sombra.
//! D. Backend C del proyecto fusionado con la ROM.
//! E. Regresión: TODO el corpus de ejemplos sigue aceptándose.

use std::path::PathBuf;

use abada_checker::app::check;
use abada_checker::app::env::Env;
use abada_checker::app::link;
use abada_checker::app::stdlib;
use abada_checker::ir::backend_c;
use abada_checker::ir::interp::{self, Val};
use abada_checker::ir::link as ir_link;
use abada_checker::ir::lower::lower_module;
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

/// El IR de `std.money` tal cual viaja embebido en el binario.
fn money_ir() -> abada_checker::ir::IrModule {
    let module = parse_module(stdlib::MONEY).expect("parse de std.money");
    let out = check::check_module(&module);
    assert!(
        out.ok,
        "std.money debía verificar: {:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
    let env = Env::build(&module).expect("entorno de std.money");
    lower_module(&module, &env).expect("bajada de std.money")
}

/// Escribe archivos temporalmente con nombres únicos y los borra al terminar.
struct TempSrc {
    paths: Vec<PathBuf>,
}

impl TempSrc {
    fn new(name: &str, files: &[(&str, &str)]) -> Self {
        let dir = std::env::temp_dir().join(format!("aba_m7_{}_{}", name, std::process::id()));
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

// ─── A. Registro ROM + parser punteado ──────────────────────────────────────

#[test]
fn m7_module_punteado_se_parsea() {
    let m = parse_module("module std.money;\nunit u;\nfunction f() -> Decimal<4, 2> is begin return 1.00; end f;\n")
        .expect("parse");
    assert_eq!(m.name, "std.money");
}

#[test]
fn m7_registro_rom_hit_y_miss() {
    assert!(stdlib::lookup("std.money").is_some(), "std.money está en la ROM");
    assert!(stdlib::lookup("std.futuro").is_none());
    assert!(stdlib::lookup("statslib").is_none(), "los módulos de usuario NO viven en la ROM");
    assert!(stdlib::names().contains(&"std.money"));
    let fuente = stdlib::lookup("std.money").unwrap();
    assert!(fuente.contains("module std.money;"), "la fuente embebida se declara a sí misma");
}

#[test]
fn m7_stdlib_money_verifica_y_baja_sola() {
    let ir = money_ir();
    for f in ["centavos", "trunca", "aplica_tasa", "mitad"] {
        assert!(ir.find(f).is_some(), "std.money debe exportar {}", f);
        assert!(ir.find(f).unwrap().export, "{} debe ser export", f);
    }
}

// ─── B. Descubrimiento ──────────────────────────────────────────────────────

#[test]
fn m7_descubre_std_embebido_sin_disco() {
    // En un directorio SIN `std/`: la ROM del binario responde igual.
    let t = TempSrc::new(
        "rom",
        &[(
            "principal.aba",
            "module principal;\nimport std.money.*;\nunit u;\nexport function f(x : Approx64) -> Approx64 is begin return x; end f;\n",
        )],
    );
    let project = link::discover(&t.path(0)).expect("std.money vive en el binario");
    assert_eq!(project.deps.len(), 1);
    assert_eq!(project.deps[0].module.name, "std.money");
    assert_eq!(project.deps[0].path.to_string_lossy(), "stdlib://std.money.aba");
}

#[test]
fn m7_std_desconocido_es_e0100() {
    let t = TempSrc::new(
        "std404",
        &[(
            "principal.aba",
            "module principal;\nimport std.futuro.*;\nunit u;\nexport function f(x : Approx64) -> Approx64 is begin return x; end f;\n",
        )],
    );
    let err = link::discover(&t.path(0)).expect_err("std.futuro no existe");
    assert!(err.contains("E0100"), "{}", err);
    assert!(err.contains("std.futuro") && err.contains("stdlib"), "{}", err);
}

#[test]
fn m7_facturacion_resuelve_su_import_historico() {
    // facturacion.aba declara `import std.money.*;` desde el corpus M0:
    // con la ROM ya NO es decorativo — resuelve y el proyecto verifica.
    let project = link::discover(&format!("{}/facturacion.aba", EX)).expect("clausura");
    assert_eq!(project.deps.len(), 1);
    assert_eq!(project.deps[0].module.name, "std.money");
    let flat = link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, false);
    assert!(out.ok, "{:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
}

// ─── C. Semántica de std.money ──────────────────────────────────────────────

#[test]
fn m7_centavos_half_even_al_par() {
    let ir = money_ir();
    // 1.2345 → 123.45 → al PAR 1.23; 1.2350 → 123.50 → al PAR 1.24.
    let r = interp::Interp::run_entry(&ir, "centavos", &[Val::dec(12345, 4)]).unwrap();
    assert_eq!(r.show(), "1.23");
    let r = interp::Interp::run_entry(&ir, "centavos", &[Val::dec(12350, 4)]).unwrap();
    assert_eq!(r.show(), "1.24");
    // Borde del tipo: 99999999.9999 → half-even sube a 100000000.00,
    // que CABE en Decimal<12,2> (mantisa 10^10 ≤ 10^12-1).
    let r = interp::Interp::run_entry(&ir, "centavos", &[Val::dec(999999999999, 4)]).unwrap();
    assert_eq!(r.show(), "100000000.00");
}

#[test]
fn m7_trunca_hacia_cero() {
    let ir = money_ir();
    let r = interp::Interp::run_entry(&ir, "trunca", &[Val::dec(12399, 4)]).unwrap();
    assert_eq!(r.show(), "1.23");
    let r = interp::Interp::run_entry(&ir, "trunca", &[Val::dec(-12399, 4)]).unwrap();
    assert_eq!(r.show(), "-1.23");
}

#[test]
fn m7_aplica_tasa_un_solo_redondeo() {
    let ir = money_ir();
    // 10.05 × 0.16 = 1.6080 (exacto, escala 6) → half_even → 1.61? NO:
    // 160.80 al par es 160 (par)... el empate es .80, no hay empate: 1.608
    // → 1.61 (0.8 > 0.5 sube).
    let r = interp::Interp::run_entry(&ir, "aplica_tasa", &[Val::dec(1005, 2), Val::dec(1600, 4)]).unwrap();
    assert_eq!(r.show(), "1.61");
    // Empate exacto a centavo: 100.00 × 0.125 = 12.500 → al PAR 12.00? No:
    // 12.500 → 1250 → al par 1250 es PAR → 12.50.
    let r = interp::Interp::run_entry(&ir, "aplica_tasa", &[Val::dec(10000, 2), Val::dec(1250, 4)]).unwrap();
    assert_eq!(r.show(), "12.50");
    // IVA canónico: 100.00 × 0.16 = 16.00 sin sorpresas.
    let r = interp::Interp::run_entry(&ir, "aplica_tasa", &[Val::dec(10000, 2), Val::dec(1600, 4)]).unwrap();
    assert_eq!(r.show(), "16.00");
}

#[test]
fn m7_mitad_divisor_literal_demostrado() {
    let ir = money_ir();
    // 10.05 / 2 = 5.025 → half_even al par → 5.02.
    let r = interp::Interp::run_entry(&ir, "mitad", &[Val::dec(1005, 2)]).unwrap();
    assert_eq!(r.show(), "5.02");
    // 10.06 / 2 = 5.03 exacto.
    let r = interp::Interp::run_entry(&ir, "mitad", &[Val::dec(1006, 2)]).unwrap();
    assert_eq!(r.show(), "5.03");
}

#[test]
fn m7_ejecuta_compra_end_to_end() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let r = interp::Interp::run_entry(&ir, "compra", &[Val::dec(10000, 2), Val::dec(1600, 4)]).unwrap();
    assert_eq!(r.show(), "16.00");
    let r = interp::Interp::run_entry(&ir, "cierra_precio", &[Val::dec(12345, 4)]).unwrap();
    assert_eq!(r.show(), "1.23");
}

#[test]
fn m7_sombra_local_gana_sobre_la_stdlib() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    // a_mitades usa la `mitad` LOCAL (ceiling): 10.05/2 → 5.03, no el
    // 5.02 half_even de la stdlib.
    let r = interp::Interp::run_entry(&ir, "a_mitades", &[Val::dec(1005, 2)]).unwrap();
    assert_eq!(r.show(), "5.03");
}

#[test]
fn m7_where_encadena_entre_modulos() {
    // Sin el acotado where [0,1] en el llamador, la llamada a aplica_tasa
    // es E0501: la demostración debe EXISTIR en el llamador también.
    let t = TempSrc::new(
        "where",
        &[(
            "sinacoto.aba",
            "module sinacoto;\nimport std.money.*;\ntype T2 = Decimal<5, 4>;\nexport function usa(base : Decimal<12, 2>, t : T2) -> Decimal<12, 2> is\nbegin\n    return aplica_tasa(base, t);\nend usa;\n",
        )],
    );
    let project = link::discover(&t.path(0)).expect("clausura");
    let flat = link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, false);
    assert!(!out.ok, "la tasa sin acotar debe ser rechazada");
    let rendered: Vec<String> = out.diags.iter().map(|d| d.render()).collect();
    assert!(rendered.iter().any(|r| r.contains("E0501")), "{}", rendered.join("\n"));
}

#[test]
fn m7_where_encadena_y_acepta() {
    // El espejo positivo: con el MISMO acotado [0,1] en el llamador, la
    // llamada se acepta (es la estructura de stdcliente.aba).
    let t = TempSrc::new(
        "whereok",
        &[(
            "acotado.aba",
            "module acotado;\nimport std.money.*;\ntype Tasa = Decimal<5, 4> where 0.0000 .. 1.0000;\nexport function usa(base : Decimal<12, 2>, t : Tasa) -> Decimal<12, 2> is\nbegin\n    return aplica_tasa(base, t);\nend usa;\n",
        )],
    );
    let project = link::discover(&t.path(0)).expect("clausura");
    let flat = link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, false);
    assert!(
        out.ok,
        "{:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
}

// ─── D. Backend C del proyecto fusionado con la ROM ─────────────────────────

#[test]
fn m7_ir_fusionado_califica_la_stdlib() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    assert!(ir.find("std.money.centavos").is_some());
    assert!(ir.find("std.money.aplica_tasa").is_some());
    // La `mitad` LOCAL no se califica (sombra decidida una vez).
    assert!(ir.find("mitad").is_some(), "la sombra local conserva su nombre");
    let compra = ir.find("compra").expect("compra");
    let llama = compra
        .blocks
        .iter()
        .flat_map(|b| b.ins.iter())
        .any(|i| matches!(i, abada_checker::ir::Ins::Call { func, .. } if func == "std.money.aplica_tasa"));
    assert!(llama, "la llamada debe apuntar al nombre calificado de la ROM");
}

#[test]
fn m7_header_sin_colisiones_con_la_rom() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let h = backend_c::emit_header(&ir).expect("header");
    assert!(h.contains("abada_stdcliente_compra"), "{}", h);
    assert!(
        h.contains("abada_stdcliente_std_money_aplica_tasa"),
        "los exports de la ROM quedan calificados: {}",
        h
    );
}

#[test]
fn m7_c_fusionado_compila_enlaza_y_corre() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let c = backend_c::emit_module(&ir);
    let dir = std::env::temp_dir().join(format!("aba_m7_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let cpath = dir.join("stdcliente.c");
    let hpath = dir.join("stdcliente.h");
    let mpath = dir.join("main.c");
    let bpath = dir.join("prog");
    std::fs::write(&cpath, &c).expect("escribir C");
    std::fs::write(&hpath, backend_c::emit_header(&ir).expect("header")).expect("escribir H");
    // El driver incluye el header ABI del módulo fusionado: tipos y
    // prototipos vienen del .h, no se re-declaran a mano.
    std::fs::write(
        &mpath,
        "#include <stdio.h>\n\
         #include \"stdcliente.h\"\n\
         int main(void) {\n\
             printf(\"%lld %lld\\n\", (long long)abada_stdcliente_std_money_centavos(12345),\n\
                    (long long)abada_stdcliente_std_money_aplica_tasa(10000, 1600));\n\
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
        "el C con la ROM embebida debe compilar y enlazar: {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = std::process::Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "123 1600");
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── E. Regresión del corpus completo ───────────────────────────────────────

#[test]
fn m7_corpus_completo_sigue_verde() {
    let casos = [
        "dinamica.aba",
        "facturacion.aba",
        "patrones.aba",
        "presupuesto.aba",
        "simstat.aba",
        "statslib.aba",
        "cliente.aba",
        "stdcliente.aba",
    ];
    for c in casos {
        let path = format!("{}/{}", EX, c);
        let project = link::discover(&path).unwrap_or_else(|e| panic!("{}: {}", c, e));
        let flat = link::flatten(&project.deps);
        let out = check::check_project(&project.main, &flat, false);
        assert!(
            out.ok,
            "{}: {:?}",
            c,
            out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
        );
    }
}
