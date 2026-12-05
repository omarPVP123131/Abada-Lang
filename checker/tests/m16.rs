//! Batería M16: `std.linalg` exacta — el `Result` alcanza a las MATRICES.
//!
//! La línea que cierra el hito:
//!
//! * `solve(A, b)` (ROM): Gauss-Jordan exacto sobre `Decimal` con cada
//!   `'div` envuelto en `checked(...)`. Una matriz SINGULAR produce
//!   `Err(E0601)` del `Result` — NUNCA un aborto del runtime: el
//!   llamador decide cómo recuperarse.
//! * El rango de cada `checked` es el del TIPO DECLARADO del destino
//!   (`checked_override`), no el del retorno de la función: `var f :
//!   Decimal<12, 8>` estrecha con SU escala aunque el retorno sea
//!   `Decimal<8, 4>`.
//! * φ-fusión en `if` para `var` ESCALARES y MATRICES (con bucles
//!   anidados dentro de la rama): el predecesor real del bloque de
//!   unión es la salida del bucle, no el bloque de entrada.
//! * ONE CHECK AT THE BORDER también al ENTRAR al intérprete: los
//!   argumentos `--exec` a escala 0 se alinean a la escala declarada
//!   del parámetro (un solo lugar, la frontera).
//! * ABI C: `Result<Matrix<…>>` = `aba_res f(…, aba_i128 *restrict out)`
//!   (payload por `out`, canal Err por el retorno); divisor-cero
//!   GUARDADO en C (`err = 601`, sin abort); firma sin params sin coma
//!   colgante; ROM fusionada con el cliente compila, enlaza y corre.
//!
//! Frentes:
//! A. Registro ROM + solve exacto + singular → Err + `?` cruzando módulos.
//! B. Interp: frontera de entrada, φ-if, copia por valor (semántica M16).
//! C. C: firma sin coma, div guardada, e2e gcc local y con la ROM fusionada.
//! D. Regresión del corpus de ejemplos.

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

fn dec(m: i128, s: u8) -> Val {
    Val::dec(m, s)
}

// ─── A. ROM std.linalg ───────────────────────────────────────────────────────

