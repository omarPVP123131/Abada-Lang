//! Batería M9: stdlib v2 — `std.stat` (genéricos de M8 en la ROM) y
//! `std.si` (prefijos SI exactos).
//!
//! La ROM crece con lo que el corpus pedía: estadística (media flotante
//! genérica, varianza por E[x²]−m², media EXACTA con divisor acotado por
//! TIPO — la demostración R3 de divisor ≠ 0 vive en la cláusula where y
//! ENCADENA al llamador) y prefijos SI exactos (×10^k y ÷10^k sin
//! pérdida, con UN redondeo explícito que documenta la intención).
//!
//! Hallazgos verificados aquí:
//! * El álgebra de unidades flotantes ya trata el conteo dimensionless:
//!   `[s]/[] = [s]` — la media con `n : Approx64` verifica sin trucos.
//! * `media_exacta` retorna `Decimal<13,6>`: con n=1 la media es la suma
//!   completa (8 × 10^6/10^6 → 13 dígitos demostrado por intervalos).
//! * El `Conteo where 1..999` de la ROM obliga al llamador a acotar SU n
//!   (M7: las cotas where encadenan) — sin acotar es E0501.
//!
//! Frentes:
//! A. Registro ROM (3 módulos) y verificación standalone.
//! B. Descubrimiento multi-ROM y ejecución cross-module.
//! C. Cotas: where del Conteo encadena (E0501), genérico contrasta (E0402).
//! D. IR calificado + C fusionado con la ROM v2 (gcc).
//! E. Regresión del corpus completo.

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

fn rom_ir(fuente: &'static str) -> abada_checker::ir::IrModule {
    let module = parse_module(fuente).expect("parse del módulo ROM");
    let out = check::check_module(&module);
    assert!(
        out.ok,
        "la ROM debía verificar: {:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
    let env = Env::build(&module).expect("entorno ROM");
    lower_module(&module, &env).expect("bajada ROM")
}

/// Verifica el proyecto y devuelve los diagnósticos renderizados si falla.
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

struct TempSrc {
    paths: Vec<PathBuf>,
}

impl TempSrc {
    fn new(name: &str, files: &[(&str, String)]) -> Self {
        let dir = std::env::temp_dir().join(format!("aba_m9_{}_{}", name, std::process::id()));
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

// ─── A. Registro ROM y verificación standalone ──────────────────────────────

#[test]
fn m9_registro_rom_tres_modulos() {
    assert!(stdlib::lookup("std.stat").is_some());
    assert!(stdlib::lookup("std.si").is_some());
    assert!(stdlib::lookup("std.money").is_some());
    assert!(stdlib::lookup("std.otro").is_none());
    let fuente = stdlib::lookup("std.stat").unwrap();
    assert!(fuente.contains("module std.stat;"));
    let si = stdlib::lookup("std.si").unwrap();
    assert!(si.contains("module std.si;"));
}

#[test]
fn m9_std_stat_verifica_y_baja_sola() {
    let ir = rom_ir(stdlib::STAT);
    for f in ["media", "varianza", "media_exacta"] {
        let info = ir.find(f).unwrap_or_else(|| panic!("std.stat debe exportar {}", f));
        assert!(info.export, "{} debe ser export", f);
    }
    // El genérico viaja con su cota (M8): C ∈ 1..64.
    let media = ir.find("media").unwrap();
    assert_eq!(media.generic_names, vec!["C"]);
    assert!(media.generic_bounds.iter().any(|(n, b)| n == "C" && *b == Some((1, 64))));
}

#[test]
fn m9_std_si_verifica_sola() {
    let ir = rom_ir(stdlib::SI);
    for f in ["kilo", "mega", "mili", "micro", "centi"] {
        let info = ir.find(f).unwrap_or_else(|| panic!("std.si debe exportar {}", f));
        assert!(info.export, "{} debe ser export", f);
    }
}

// ─── B. Descubrimiento multi-ROM y ejecución ────────────────────────────────

#[test]
fn m9_stdcliente_descubre_tres_rom() {
    let project = link::discover(&format!("{}/stdcliente.aba", EX)).expect("clausura");
    let nombres: Vec<String> = link::flatten(&project.deps)
        .iter()
        .map(|m| m.name.clone())
        .collect();
    assert!(nombres.contains(&"std.money".to_string()));
    assert!(nombres.contains(&"std.si".to_string()));
    assert!(nombres.contains(&"std.stat".to_string()));
    check_project_of(&format!("{}/stdcliente.aba", EX)).expect("stdcliente verifica");
}

#[test]
fn m9_media_y_varianza_flotante_cross_module() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let v = Val::mat(4, 1, vec![Val::Real64(1.0), Val::Real64(2.0), Val::Real64(3.0), Val::Real64(4.0)]);
    // M11: el conteo es rows(v) — sin parámetro n.
    let r = interp::Interp::run_entry(&ir, "media_muestras", &[v.clone()]).unwrap();
    assert_eq!(r.show(), "2.5");
    // Varianza poblacional de [1,2,3,4]: E[x²]=7.5 − m²=6.25 → 1.25.
    let r = interp::Interp::run_entry(&ir, "dispersion", &[v]).unwrap();
    assert_eq!(r.show(), "1.25");
}

#[test]
fn m9_media_exacta_cross_module() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let v = Val::mat(
        4,
        1,
        vec![Val::dec(1000000, 6), Val::dec(2000000, 6), Val::dec(3000000, 6), Val::dec(4000000, 6)],
    );
    let r = interp::Interp::run_entry(&ir, "cierra_media", &[v]).unwrap();
    assert_eq!(r.show(), "2.500000");
}

#[test]
fn m9_prefijos_si_ejecutan() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let r = interp::Interp::run_entry(&ir, "escala_kilo", &[Val::dec(1234, 2)]).unwrap();
    assert_eq!(r.show(), "12340.00");
    let r = interp::Interp::run_entry(&ir, "escala_micro", &[Val::dec(1234, 2)]).unwrap();
    assert_eq!(r.show(), "0.00001234");
}

