//! Batería M13: atributo `x'mod(m)` — módulo Ada exacto (O-4).
//!
//! El punto abierto O-4 de RFC-0003 ("postergado a v0.1.1, con posible
//! forma `x'mod`") se cierra con la semántica ADA: r = x − m·⌊x/m⌋, el
//! signo SIEMPRE lo pone el divisor, `|r| < |m|`, EXACTO sobre el
//! dominio entero común (sin redondeo ni modo — el módulo no lo necesita).
//!
//! * Precondición R3 demostrada: `0 ∉ intervalo(m)` (E0601, misma norma
//!   que `'div`; dentro de `checked` el intervalo es conservador).
//! * Escala resultado = máx(F_x, F_m): alineación por padding exacto.
//! * Intervalo resultado sound por forma: m > 0 → `[0, hi_m]`; m < 0 →
//!   `[lo_m, 0]` — el residuo puede ser 0 (honesto: se puede usar como
//!   divisor, y entonces E0601 dispara como debe).
//! * Unidades: x y m idénticas (E0301); el resultado las hereda.
//! * SOLO escalares Exact (matriz → E9990); Approx sin intervalos → fuera.
//! * IR: `Ins::Mod` (Kind::Dec) — puede abortar, NUNCA entra a la lista
//!   blanca del DCE. C: helper `aba_imod` (trunc + corrección de signo).
//!
//! OJO sintaxis: `-7'mod(3)` es `-(7'mod(3))` (unario < postfix, §5);
//! las identidades se escriben `(-7)'mod(3)`.
//!
//! Frentes:
//! A. Exactitud e identidades Ada (+ escala máxima alineada).
//! B. Rechazos: E0301 unidades, E0601 divisor cruza 0, checked conservador,
//!    matriz E9990, aridad E9990, residuo-como-divisor E0601.
//! C. IR y C: listing `'mod(`, helper `aba_imod`, e2e gcc.
//! D. Regresión: corpus completo.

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

/// Módulo independiente desde fuente: verifica (vía proyecto), baja y
/// devuelve el IR.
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

fn render_errores(src: &str) -> String {
    let m = parse_module(src).expect("el parse debe pasar para fallar después");
    let out = check::check_project(&m, &[], false);
    assert!(!out.ok, "la verificación debía fallar para: {}", src);
    out.diags.iter().map(|d| d.render()).collect::<Vec<_>>().join("\n")
}

const IDENTIDADES: &str = "\
module m13id;
export function pos() -> Decimal<2, 0> is
begin
    return (-7)'mod(3);
end pos;

export function nn() -> Decimal<2, 0> is
begin
    return (-7)'mod(-3);
end nn;

export function pn() -> Decimal<2, 0> is
begin
    return 7'mod(-3);
end pn;

export function pp() -> Decimal<2, 0> is
begin
    return 7'mod(3);
end pp;
";

// ─── A. Exactitud e identidades ─────────────────────────────────────────────

fn cc_disponible() -> bool {
    std::process::Command::new("cc")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn m13_residuo_exacto() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    // 1234.56 repartido en tramos de 100.00 → 12 tramos y residuo 34.56.
    let r = interp::Interp::run_entry(&ir, "residuo", &[Val::dec(123456, 2)]).unwrap();
    assert_eq!(r.show(), "34.56");
    // x < m ⇒ el residuo es x (identidad del módulo).
    let r = interp::Interp::run_entry(&ir, "residuo", &[Val::dec(3456, 2)]).unwrap();
    assert_eq!(r.show(), "34.56");
}

#[test]
fn m13_identidades_ada() {
    // El signo SIEMPRE lo pone el divisor (Ada mod): q = ⌊x/m⌋ con piso.
    let ir = ir_of(IDENTIDADES);
    let casos = [
        ("pos", "2"),   // (-7) mod 3   = 2  (q = -3)
        ("nn", "-1"),   // (-7) mod (-3) = -1 (q = 2)
        ("pn", "-2"),   // 7 mod (-3)   = -2 (q = -3)
        ("pp", "1"),    // 7 mod 3      = 1
    ];
    for (f, esperado) in casos {
        let r = interp::Interp::run_entry(&ir, f, &[]).unwrap();
        assert_eq!(r.show(), esperado, "{} falló", f);
    }
}

#[test]
fn m13_escala_maxima_alineada() {
    // F_resultado = máx(F_x, F_m): 100.05 (F=2) mod 0.5000 (F=4) → 0.0500.
    let ir = ir_of(
        "module m13s;\nexport function fino(x : Decimal<6, 2>) -> Decimal<6, 4> is\nbegin\n    return x'mod(0.5000);\nend fino;\n",
    );
    let r = interp::Interp::run_entry(&ir, "fino", &[Val::dec(10005, 2)]).unwrap();
    assert_eq!(r.show(), "0.0500");
    // 100.05 = 200 × 0.5000 + 0.0500 ✓ (q = ⌊200.1⌋ = 200).
}

// ─── B. Rechazos ────────────────────────────────────────────────────────────

