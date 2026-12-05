//! Batería M12: `CStr` — cadenas de frontera para el ABI C (O-5).
//!
//! Último punto abierto de RFC-0003: el lenguaje necesita STRINGS para
//! que `aba_error_message` (y etiquetas de build) crucen la frontera C
//! sin que el anfitrión parseé nada. Decisiones de alcance:
//!
//! * SOLO literales inmutables: fuente `"…"` con escapes `\" \\ \n \t`.
//! * SOLO retorno (y `let`/`:=` locales): un parámetro `CStr` se rechaza
//!   con E9990 — el anfitrión aún no puede regalar memoria al módulo.
//! * El literal SOLO retorna/asigna a `CStr` (E0301 en otro destino) y
//!   ningún valor calculado puede volverse `CStr` (E0301).
//! * ABI: retorno `const char *`, el driver generado imprime con
//!   `fputs`, y cada módulo emite `abada_{modulo}_error_message(int)`
//!   — el catálogo canónico de E-codes (RFC-0002 Apéndice B) viaja en
//!   el C para que la frontera HABLE, calificado por módulo para que
//!   varios .aba enlazados juntos no colisionen.
//!
//! Frentes:
//! A. Léxico: escapes válidos, desconocidos, cadena sin cerrar.
//! B. Semántica: retorno ok, rechazos E9990/E0301, let y devolución.
//! C. IR y C: listing `-> cstr`, símbolo calificado, e2e gcc.
//! D. Regresión: dos módulos enlazados + corpus completo.

use abada_checker::app::check;
use abada_checker::app::env::Env;
use abada_checker::app::link;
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

