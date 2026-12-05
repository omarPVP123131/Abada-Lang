//! Batería M11: conversión Dim→valor — builtins `rows(e)`/`cols(e)`.
//!
//! La restricción artificial que M9 dejó en la API de `std.stat` (el
//! conteo `n` explícito) se elimina: `rows(v)` materializa la dimensión
//! REAL como un Decimal exacto dimensionless con intervalo `[1, hi]`
//! demostrado por la cota de la dim (`Dim in lo..hi` o dim literal).
//!
//! * La base 1 del lenguaje garantiza lo ≥ 1; el `hi` viene de la cota.
//! * En Exact, ese intervalo ES la demostración R3: `x'div(rows(v), …)`
//!   no necesita checked (0 ∉ [1,hi]).
//! * En Approx atraviesa `approx()` (explícito, R4): la división flotante
//!   no verifica cero estáticamente (E0601 es runtime) y rows ≥ 1 nunca
//!   la dispara.
//! * IR: los ops muertos `RowsOf`/`ColsOf` (presentes desde M2 en
//!   listing/interp/backend sin productor) por fin se generan.
//!
//! Frentes:
//! A. Semántica rows/cols: cota genérica, dim literal, cols de 1×C.
//! B. std.stat v4: sin n — media/varianza flotantes y media_exacta.
//! C. IR y C: `rows(v0)` en el listing; C fusionado compila y corre.
//! D. Regresión: corpus completo + consumidores previos.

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