// ─── C. Cotas: where del Conteo encadena, genérico contrasta ────────────────

// NOTA M11: el test del Conteo encadenado (E0501 al pasar n sin acotar)
// desaparece CON el parámetro n — `rows(v)` ya no toma Conteo del
// llamador. La demostración de divisor ≠ 0 vive ahora en la cota
// `Dim in lo..hi` (test m11_divisor_por_cota); el encadenado where
// sigue cubierto por m7 (std.money Tasa).

#[test]
fn m9_cota_del_generico_de_stat_se_contrasta() {
    // 100 filas contra la cota 1..64 de std.stat.media → E0402 (M8).
    let t = TempSrc::new(
        "cota64",
        &[(
            "grande.aba",
            "module grande;\nimport std.stat.*;\nunit s;\nexport function mal(v : Matrix<100, 1, Approx64[s]>) -> Approx64[s] is\nbegin\n    return media(v);\nend mal;\n".to_string(),
        )],
    );
    let err = check_project_of(&t.path(0)).expect_err("C=100 viola 1..64");
    assert!(err.contains("E0402"), "{}", err);
    assert!(err.contains("C=100") && err.contains("1..64"), "{}", err);
}

// ─── D. IR calificado + backend C de la ROM v2 ──────────────────────────────

#[test]
fn m9_ir_fusionado_califica_stat_y_si() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    assert!(ir.find("std.stat.media").is_some());
    assert!(ir.find("std.stat.varianza").is_some());
    assert!(ir.find("std.si.kilo").is_some());
    let mm = ir.find("media_muestras").expect("media_muestras");
    let llama = mm
        .blocks
        .iter()
        .flat_map(|b| b.ins.iter())
        .any(|i| matches!(i, abada_checker::ir::Ins::Call { func, .. } if func == "std.stat.media"));
    assert!(llama, "la llamada debe apuntar a la media calificada de la ROM");
}

#[test]
fn m9_c_fusionado_compila_enlaza_y_corre() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let c = backend_c::emit_module(&ir);
    let dir = std::env::temp_dir().join(format!("aba_m9_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let cpath = dir.join("stdcliente.c");
    let hpath = dir.join("stdcliente.h");
    let mpath = dir.join("main.c");
    let bpath = dir.join("prog");
    std::fs::write(&cpath, &c).expect("escribir C");
    std::fs::write(&hpath, backend_c::emit_header(&ir).expect("header")).expect("escribir H");
    // media_muestras: (datos, filas, cols) → double (M11: el conteo es
    // rows(v), sin parámetro n); std.si.kilo: i128 → i128.
    std::fs::write(
        &mpath,
        "#include <stdio.h>\n\
         #include \"stdcliente.h\"\n\
         int main(void) {\n\
             static double datos[4] = {1.0, 2.0, 3.0, 4.0};\n\
             double m = abada_stdcliente_media_muestras(datos, 4, 1);\n\
             /* kilo(12.34) = 12340.00 → mantisa 1234000 a escala 2. */
             aba_i128 k = abada_stdcliente_std_si_kilo(1234);\n\
             printf(\"%g %lld\\n\", m, (long long)k);\n\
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
        "el C con la ROM v2 debe compilar y enlazar: {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = std::process::Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "2.5 1234000");
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── E. Regresión del corpus completo ───────────────────────────────────────

#[test]
fn m9_corpus_completo_sigue_verde() {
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