/// Módulo independiente desde fuente: verifica (vía proyecto — los brazos
/// CStr viven en check_project/project_env), baja y devuelve el IR.
fn ir_of(src: &str) -> abada_checker::ir::IrModule {
    let m = parse_module(src).expect("parse");
    let out = check::check_project(&m, &[], false);
    assert!(
        out.ok,
        "el módulo debía verificar: {:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
    let env = check::project_env(&m, &[]).expect("entorno del proyecto");
    lower_module(&m, &env).expect("IR")
}

fn check_src_ok(src: &str) {
    let m = parse_module(src).expect("parse");
    let out = check::check_project(&m, &[], false);
    assert!(
        out.ok,
        "{:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
}

fn render_errores(src: &str) -> String {
    let m = parse_module(src).expect("el parse debe pasar para fallar después");
    let out = check::check_project(&m, &[], false);
    assert!(!out.ok, "la verificación debía fallar para: {}", src);
    out.diags.iter().map(|d| d.render()).collect::<Vec<_>>().join("\n")
}

// ─── A. Léxico ──────────────────────────────────────────────────────────────

fn cc_disponible() -> bool {
    std::process::Command::new("cc")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn m12_escapes_basicos_sobreviven_el_ir() {
    let ir = ir_of(
        "module m12a;\nexport function x() -> CStr is\nbegin\n    return \"a\\tb\\\"c\\\"\\n\";\nend x;\n",
    );
    let r = interp::Interp::run_entry(&ir, "x", &[]).unwrap();
    assert_eq!(r.show(), "a\tb\"c\"\n");
    // El C emitido escapa para el compilador de C.
    let c = backend_c::emit_module(&ir);
    assert!(c.contains("\\t") && c.contains("\\\""), "C sin escapes: {}", c);
}

#[test]
fn m12_escape_desconocido_rechazado() {
    let err = parse_module("module m;\nfunction f() -> CStr is begin return \"a\\qb\"; end f;\n")
        .err()
        .expect("el escape \\q debe rechazarse")
        .render();
    assert!(err.contains("escape desconocido"), "{}", err);
    assert!(err.contains("E0900"), "{}", err);
}

#[test]
fn m12_cadena_sin_cerrar_rechazada() {
    let err = parse_module("module m;\nfunction f() -> CStr is begin return \"sin cerrar; end f;\n")
        .err()
        .expect("la cadena sin cierre debe fallar")
        .render();
    assert!(err.contains("sin cerrar"), "{}", err);
}

// ─── B. Semántica CStr ──────────────────────────────────────────────────────

#[test]
fn m12_retorno_cstr_interp() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let r = interp::Interp::run_entry(&ir, "etiqueta", &[]).unwrap();
    assert_eq!(r.show(), "stdcliente v0.4 (ROM: money+stat+si)");
}

#[test]
fn m12_param_cstr_aceptado_passthrough() {
    // M49: el parámetro CStr es PASSTHROUGH de frontera — la cadena entra y
    // sale EXACTA (one check at the border); el checker no ve el contenido.
    let m = parse_module(
        "module m;\nfunction f(s : CStr) -> CStr is\nbegin\n    return s;\nend f;\n",
    )
    .expect("parse");
    let r = check::project_env(&m, &[]);
    assert!(r.is_ok(), "el parámetro CStr es passthrough de frontera: {:?}", r.map(|_| ()));
}

#[test]
fn m12_literal_retorna_solo_a_cstr() {
    let e = render_errores("module m;\nfunction f() -> Decimal<12, 2> is\nbegin\n    return \"hola\";\nend f;\n");
    assert!(e.contains("E0301"), "{}", e);
    assert!(e.contains("solo retorna a CStr"), "{}", e);
}

#[test]
fn m12_literal_asigna_solo_a_cstr() {
    let e = render_errores(
        "module m;\nfunction f() -> Decimal<12, 2> is\nbegin\n    let x : Decimal<12, 2> = \"hola\";\n    return x;\nend f;\n",
    );
    assert!(e.contains("E0301"), "{}", e);
    assert!(e.contains("solo asigna a CStr"), "{}", e);
}

#[test]
fn m12_valor_calculado_jamas_es_cstr() {
    // Un Decimal calculado NO puede volverse CStr (el literal es la única fuente).
    let e = render_errores(
        "module m;\nfunction f(n : Decimal<12, 2>) -> CStr is\nbegin\n    let s : CStr = n;\n    return s;\nend f;\n",
    );
    assert!(e.contains("E0301"), "{}", e);
    assert!(e.contains("no puede volverse CStr"), "{}", e);
}

#[test]
fn m12_let_y_despues_devolucion() {
    check_src_ok(
        "module m;\nexport function saludo(n : Decimal<12, 2>) -> CStr is\nbegin\n    let plantilla : CStr = \"hola %d\";\n    let copia = plantilla;\n    return copia;\nend saludo;\n",
    );
    let ir = ir_of(
        "module m;\nexport function saludo(n : Decimal<12, 2>) -> CStr is\nbegin\n    let plantilla : CStr = \"hola\tmundo\";\n    let copia = plantilla;\n    return copia;\nend saludo;\n",
    );
    let r = interp::Interp::run_entry(&ir, "saludo", &[Val::dec(1, 0)]).unwrap();
    assert_eq!(r.show(), "hola\tmundo");
}

// ─── C. IR y C ──────────────────────────────────────────────────────────────

#[test]
fn m12_listing_muestra_cstr() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let l = abada_checker::ir::listing(&ir);
    assert!(l.contains("fn etiqueta() -> cstr"), "ret CStr en listing: {}", l);
    assert!(
        l.contains("stdcliente v0.4 (ROM: money+stat+si)"),
        "el literal viaja al IR: {}",
        l
    );
}

#[test]
fn m12_c_emite_error_message_calificado() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let c = backend_c::emit_module(&ir);
    let h = backend_c::emit_header(&ir).expect("header");
    // El catálogo vive en el .c y se declara en el .h, calificado por módulo.
    assert!(
        c.contains("const char *abada_stdcliente_error_message(int err)"),
        "definición calificada: {}",
        c
    );
    assert!(
        h.contains("const char *abada_stdcliente_error_message(int err);"),
        "declaración en el header: {}",
        h
    );
    // El catálogo habla títulos canónicos del Apéndice B.
    assert!(c.contains("case 501:"), "{}", c);
    assert!(c.contains("intervalo fuera del rango del destino"), "{}", c);
    assert!(c.contains("error desconocido"), "{}", c);
    // El retorno CStr es un puntero a char constante (espaciado flexible).
    let plano: String = c.chars().filter(|ch| *ch != ' ').collect();
    assert!(
        plano.contains("constchar*abada_stdcliente_etiqueta"),
        "retorno const char *: {}",
        c
    );
}