fn check_src_ok(src: &str) {
    let m = parse_module(src).expect("parse");
    let out = check::check_module(&m);
    assert!(
        out.ok,
        "{:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
}

// ─── A. Semántica rows/cols ─────────────────────────────────────────────────

fn cc_disponible() -> bool {
    std::process::Command::new("cc")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn m11_rows_con_cota_generica() {
    // C ∈ 1..64 → rows(v) ∈ [1,64]: intervalo demostrado que 'div consume.
    check_src_ok(
        "module p;\nunit s;\nexport function media<C : Dim in 1..64>(v : Matrix<C, 1, Approx64[s]>) -> Approx64[s] is\nbegin\n    return sum(v) / approx(rows(v));\nend media;\n",
    );
}

#[test]
fn m11_divisor_por_cota_sin_checked() {
    // 'div con divisor rows(v): 0 ∉ [1,8] demostrado por la cota —
    // sin checked. El retorno honesto Decimal<13,6> (C=1 → suma completa).
    check_src_ok(
        "module p;\nunit s;\nexport function media_exacta<C : Dim in 1..8>(v : Matrix<C, 1, Decimal<12, 6>[s]>) -> Decimal<13, 6>[s] is\nbegin\n    return sum(v)'div(rows(v), 6, half_even);\nend media_exacta;\n",
    );
}

#[test]
fn m11_rows_y_cols_de_dim_literal() {
    // Matrix<4,1> → rows ∈ [4,4]; 1×4 → cols ∈ [4,4]: valores EXACTOS.
    check_src_ok(
        "module p;\nunit s;\nexport function cuatro(v : Matrix<4, 1, Approx64[s]>) -> Decimal<3, 0> is\nbegin\n    return rows(v);\nend cuatro;\nexport function cuantas(v : Matrix<1, 4, Approx64[s]>) -> Decimal<3, 0> is\nbegin\n    return cols(v);\nend cuantas;\n",
    );
}

#[test]
fn m11_rows_sobre_vector_no_matriz_es_error() {
    let m = parse_module(
        "module p;\nexport function mal(x : Approx64) -> Decimal<3, 0> is\nbegin\n    return rows(x);\nend mal;\n",
    )
    .expect("parse");
    let out = check::check_module(&m);
    assert!(!out.ok, "rows sobre un escalar debe fallar");
    let rendered: Vec<String> = out.diags.iter().map(|d| d.render()).collect();
    assert!(rendered.iter().any(|r| r.contains("exige una matriz")), "{}", rendered.join("\n"));
}

// ─── B. std.stat v4: la ROM sin conteo explícito ────────────────────────────

#[test]
fn m11_std_stat_v4_sin_parametro_n() {
    assert!(
        stdlib::STAT.contains("media<C : Dim in 1..64>(\n    v : Matrix<C, 1, Approx64[*]>\n)"),
        "media ya no lleva n: {:?}",
        stdlib::STAT
    );
    assert!(stdlib::STAT.contains("approx(rows(v))"), "el conteo atraviesa approx (R4)");
    assert!(stdlib::STAT.contains("sum(v)'div(rows(v), 6, half_even)"), "el divisor exacto es rows(v)");
    assert!(!stdlib::STAT.contains("Conteo"), "el tipo Conteo desapareció con el parámetro");
    // Verifica y baja sola.
    let module = parse_module(stdlib::STAT).expect("parse std.stat");
    let out = check::check_module(&module);
    assert!(
        out.ok,
        "{:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
}

#[test]
fn m11_media_y_varianza_sin_n() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let v = Val::mat(4, 1, vec![Val::Real64(1.0), Val::Real64(2.0), Val::Real64(3.0), Val::Real64(4.0)]);
    let r = interp::Interp::run_entry(&ir, "media_muestras", &[v.clone()]).unwrap();
    assert_eq!(r.show(), "2.5");
    let r = interp::Interp::run_entry(&ir, "dispersion", &[v]).unwrap();
    assert_eq!(r.show(), "1.25");
}

#[test]
fn m11_media_exacta_sin_n() {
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
fn m11_comodin_y_rows_juntos() {
    // M10 + M11 combinados: [*] ligada a [m] y conteo rows(v).
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let v = Val::mat(3, 1, vec![Val::Real64(10.0), Val::Real64(20.0), Val::Real64(30.0)]);
    let r = interp::Interp::run_entry(&ir, "media_metros", &[v]).unwrap();
    assert_eq!(r.show(), "20");
    let v = Val::mat(3, 1, vec![Val::Real64(1.0), Val::Real64(2.0), Val::Real64(3.0)]);
    let r = interp::Interp::run_entry(&ir, "dispersion_metros", &[v]).unwrap();
    assert_eq!(r.show(), "0.666666666666667");
}

// ─── C. IR y backend C ──────────────────────────────────────────────────────

#[test]
fn m11_listing_muestra_rows() {
    // Los ops muertos RowsOf/ColsOf (desde M2) por fin se generan.
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let l = abada_checker::ir::listing(&ir);
    assert!(l.contains("rows("), "el listing debe materializar la dim: {}", l);
}

#[test]
fn m11_c_fusionado_compila_enlaza_y_corre() {
    if !cc_disponible() {
        eprintln!("cc no disponible: m11_c_fusionado_compila_enlaza_y_corre omitida (el corpus oráculo ya verificó la semántica)");
        return;
    }
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let c = backend_c::emit_module(&ir);
    let dir = std::env::temp_dir().join(format!("aba_m11_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let cpath = dir.join("stdcliente.c");
    let hpath = dir.join("stdcliente.h");
    let mpath = dir.join("main.c");
    let bpath = dir.join("prog");
    std::fs::write(&cpath, &c).expect("escribir C");
    std::fs::write(&hpath, backend_c::emit_header(&ir).expect("header")).expect("escribir H");
    // media_muestras YA no lleva n: (datos, filas, cols) → double.
    std::fs::write(
        &mpath,
        "#include <stdio.h>\n\
         #include \"stdcliente.h\"\n\
         int main(void) {\n\
             static double datos[4] = {1.0, 2.0, 3.0, 4.0};\n\
             double m = abada_stdcliente_media_muestras(datos, 4, 1);\n\
             printf(\"%g\\n\", m);\n\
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
        "el C sin n debe compilar y enlazar: {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = std::process::Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success());
    assert_eq!(String::from_utf8_lossy(&run.stdout).trim(), "2.5");
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── D. Regresión ───────────────────────────────────────────────────────────

#[test]
fn m11_corpus_completo_sigue_verde() {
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
