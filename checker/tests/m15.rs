//! Batería M15: iteración honesta — `while` con presupuesto de terminación
//! y asignación a elementos `M[i, j] := x`.
//!
//! La brecha que separaba "verificador" de "herramienta" se destranca:
//!
//! * `while cond loop … end loop`: la terminación es una OBLIGACIÓN
//!   registrada en el manifiesto (R7, kind "terminación") con presupuesto
//!   MAX_ITER = 1_000_000; el runtime emite E0710 si el contador la
//!   incumple. La cabecera se verifica desde el PEOR CASO (rango declarado
//!   de los `var` mutables): sin conteo demostrable no hay estrechamiento
//!   post-bucle — los acumuladores que crecen exigen `assume` (y el
//!   manifiesto lo dice). IR: φ del contador + φ de acumuladores +
//!   `Assert` en la cabecera (espejo del lower de `for`).
//! * `M[i, j] := x`: escritura EN SITIO sobre matriz `var` con
//!   almacenamiento LOCAL (inicializada con literal de matriz — asignar
//!   un parámetro u otra matriz COMPARE memoria en C, flag `local_buf`).
//!   Índices con las mismas reglas que la lectura (literal acotado /
//!   variable de bucle); valor asignable al ELEMENTO; límites en runtime
//!   (E0403, espejo de Index); C con cast del buffer local.
//! * Limitaciones documentadas: índices dinámicos `lit ± var-bucle` en
//!   escritura quedan para M16; escritura a matriz flotante → v0.5;
//!   `var M2 := M1` comparte memoria (copia elemental obligatoria).
//!
//! Frentes:
//! A. While: suma honesta, presupuesto E0710, obligación en el manifiesto,
//!    condición no-Boolean.
//! B. SetIndex: reversa (swap), rechazos (let, alias, escala, E0403).
//! C. IR y C: listing con φ/assert/`:=`, e2e gcc (suma + reversa).
//! D. Regresión: corpus completo.

use abada_checker::app::check;
use abada_checker::app::link;
use abada_checker::ir::backend_c;
use abada_checker::ir::interp::{self, Val};
use abada_checker::ir::lower::lower_module;
use abada_checker::syntax::parse_module;

const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");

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

const SONDA: &str = "\
module m15;

export function suma() -> Decimal<6, 0> is
begin
    var acc : Decimal<6, 0> = 0;
    var k : Decimal<4, 0> = 0;
    while k < 10.0 loop
        acc := assume(acc + 1);
        k := assume(k + 1);
    end loop;
    return acc;
end suma;

export function infinito() -> Decimal<2, 0> is
begin
    var k : Decimal<4, 0> = 0;
    while true loop
        k := assume(k + 1);
    end loop;
    return 0;
end infinito;

export function reversa(v : Matrix<4, 1, Decimal<6, 2>>) -> Matrix<4, 1, Decimal<6, 2>> is
begin
    var v2 : Matrix<4, 1, Decimal<6, 2>> = [v[1, 1]; v[2, 1]; v[3, 1]; v[4, 1]];
    var t : Decimal<6, 2> = 0.00;
    t := v2[1, 1];
    v2[1, 1] := v2[4, 1];
    v2[4, 1] := t;
    t := v2[2, 1];
    v2[2, 1] := v2[3, 1];
    v2[3, 1] := t;
    return v2;
end reversa;
";

// ─── A. While honesto ───────────────────────────────────────────────────────