#[test]
fn m12_e2e_dos_modulos_sin_colision() {
    if !cc_disponible() {
        eprintln!("cc no disponible: m12_e2e_dos_modulos_sin_colision omitida (el corpus oráculo ya verificó la semántica)");
        return;
    }
    // La regresión que motivó el nombre calificado: dos .c con catálogo
    // propio enlazados juntos NO deben chocar en el símbolo.
    let a = ir_of(
        "module moda;\nexport function saludo() -> CStr is\nbegin\n    return \"hola moda\";\nend saludo;\n",
    );
    let b = ir_of(
        "module modb;\nexport function eco() -> CStr is\nbegin\n    return \"eco modb\";\nend eco;\n",
    );
    let dir = std::env::temp_dir().join(format!("aba_m12_2mod_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    for (name, ir) in [("moda", &a), ("modb", &b)] {
        std::fs::write(dir.join(format!("{}.c", name)), backend_c::emit_module(ir)).expect("c");
        std::fs::write(
            dir.join(format!("{}.h", name)),
            backend_c::emit_header(ir).expect("header"),
        )
        .expect("h");
    }
    std::fs::write(
        dir.join("driver.c"),
        "#include <stdio.h>\n\
         #include \"moda.h\"\n\
         #include \"modb.h\"\n\
         int main(void) {\n\
             printf(\"%s\\n%s\\n\", abada_moda_saludo(), abada_modb_eco());\n\
             printf(\"%s\\n\", abada_moda_error_message(301));\n\
             return 0;\n\
         }\n",
    )
    .expect("driver");
    let bin = dir.join("dos");
    let comp = std::process::Command::new("cc")
        .arg(dir.join("moda.c"))
        .arg(dir.join("modb.c"))
        .arg(dir.join("driver.c"))
        .arg("-I")
        .arg(&dir)
        .arg("-o")
        .arg(&bin)
        .output()
        .expect("invocar cc");
    assert!(
        comp.status.success(),
        "dos módulos con catálogo deben enlazar sin colisión: {}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let run = std::process::Command::new(&bin).output().expect("correr");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n"),
        "hola moda\neco modb\nunidades incompatibles\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m12_e2e_stdcliente_etiqueta_y_catalogo() {
    if !cc_disponible() {
        eprintln!("cc no disponible: m12_e2e_stdcliente_etiqueta_y_catalogo omitida (el corpus oráculo ya verificó la semántica)");
        return;
    }
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let dir = std::env::temp_dir().join(format!("aba_m12_e2e_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("stdcliente.c"), backend_c::emit_module(&ir)).expect("c");
    std::fs::write(
        dir.join("stdcliente.h"),
        backend_c::emit_header(&ir).expect("header"),
    )
    .expect("h");
    std::fs::write(
        dir.join("driver.c"),
        "#include <stdio.h>\n\
         #include \"stdcliente.h\"\n\
         int main(void) {\n\
             printf(\"%s\\n\", abada_stdcliente_etiqueta());\n\
             printf(\"E501 = %s\\n\", abada_stdcliente_error_message(501));\n\
             printf(\"??? = %s\\n\", abada_stdcliente_error_message(4242));\n\
             return 0;\n\
         }\n",
    )
    .expect("driver");
    let bin = dir.join("cli");
    let comp = std::process::Command::new("cc")
        .arg(dir.join("stdcliente.c"))
        .arg(dir.join("driver.c"))
        .arg("-I")
        .arg(&dir)
        .arg("-o")
        .arg(&bin)
        .output()
        .expect("invocar cc");
    assert!(
        comp.status.success(),
        "el C con CStr debe compilar y enlazar: {}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let run = std::process::Command::new(&bin).output().expect("correr");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n"),
        "stdcliente v0.4 (ROM: money+stat+si)\n\
         E501 = intervalo fuera del rango del destino\n\
         ??? = error desconocido\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── D. Regresión ───────────────────────────────────────────────────────────

#[test]
fn m12_corpus_completo_sigue_verde() {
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
            "{} debía seguir verificando: {:?}",
            c,
            out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
        );
    }
}