#[test]
fn m13_unidades_difieren_e0301() {
    let e = render_errores(
        "module m13u;\nunit USD;\nunit EUR;\nfunction f(x : Decimal<12, 2>[USD], m : Decimal<3, 2>[EUR]) -> Decimal<12, 2>[USD] is\nbegin\n    return x'mod(m);\nend f;\n",
    );
    assert!(e.contains("E0301"), "{}", e);
    assert!(e.contains("no coinciden"), "{}", e);
}

#[test]
fn m13_divisor_cruza_cero_e0601() {
    // La cota `where -5 .. 5` NO demuestra 0 ∉ intervalo(m) → E0601.
    let e = render_errores(
        "module m13z;\ntype Tramo = Decimal<2, 0> where -5 .. 5;\nfunction f(x : Decimal<5, 2>, m : Tramo) -> Decimal<3, 2> is\nbegin\n    return x'mod(m);\nend f;\n",
    );
    assert!(e.contains("E0601"), "{}", e);
    assert!(e.contains("contiene al 0"), "{}", e);
}

#[test]
fn m13_checked_divisor_riesgo_conservador() {
    // Dentro de checked: Ok, con intervalo conservador [−5.00, 5.00] a la
    // escala común F=2 → D=3. La anotación R10 lo PRUEBA (si difiriera → E0205).
    let ir = ir_of(
        "module m13c;\ntype Tramo = Decimal<2, 0> where -5 .. 5;\nexport function g(x : Decimal<5, 2>, m : Tramo) -> Result<Decimal<3, 2>> is\nbegin\n    return checked(x'mod(m));\nend g;\n",
    );
    // Runtime con m = -3: (-0.05) mod (-3.00)... x=2.05: q=⌊2.05/−3⌋=−1 → r=−0.95.
    let r = interp::Interp::run_entry(
        &ir,
        "g",
        &[Val::dec(205, 2), Val::dec(-3, 0)],
    )
    .unwrap();
    // El valor viaja dentro del Result de checked (correcto: es la frontera).
    assert_eq!(r.show(), "Ok(-0.95)");
}

#[test]
fn m13_matriz_rechazada_e9990() {
    let e = render_errores(
        "module m13m;\nfunction f(v : Matrix<4, 1, Decimal<12, 2>>) -> Decimal<12, 2> is\nbegin\n    return v'mod(100.00);\nend f;\n",
    );
    assert!(e.contains("E9990"), "{}", e);
    assert!(e.contains("no soportado en M13"), "{}", e);
}

#[test]
fn m13_aridad_e9990() {
    let e = render_errores(
        "module m13a;\nfunction f(x : Decimal<5, 2>) -> Decimal<5, 2> is\nbegin\n    return x'mod(1.00, 2.00);\nend f;\n",
    );
    assert!(e.contains("E9990"), "{}", e);
    assert!(e.contains("exige 1 argumento"), "{}", e);
}

#[test]
fn m13_residuo_como_divisor_e0601() {
    // El intervalo del residuo [0, 100.00] CONTIENE al 0 (honesto): usarlo
    // como divisor de 'div exige demostración que no existe → E0601.
    let e = render_errores(
        "module m13d;\nfunction g(total : Decimal<12, 2>) -> Decimal<6, 2> is\nbegin\n    return 1000.00'div(total'mod(100.00), 2, half_even);\nend g;\n",
    );
    assert!(e.contains("E0601"), "{}", e);
    assert!(e.contains("contiene al 0"), "{}", e);
}

// ─── C. IR y C ──────────────────────────────────────────────────────────────

#[test]
fn m13_listing_muestra_mod() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let l = abada_checker::ir::listing(&ir);
    assert!(l.contains("'mod("), "el listing debe mostrar 'mod: {}", l);
}

#[test]
fn m13_c_emite_aba_imod() {
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let c = backend_c::emit_module(&ir);
    // Helper con corrección de signo (trunc → Ada mod) + su uso.
    assert!(c.contains("static aba_i128 aba_imod(aba_i128 x, aba_i128 m)"), "{}", c);
    assert!(c.contains("((r < 0) != (m < 0))"), "{}", c);
    assert!(c.contains("= aba_imod("), "{}", c);
}

#[test]
fn m13_e2e_gcc_residuo() {
    if !cc_disponible() {
        eprintln!("cc no disponible: m13_e2e_gcc_residuo omitida (el corpus oráculo ya verificó la semántica)");
        return;
    }
    let ir = load_project(&format!("{}/stdcliente.aba", EX)).expect("proyecto");
    let dir = std::env::temp_dir().join(format!("aba_m13_e2e_{}", std::process::id()));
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
             /* 1234.56 (mantisa 123456 a escala 2) mod 100.00 = 34.56 */\n\
             aba_i128 m = abada_stdcliente_residuo(123456);\n\
             printf(\"%lld.%02lld\\n\", (long long)(m / 100), (long long)(m % 100 < 0 ? -(m % 100) : m % 100));\n\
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
        "el C con 'mod debe compilar y enlazar: {}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let run = std::process::Command::new(&bin).output().expect("correr");
    assert_eq!(String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n"), "34.56\n");
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── D. Regresión ───────────────────────────────────────────────────────────

#[test]
fn m13_corpus_completo_sigue_verde() {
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