fn cc_disponible() -> bool {
    std::process::Command::new("cc")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn m16_rom_registrada_y_solve_exporta() {
    assert!(stdlib::lookup("std.linalg").is_some(), "std.linalg debe estar registrada");
    assert!(stdlib::names().contains(&"std.linalg"), "names() debe listarla");
    let ir = rom_ir(stdlib::LINALG);
    let solve = ir.find("solve").expect("std.linalg debe exportar solve");
    assert!(solve.export, "solve debe ser export");
}

#[test]
fn m16_solve_gauss_jordan_ok() {
    let ir = rom_ir(stdlib::LINALG);
    // A = [[2,1],[1,3]], b = [5,10] → x = [1,3] (mantisas a escala 6).
    let a = Val::mat(
        2,
        2,
        vec![dec(2000000, 6), dec(1000000, 6), dec(1000000, 6), dec(3000000, 6)],
    );
    let b = Val::mat(2, 1, vec![dec(5000000, 6), dec(10000000, 6)]);
    let r = interp::Interp::run_entry(&ir, "solve", &[a, b]).expect("sin abort");
    match r {
        Val::ResOk(v) => assert_eq!(v.show(), "[1.000000; 3.000000]", "{}", v.show()),
        other => panic!("esperaba Ok, vino {}", other.show()),
    }
}

#[test]
fn m16_solve_singular_es_err_no_abort() {
    let ir = rom_ir(stdlib::LINALG);
    // A = [[1,2],[2,4]] es singular: el pivote P[2,2] queda 0 → Err(E0601).
    let a = Val::mat(
        2,
        2,
        vec![dec(1000000, 6), dec(2000000, 6), dec(2000000, 6), dec(4000000, 6)],
    );
    let b = Val::mat(2, 1, vec![dec(3000000, 6), dec(6000000, 6)]);
    let r = interp::Interp::run_entry(&ir, "solve", &[a, b]).expect("sin abort");
    match r {
        Val::ResErr(c) => assert_eq!(c, "E0601", "el código del divisor-cero"),
        other => panic!("esperaba Err(E0601), vino {}", other.show()),
    }
}

#[test]
fn m16_frontera_alinea_entradas_a_escala_0() {
    let ir = rom_ir(stdlib::LINALG);
    // Los argumentos llegan a escala 0 (como el harness --exec): la
    // alineación de ENTRADA en la frontera del intérprete los sube a la
    // escala declarada del parámetro — un solo check, en la frontera.
    let a = Val::mat(2, 2, vec![dec(2, 0), dec(1, 0), dec(1, 0), dec(3, 0)]);
    let b = Val::mat(2, 1, vec![dec(5, 0), dec(10, 0)]);
    let r = interp::Interp::run_entry(&ir, "solve", &[a, b]).expect("sin abort");
    match r {
        Val::ResOk(v) => assert_eq!(v.show(), "[1.000000; 3.000000]", "{}", v.show()),
        other => panic!("esperaba Ok, vino {}", other.show()),
    }
}

#[test]
fn m16_propagate_cruza_modulos_con_la_rom() {
    // Cliente con `?` cruzando la llamada a la ROM: Ok y Err viajan.
    let dir = std::env::temp_dir().join(format!("aba_m16_rom_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let cliente = dir.join("lcliente.aba");
    std::fs::write(
        &cliente,
        "module lcliente;\n\
         \n\
         import std.linalg;\n\
         \n\
         export function sistema() -> Result<Matrix<2, 1, Decimal<12, 6>>> is\n\
         begin\n\
         \x20   var A : Matrix<2, 2, Decimal<12, 6>> = [2.000000, 1.000000; 1.000000, 3.000000];\n\
         \x20   var b : Matrix<2, 1, Decimal<12, 6>> = [5.000000; 10.000000];\n\
         \x20   return solve(A, b)?;\n\
         end sistema;\n\
         \n\
         export function singular() -> Result<Matrix<2, 1, Decimal<12, 6>>> is\n\
         begin\n\
         \x20   var A : Matrix<2, 2, Decimal<12, 6>> = [1.000000, 2.000000; 2.000000, 4.000000];\n\
         \x20   var b : Matrix<2, 1, Decimal<12, 6>> = [3.000000; 6.000000];\n\
         \x20   return solve(A, b)?;\n\
         end singular;\n\
         \n\
         -- Paso directo del Result (el llamador decide; case when Ok/Err: v0.5).\n\
         export function recupera() -> Result<Matrix<2, 1, Decimal<12, 6>>> is\n\
         begin\n\
         \x20   var A : Matrix<2, 2, Decimal<12, 6>> = [1.000000, 2.000000; 2.000000, 4.000000];\n\
         \x20   var b : Matrix<2, 1, Decimal<12, 6>> = [3.000000; 6.000000];\n\
         \x20   return solve(A, b);\n\
         end recupera;\n",
    )
    .expect("escribir cliente");
    let ir = load_project(cliente.to_str().expect("ruta")).expect("proyecto cliente+ROM");
    let r = interp::Interp::run_entry(&ir, "sistema", &[]).expect("sin abort");
    assert_eq!(r.show(), "Ok([1.000000; 3.000000])", "{}", r.show());
    let r = interp::Interp::run_entry(&ir, "singular", &[]).expect("sin abort");
    assert_eq!(r.show(), "Err(E0601)", "{}", r.show());
    let r = interp::Interp::run_entry(&ir, "recupera", &[]).expect("sin abort");
    assert_eq!(r.show(), "Err(E0601)", "el Result viaja intacto");
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── B. Interp: φ-if, override, copia por valor ─────────────────────────────

const GAUSS: &str = "\
module m16a;

-- Gauss-Jordan 2×2: `f` y los elementos se asignan DENTRO de `if` (φ),
-- con 'div en checked y rangos por TIPO DECLARADO (f: 12,8 ≠ retorno 8,4).
export function gj(A : Matrix<2, 2, Decimal<8, 4>>, b : Matrix<2, 1, Decimal<8, 4>>) -> Result<Matrix<2, 1, Decimal<8, 4>>> is
begin
    var P : Matrix<2, 2, Decimal<8, 4>> = A;
    var x : Matrix<2, 1, Decimal<8, 4>> = b;
    var f : Decimal<12, 8> = 0;
    for k in 1..2 loop
        for i in 1..2 loop
            if i /= k then
                f := checked(P[i, k]'div(P[k, k], 8, half_even))?;
                P[i, 1] := checked((P[i, 1] - f * P[k, 1])'round(4, half_even))?;
                P[i, 2] := checked((P[i, 2] - f * P[k, 2])'round(4, half_even))?;
                x[i, 1] := checked((x[i, 1] - f * x[k, 1])'round(4, half_even))?;
            end if;
        end loop;
    end loop;
    x[1, 1] := checked(x[1, 1]'div(P[1, 1], 4, half_even))?;
    x[2, 1] := checked(x[2, 1]'div(P[2, 2], 4, half_even))?;
    return checked(x);
end gj;

-- Matriz singular: P[2,2] queda 0 → Err(E0601), no abort.
export function singulo(A : Matrix<2, 2, Decimal<8, 4>>, b : Matrix<2, 1, Decimal<8, 4>>) -> Result<Matrix<2, 1, Decimal<8, 4>>> is
begin
    var P : Matrix<2, 2, Decimal<8, 4>> = A;
    var x : Matrix<2, 1, Decimal<8, 4>> = b;
    var f : Decimal<12, 8> = 0;
    for k in 1..2 loop
        for i in 1..2 loop
            if i /= k then
                f := checked(P[i, k]'div(P[k, k], 8, half_even))?;
                P[i, 1] := checked((P[i, 1] - f * P[k, 1])'round(4, half_even))?;
                P[i, 2] := checked((P[i, 2] - f * P[k, 2])'round(4, half_even))?;
                x[i, 1] := checked((x[i, 1] - f * x[k, 1])'round(4, half_even))?;
            end if;
        end loop;
    end loop;
    x[1, 1] := checked(x[1, 1]'div(P[1, 1], 4, half_even))?;
    x[2, 1] := checked(x[2, 1]'div(P[2, 2], 4, half_even))?;
    return checked(x);
end singulo;

-- Copia por valor (M16): mutar la copia NO toca al parámetro.
export function resmat(v : Matrix<2, 1, Decimal<6, 2>>) -> Result<Matrix<2, 1, Decimal<6, 2>>> is
begin
    var y : Matrix<2, 1, Decimal<6, 2>> = v;
    y[1, 1] := 9.00;
    return checked(y);
end resmat;

-- Result<Matrix> consumido por `?` y el elemento devuelto como Ok.
export function consumidor(v : Matrix<2, 1, Decimal<6, 2>>) -> Result<Decimal<6, 2>> is
begin
    var m : Matrix<2, 1, Decimal<6, 2>> = resmat(v)?;
    return checked(m[2, 1]);
end consumidor;
";

#[test]
fn m16_gauss_jordan_phi_if_ok() {
    let ir = ir_of(GAUSS);
    let a = Val::mat(2, 2, vec![dec(20000, 4), dec(10000, 4), dec(10000, 4), dec(30000, 4)]);
    let b = Val::mat(2, 1, vec![dec(50000, 4), dec(100000, 4)]);
    let r = interp::Interp::run_entry(&ir, "gj", &[a, b]).expect("sin abort");
    assert_eq!(r.show(), "Ok([1.0000; 3.0000])", "{}", r.show());
}

#[test]
fn m16_gauss_jordan_singular_err() {
    let ir = ir_of(GAUSS);
    let a = Val::mat(2, 2, vec![dec(10000, 4), dec(20000, 4), dec(20000, 4), dec(40000, 4)]);
    let b = Val::mat(2, 1, vec![dec(30000, 4), dec(60000, 4)]);
    let r = interp::Interp::run_entry(&ir, "singulo", &[a, b]).expect("sin abort");
    match r {
        Val::ResErr(c) => assert_eq!(c, "E0601"),
        other => panic!("esperaba Err(E0601), vino {}", other.show()),
    }
}

#[test]
fn m16_copia_por_valor_no_toca_al_parametro() {
    let ir = ir_of(GAUSS);
    let v = Val::mat(2, 1, vec![dec(100, 2), dec(200, 2)]);
    let r = interp::Interp::run_entry(&ir, "resmat", &[v.clone()]).expect("sin abort");
    assert_eq!(r.show(), "Ok([9.00; 2.00])", "{}", r.show());
    // El parámetro original sigue intacto (semántica de valor M16).
    assert_eq!(v.show(), "[1.00; 2.00]");
}

#[test]
fn m16_checked_usa_el_tipo_declarado_del_destino() {
    // `checked` acepta en compila (puede fallar en runtime, esa es SU
    // semántica) pero el rango que aplica es el del TIPO DECLARADO del
    // destino: f : Decimal<4,2> (±99.99), NO el del retorno (±9999.99).
    // x = 5.00 → x + 1000 = 1005.00: cabe en el retorno, NO en f → Err.
    // Con el rango del retorno (semántica M3) habría salido Ok(1005.00).
    let ir = ir_of(
        "module m;\n\
         function g(x : Decimal<6, 2>) -> Result<Decimal<6, 2>> is\n\
         begin\n\
         \x20   var f : Decimal<4, 2> = 0;\n\
         \x20   f := checked(x + 1000.00)?;\n\
         \x20   return checked(f);\n\
         end g;\n",
    );
    let r = interp::Interp::run_entry(&ir, "g", &[dec(500, 2)]).expect("sin abort");
    match r {
        Val::ResErr(c) => assert_eq!(c, "E0501", "el destino Decimal<4,2> desborda"),
        other => panic!("esperaba Err(E0501) por el DESTINO declarado, vino {}", other.show()),
    }
}

#[test]
fn m16_asignacion_sin_checked_estatica_falla() {
    // Sin `checked`, el mismo estrechamiento SÍ es error estático.
    let e = render_errores(
        "module m;\n\
         function g(x : Decimal<6, 2>) -> Decimal<4, 2> is\n\
         begin\n\
         \x20   var f : Decimal<4, 2> = 0;\n\
         \x20   f := x + 1000.00;\n\
         \x20   return f;\n\
         end g;\n",
    );
    assert!(e.contains("E0501"), "sin checked el desborde es estático: {}", e);
}

// ─── C. Backend C ────────────────────────────────────────────────────────────

#[test]
fn m16_c_firma_resmat_sin_params_sin_coma() {
    // fn Result<Matrix> SIN parámetros: la firma no debe tener coma colgante.
    let ir = ir_of(
        "module m16b;\n\
         export function vacia() -> Result<Matrix<2, 1, Decimal<6, 2>>> is\n\
         begin\n\
         \x20   var M : Matrix<2, 1, Decimal<6, 2>> = [1.00; 2.00];\n\
         \x20   return checked(M);\n\
         end vacia;\n",
    );
    let c = backend_c::emit_module(&ir);
    assert!(!c.contains("(,"), "coma colgante en la firma: {}", {
        let i = c.find("(,").map(|k| &c[k.saturating_sub(60)..k + 20]).unwrap_or("");
        i.to_string()
    });
    let h = backend_c::emit_header(&ir).expect("header");
    assert!(h.contains("aba_res abada_m16b_vacia(aba_i128 * out)"), "cabecera con out y sin coma: {}", h);
}

#[test]
fn m16_c_div_guardada_emite_err_601() {
    let ir = ir_of(GAUSS);
    let c = backend_c::emit_module(&ir);
    // El divisor-cero dentro de checked se convierte en err 601 (sin abort).
    assert!(c.contains("err = 601"), "la guarda del divisor debe estar: {}", {
        c.split("if (")
            .find(|p| p.contains("err = 601"))
            .unwrap_or("(ausente)")
            .chars()
            .take(120)
            .collect::<String>()
    });
}

#[test]
fn m16_e2e_gcc_gauss_y_singular() {
    if !cc_disponible() {
        eprintln!("cc no disponible: m16_e2e_gcc_gauss_y_singular omitida (el corpus oráculo ya verificó la semántica)");
        return;
    }
    let ir = ir_of(GAUSS);
    let c = backend_c::emit_module(&ir);
    let h = backend_c::emit_header(&ir).expect("header");
    let dir = std::env::temp_dir().join(format!("aba_m16_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let cpath = dir.join("m16a.c");
    let hpath = dir.join("m16a.h");
    let mpath = dir.join("main.c");
    let bpath = dir.join("prog");
    std::fs::write(&cpath, &c).expect("escribir C");
    std::fs::write(&hpath, h).expect("escribir H");
    std::fs::write(
        &mpath,
        "#include <stdio.h>\n\
         #include \"m16a.h\"\n\
         int main(void) {\n\
         \x20   static const aba_i128 A[4] = {20000, 10000, 10000, 30000};\n\
         \x20   static const aba_i128 b[2] = {50000, 100000};\n\
         \x20   aba_i128 out[2];\n\
         \x20   aba_res r = abada_m16a_gj(A, 2, 2, b, 2, 1, out);\n\
         \x20   if (r.ok) printf(\"gj=[%lld.%04lld, %lld.%04lld]\\n\", (long long)(out[0] / 10000), (long long)(out[0] % 10000), (long long)(out[1] / 10000), (long long)(out[1] % 10000));\n\
         \x20   else printf(\"gj=Err(%d)\\n\", r.err);\n\
         \x20   static const aba_i128 S[4] = {10000, 20000, 20000, 40000};\n\
         \x20   static const aba_i128 b2[2] = {30000, 60000};\n\
         \x20   aba_res s = abada_m16a_singulo(S, 2, 2, b2, 2, 1, out);\n\
         \x20   if (!s.ok && s.err == 601) printf(\"sing=Err(601)\\n\");\n\
         \x20   else printf(\"sing=MAL\\n\");\n\
         \x20   return 0;\n\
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
        "el C de M16 debe compilar y enlazar: {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = std::process::Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success(), "sin aborts: {}", String::from_utf8_lossy(&run.stderr));
    let out = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(out.trim(), "gj=[1.0000, 3.0000]\nsing=Err(601)", "{}", out);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn m16_e2e_gcc_rom_fusionada() {
    if !cc_disponible() {
        eprintln!("cc no disponible: m16_e2e_gcc_rom_fusionada omitida (el corpus oráculo ya verificó la semántica)");
        return;
    }
    // Cliente + std.linalg fusionados: el solve de la ROM baja a C y corre.
    let dir = std::env::temp_dir().join(format!("aba_m16_gcc_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let cliente = dir.join("lcliente.aba");
    std::fs::write(
        &cliente,
        "module lcliente;\n\
         \n\
         import std.linalg;\n\
         \n\
         export function sistema() -> Result<Matrix<2, 1, Decimal<12, 6>>> is\n\
         begin\n\
         \x20   var A : Matrix<2, 2, Decimal<12, 6>> = [2.000000, 1.000000; 1.000000, 3.000000];\n\
         \x20   var b : Matrix<2, 1, Decimal<12, 6>> = [5.000000; 10.000000];\n\
         \x20   return solve(A, b)?;\n\
         end sistema;\n\
         \n\
         export function singular() -> Result<Matrix<2, 1, Decimal<12, 6>>> is\n\
         begin\n\
         \x20   var A : Matrix<2, 2, Decimal<12, 6>> = [1.000000, 2.000000; 2.000000, 4.000000];\n\
         \x20   var b : Matrix<2, 1, Decimal<12, 6>> = [3.000000; 6.000000];\n\
         \x20   return solve(A, b)?;\n\
         end singular;\n",
    )
    .expect("escribir cliente");
    let ir = load_project(cliente.to_str().expect("ruta")).expect("proyecto");
    let c = backend_c::emit_module(&ir);
    let h = backend_c::emit_header(&ir).expect("header");
    let cpath = dir.join("lcliente.c");
    let hpath = dir.join("lcliente.h");
    let mpath = dir.join("main.c");
    let bpath = dir.join("prog");
    std::fs::write(&cpath, &c).expect("escribir C");
    std::fs::write(&hpath, h).expect("escribir H");
    std::fs::write(
        &mpath,
        "#include <stdio.h>\n\
         #include \"lcliente.h\"\n\
         int main(void) {\n\
         \x20   aba_i128 out[2];\n\
         \x20   aba_res r = abada_lcliente_sistema(out);\n\
         \x20   if (r.ok) printf(\"sis=[%lld.%06lld, %lld.%06lld]\\n\", (long long)(out[0] / 1000000), (long long)(out[0] % 1000000), (long long)(out[1] / 1000000), (long long)(out[1] % 1000000));\n\
         \x20   else printf(\"sis=Err(%d)\\n\", r.err);\n\
         \x20   aba_res s = abada_lcliente_singular(out);\n\
         \x20   if (!s.ok && s.err == 601) printf(\"sing=Err(601)\\n\");\n\
         \x20   else printf(\"sing=MAL\\n\");\n\
         \x20   return 0;\n\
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
        "el C fusionado debe compilar: {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = std::process::Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success(), "sin aborts: {}", String::from_utf8_lossy(&run.stderr));
    let out = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(out.trim(), "sis=[1.000000, 3.000000]\nsing=Err(601)", "{}", out);
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── D. Regresión ────────────────────────────────────────────────────────────

#[test]
fn m16_corpus_sigue_verde() {
    for f in ["cliente.aba", "simstat.aba", "stdcliente.aba"] {
        let p = format!("{}/{}", EX, f);
        let project = link::discover(&p).expect("clausura");
        let flat = link::flatten(&project.deps);
        let out = check::check_project(&project.main, &flat, false);
        assert!(out.ok, "{} debía verificar: {:?}", f, out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
    }
}
