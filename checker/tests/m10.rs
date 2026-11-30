//! Batería M10: parámetros `[*]` transparentes a unidades (solo Approx).
//!
//! La limitación documentada dos veces en M9 ("unidades CONCRETAS [s] en
//! las firmas de la stdlib; params `[*]` = candidato M10") se levanta:
//!
//! * `Approx64[*]` declara un parámetro TRANSPARENTE A UNIDADES: el
//!   comodín `*` viaja simbólico en el `UnitVector` (pseudo-unidad `*`)
//!   y la unidad CONCRETA del argumento lo liga en cada llamada — el
//!   retorno hereda la ligadura y sus potencias (`[*^2]` → `u^2`).
//! * El CUERPO de la función se verifica SIMBÓLICAMENTE con la álgebra
//!   existente: `[*]/[] = [*]`, `[*]·[*] = [*^2]` (exponentes sobre el
//!   pseudo-unit), `[*^2] − [*^2] = [*^2]`.
//! * Unidades mezcladas siguen E0301: ligar `*`→m y declarar retorno
//!   [s] es "m ≠ s".
//! * Alcance M10: solo universo Approx (Decimal con unidad implica
//!   escala y ABI — candidato v0.5); `media_exacta` sigue monomórfica.
//!
//! Frentes:
//! A. Parser/álgebra: `[*]` y `[*^2]` en tipos, cuerpo simbólico.
//! B. Ligadura e instanciación: [s] y [m] por la MISMA ROM; mezcla E0301.
//! C. std.stat v3: verificación standalone + ejecución cross-module.
//! D. IR calificado + C fusionado (unidades borradas: sin cambios ABI).
//! E. Regresión del corpus.


use abaco_checker::app::check;
use abaco_checker::app::env::Env;
use abaco_checker::app::link;
use abaco_checker::app::stdlib;
use abaco_checker::ir::interp::{self, Val};
use abaco_checker::ir::link as ir_link;
use abaco_checker::ir::lower::lower_module;
use abaco_checker::syntax::parse_module;

const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");