fn cc_disponible() -> bool {
    std::process::Command::new("cc")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn m15_while_suma_honesta() {
    let ir = ir_of(SONDA);
    let r = interp::Interp::run_entry(&ir, "suma", &[]).unwrap();
    assert_eq!(r.show(), "10");
}

#[test]
fn m15_while_presupuesto_e0710() {
    // `while true` consume el presupuesto: el Assert de la cabecera corta
    // con E0710 en la iteración 1_000_001 (nada itera para siempre).
    let ir = ir_of(SONDA);
    let err = interp::Interp::run_entry(&ir, "infinito", &[]).expect_err("el presupuesto debe cortar");
    assert_eq!(err.code, "E0710", "{}", err.msg);
}

#[test]
fn m15_while_obligacion_terminacion_en_manifiesto() {
    let m = parse_module(SONDA).expect("parse");
    let out = check::check_project(&m, &[], false);
    assert!(out.ok);
    let term = out.assumes.iter().filter(|a| a.kind == "terminación").count();
    assert!(term >= 2, "cada `while` registra su obligación: {:?}", out.assumes);
}

#[test]
fn m15_while_cond_no_bool_e9990() {
    let e = render_errores(
        "module m;\nfunction f() -> Decimal<2, 0> is\nbegin\n    var k : Decimal<4, 0> = 0;\n    while k + 1.0 loop\n        k := assume(k + 1);\n    end loop;\n    return 0;\nend f;\n",
    );
    assert!(e.contains("E9990"), "{}", e);
    assert!(e.contains("debe ser Boolean"), "{}", e);
}

#[test]
fn m15_while_peor_caso_exige_wrap() {
    // Sin `assume`, el peor caso (acc al tope del rango declarado + 1)
    // NO cabe: E0501 fuerza el envoltorio explícito — R7 en acción.
    let e = render_errores(
        "module m;\nfunction f() -> Decimal<6, 0> is\nbegin\n    var acc : Decimal<6, 0> = 0;\n    var k : Decimal<4, 0> = 0;\n    while k < 10.0 loop\n        acc := acc + 1;\n        k := assume(k + 1);\n    end loop;\n    return acc;\nend f;\n",
    );
    assert!(e.contains("E0501"), "{}", e);
}

// ─── B. Escritura a elemento ────────────────────────────────────────────────

#[test]
fn m15_reversa_con_swap() {
    let ir = ir_of(SONDA);
    let v = Val::mat(4, 1, vec![Val::dec(100, 2), Val::dec(200, 2), Val::dec(300, 2), Val::dec(400, 2)]);
    let r = interp::Interp::run_entry(&ir, "reversa", &[v]).unwrap();
    assert_eq!(r.show(), "[4.00; 3.00; 2.00; 1.00]");
}

#[test]
fn m15_setindex_sobre_let_e9990() {
    let e = render_errores(
        "module m;\nfunction f() -> Decimal<3, 2> is\nbegin\n    let M = [1.00; 2.00];\n    M[1, 1] := 5.00;\n    return M[1, 1];\nend f;\n",
    );
    assert!(e.contains("E9990"), "{}", e);
    assert!(e.contains("solo `var`"), "{}", e);
}

#[test]
fn m15_setindex_sobre_param_e9990() {
    // M16: `var v2 := v` COPIA (semántica de valor) y la copia SÍ es
    // escribible; lo que sigue prohibido es escribir sobre el PARÁMETRO
    // directamente (const en el ABI C).
    let e = render_errores(
        "module m;\nfunction f(v : Matrix<2, 1, Decimal<6, 2>>) -> Decimal<6, 2> is\nbegin\n    v[1, 1] := 5.00;\n    return v[1, 1];\nend f;\n",
    );
    assert!(e.contains("E9990"), "{}", e);
    assert!(e.contains("no es `var`"), "{}", e);
}

#[test]
fn m15_setindex_escala_del_elemento_e0203() {
    // El valor debe ser asignable al ELEMENTO: escala 3 → escala 2 exige 'round.
    let e = render_errores(
        "module m;\nfunction f() -> Decimal<3, 2> is\nbegin\n    var M : Matrix<2, 1, Decimal<3, 2>> = [1.00; 2.00];\n    M[1, 1] := 1.005;\n    return M[1, 1];\nend f;\n",
    );
    assert!(e.contains("E0203"), "{}", e);
}

#[test]
fn m15_setindex_indice_fuera_e0403() {
    // Índice literal fuera del rango de la dim: el checker lo rechaza
    // ANTES de bajar (mismas reglas que la lectura).
    let e = render_errores(
        "module m;\nfunction f() -> Decimal<3, 2> is\nbegin\n    var M : Matrix<2, 1, Decimal<3, 2>> = [1.00; 2.00];\n    M[5, 1] := 1.00;\n    return M[1, 1];\nend f;\n",
    );
    assert!(e.contains("E0403"), "{}", e);
}

// ─── C. IR y C ──────────────────────────────────────────────────────────────

#[test]
fn m15_listing_muestra_while_y_setindex() {
    let ir = ir_of(SONDA);
    let l = abada_checker::ir::listing(&ir);
    // while: φ del contador + Assert + rama condicional.
    assert!(l.contains("φ"), "phis del while en listing: {}", l);
    assert!(l.contains("assert"), "presupuesto en listing: {}", l);
    // SetIndex: escritura con el operador de asignación.
    assert!(l.contains("] :="), "SetIndex en listing: {}", l);
}

#[test]
fn m15_e2e_gcc_while_y_setindex() {
    if !cc_disponible() {
        eprintln!("cc no disponible: m15_e2e_gcc_while_y_setindex omitida (el corpus oráculo ya verificó la semántica)");
        return;
    }
    let ir = ir_of(SONDA);
    let dir = std::env::temp_dir().join(format!("aba_m15_e2e_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("m15.c"), backend_c::emit_module(&ir)).expect("c");
    std::fs::write(dir.join("m15.h"), backend_c::emit_header(&ir).expect("header")).expect("h");
    std::fs::write(
        dir.join("driver.c"),
        "#include <stdio.h>\n\
         #include \"m15.h\"\n\
         int main(void) {\n\
             printf(\"suma=%lld\\n\", (long long)abada_m15_suma());\n\
             static const aba_i128 dv[4] = {100, 200, 300, 400};\n\
             aba_i128 out[4];\n\
             abada_m15_reversa(dv, 4, 1, out);\n\
             printf(\"rev=%lld %lld %lld %lld\\n\", (long long)out[0], (long long)out[1], (long long)out[2], (long long)out[3]);\n\
             return 0;\n\
         }\n",
    )
    .expect("driver");
    let bin = dir.join("m15");
    let comp = std::process::Command::new("cc")
        .arg(dir.join("m15.c"))
        .arg(dir.join("driver.c"))
        .arg("-I")
        .arg(&dir)
        .arg("-o")
        .arg(&bin)
        .output()
        .expect("invocar cc");
    assert!(
        comp.status.success(),
        "el C con while/SetIndex debe compilar y enlazar: {}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let run = std::process::Command::new(&bin).output().expect("correr");
    assert_eq!(
        String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n"),
        "suma=10\nrev=400 300 200 100\n"
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── D. Regresión ───────────────────────────────────────────────────────────

#[test]
fn m15_corpus_completo_sigue_verde() {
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