fn load_project(path: &str) -> Result<abaco_checker::ir::IrModule, String> {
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

// ─── A. Parser y álgebra simbólica ──────────────────────────────────────────

#[test]
fn m10_wildcard_se_parsea() {
    let m = parse_module(
        "module p;\nunit s;\nfunction f(v : Matrix<2, 1, Approx64[*]>) -> Approx64[*] is begin return v[1, 1]; end f;\n",
    )
    .expect("parse de [*]");
    let _ = m;
    let m2 = parse_module(
        "module p2;\nunit s;\nfunction g(v : Matrix<2, 1, Approx64[*^2]>) -> Approx64[*^2] is begin return v[1, 1]; end g;\n",
    )
    .expect("parse de [*^2]");
    let _ = m2;
}

#[test]
fn m10_cuerpo_simbolico_verifica() {
    // [*]/[] = [*] y [*]·[*] = [*^2] por el álgebra existente (exponentes
    // sobre el pseudo-unit `*`), SIN ligadura.
    let m = parse_module(
        "module p;\nunit s;\nfunction media<C : Dim in 1..64>(v : Matrix<C, 1, Approx64[*]>, n : Approx64) -> Approx64[*] is\nbegin\n    return sum(v) / n;\nend media;\nfunction varianza<C : Dim in 1..64>(v : Matrix<C, 1, Approx64[*]>, n : Approx64) -> Approx64[*^2] is\nbegin\n    let m = sum(v) / n;\n    let q = v'transpose * v;\n    return q[1, 1] / n - m * m;\nend varianza;\n",
    )
    .expect("parse");
    let out = check::check_module(&m);
    assert!(
        out.ok,
        "{:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
}

// ─── B. Ligadura e instanciación ────────────────────────────────────────────

#[test]
fn m10_misma_funcion_dos_unidades() {
    // El consumidor declara [s] y [m] — ambos por la MISMA función `[*]`.
    let src = "module dos;\nunit s;\nunit m;\nfunction media<C : Dim in 1..64>(v : Matrix<C, 1, Approx64[*]>, n : Approx64) -> Approx64[*] is\nbegin\n    return sum(v) / n;\nend media;\nexport function usa_s(v : Matrix<4, 1, Approx64[s]>, n : Approx64) -> Approx64[s] is\nbegin\n    return media(v, n);\nend usa_s;\nexport function usa_m(v : Matrix<4, 1, Approx64[m]>, n : Approx64) -> Approx64[m] is\nbegin\n    return media(v, n);\nend usa_m;\n";
    let m = parse_module(src).expect("parse");
    let out = check::check_module(&m);
    assert!(
        out.ok,
        "{:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
}

#[test]
fn m10_retorno_cuadrado_se_instancia() {
    // varianza ligada a [m]: retorno [*^2] → [m^2] — la POTENCIA viaja.
    let src = "module cuad;\nunit m;\nfunction varianza<C : Dim in 1..64>(v : Matrix<C, 1, Approx64[*]>, n : Approx64) -> Approx64[*^2] is\nbegin\n    let mu = sum(v) / n;\n    let q = v'transpose * v;\n    return q[1, 1] / n - mu * mu;\nend varianza;\nexport function usa(v : Matrix<3, 1, Approx64[m]>, n : Approx64) -> Approx64[m^2] is\nbegin\n    return varianza(v, n);\nend usa;\n";
    let m = parse_module(src).expect("parse");
    let out = check::check_module(&m);
    assert!(
        out.ok,
        "{:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
}

#[test]
fn m10_mejcla_de_unidades_sigue_e0301() {
    // Ligar *→m y declarar retorno [s]: la instanciación NO oculta la
    // mezcla — "m ≠ s" con la firma YA instanciada.
    let src = "module mal;\nunit s;\nunit m;\nfunction media<C : Dim in 1..64>(v : Matrix<C, 1, Approx64[*]>, n : Approx64) -> Approx64[*] is\nbegin\n    return sum(v) / n;\nend media;\nexport function mal(v : Matrix<3, 1, Approx64[m]>, n : Approx64) -> Approx64[s] is\nbegin\n    return media(v, n);\nend mal;\n";
    let m = parse_module(src).expect("parse");
    let out = check::check_module(&m);
    assert!(!out.ok, "la mezcla [m]→[s] debe ser rechazada");
    let rendered: Vec<String> = out.diags.iter().map(|d| d.render()).collect();
    assert!(rendered.iter().any(|r| r.contains("E0301")), "{}", rendered.join("\n"));
    assert!(rendered.iter().any(|r| r.contains("m ≠ s")), "{}", rendered.join("\n"));
}

// ─── C. std.stat v3 ─────────────────────────────────────────────────────────

#[test]
fn m10_std_stat_v3_verifica() {
    let module = parse_module(stdlib::STAT).expect("parse std.stat");
    let out = check::check_module(&module);
    assert!(
        out.ok,
        "{:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
    assert!(stdlib::STAT.contains("Approx64[*]"), "media debe ser [*]");
    assert!(stdlib::STAT.contains("Approx64[*^2]"), "varianza debe ser [*^2]");
    assert!(
        stdlib::STAT.contains("media_exacta<C : Dim in 1..8>"),
        "media_exacta sigue genérica pero monomórfica [s]"
    );
}

#[test]
fn m10_media_s_y_m_ejecutan() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    // [s]: media de [1,2,3,4] → 2.5 (el conteo es rows(v), M11).
    let v = Val::mat(4, 1, vec![Val::Real64(1.0), Val::Real64(2.0), Val::Real64(3.0), Val::Real64(4.0)]);
    let r = interp::Interp::run_entry(&ir, "media_muestras", &[v]).unwrap();
    assert_eq!(r.show(), "2.5");
    // [m]: media de [10,20,30] → 20 — la MISMA ROM, otra unidad.
    let v = Val::mat(3, 1, vec![Val::Real64(10.0), Val::Real64(20.0), Val::Real64(30.0)]);
    let r = interp::Interp::run_entry(&ir, "media_metros", &[v]).unwrap();
    assert_eq!(r.show(), "20");
    // Varianza [m²] de [1,2,3]: E[x²]=14/3 − m²=4 → 0.666…67.
    let v = Val::mat(3, 1, vec![Val::Real64(1.0), Val::Real64(2.0), Val::Real64(3.0)]);
    let r = interp::Interp::run_entry(&ir, "dispersion_metros", &[v]).unwrap();
    assert_eq!(r.show(), "0.666666666666667");
}

#[test]
fn m10_consumidores_previos_sigue_verde() {
    // La firma [*] NO rompió a los consumidores [s] existentes (M9);
    // el conteo ya es rows(v) (M11).
    let v = Val::mat(4, 1, vec![Val::Real64(1.0), Val::Real64(2.0), Val::Real64(3.0), Val::Real64(4.0)]);
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let r = interp::Interp::run_entry(&ir, "dispersion", &[v]).unwrap();
    assert_eq!(r.show(), "1.25");
}

// ─── D. IR calificado (unidades borradas) ───────────────────────────────────

#[test]
fn m10_ir_borra_unidades_y_califica() {
    // La IR no sabe de unidades — las demostró el checker: media_metros
    // y media_muestras llaman a la MISMA std.stat.media calificada.
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    for (f, callee) in [
        ("media_muestras", "std.stat.media"),
        ("media_metros", "std.stat.media"),
        ("dispersion_metros", "std.stat.varianza"),
    ] {
        let f = ir.find(f).unwrap_or_else(|| panic!("{} en el IR", f));
        let llama = f
            .blocks
            .iter()
            .flat_map(|b| b.ins.iter())
            .any(|i| matches!(i, abaco_checker::ir::Ins::Call { func, .. } if func == callee));
        assert!(llama, "{} debe llamar a {}", f.name, callee);
    }
}

// ─── E. Regresión del corpus ────────────────────────────────────────────────

#[test]
fn m10_corpus_completo_sigue_verde() {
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
