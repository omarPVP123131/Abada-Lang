//! Batería M17: raíz EXACTA con intervalo demostrado + estadística de orden.
//!
//! La joya del roadmap:
//!
//! * `x'sqrt(F, modo)` sobre Exact: N = x·10^(2F) exacto (2F ≥ escala(x)),
//!   r = ⌊√N⌋ y el umbral entero N ≥ r²+r+1 decide el redondeo SIN empates
//!   ((r+½)² = r²+r+¼ jamás es entero) — la comparación entera ES la
//!   demostración de que el resultado es el sqrt CORRECTAMENTE redondeado.
//!   Precondiciones demostradas: x ≥ 0 (E0602, nuevo código) y 2F ≥ escala
//!   (E0203); unidad con exponentes pares ([m²]→[m], E0402).
//! * Índices GENERALES demostrados: cualquier expresión Exact con intervalo
//!   entero ⊆ [1, dim] indexa (var con intervalo probado, `(n+1)'div(2, 0,
//!   floor)`); el runtime conserva su defensa E0403. IR `Ins::ToInt` (Dec
//!   escala-0 → int64).
//! * mediana/min/max en la ROM (std.stat): la mediana ORDENA por selección
//!   con swaps en sitio (M15 destranca) sobre una COPIA por valor (M16) y
//!   promedia el par central con 'div(2) demostrado; `case` sigue v0.5.
//!
//! Frentes:
//! A. 'sqrt: cuadrados/irracionales, modos, matrices, precondiciones, unidades.
//! B. Índices demostrados + mediana/min/max (ROM) con copia intacta.
//! C. e2e gcc: sqrt + mediana bit a bit con el oráculo.
//! D. Regresión: corpus de ejemplos.

use abada_checker::app::check;
use abada_checker::app::env::Env;
use abada_checker::app::link;
use abada_checker::ir::backend_c;
use abada_checker::ir::interp::{self, Val};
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
    use abada_checker::ir::link as ir_link;
    ir_link::link(main_ir, dep_irs)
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

const RAIZ: &str = "\
module m17a;

export function raiz2() -> Decimal<8, 6> is
begin
    var x : Decimal<8, 6> = 2.000000;
    return x'sqrt(6, half_even);
end raiz2;

export function raiz4() -> Decimal<8, 6> is
begin
    var x : Decimal<8, 6> = 4.000000;
    return x'sqrt(6, half_even);
end raiz4;

export function pisos() -> Decimal<8, 4> is
begin
    var x : Decimal<8, 4> = 2.0000;
    return x'sqrt(4, floor);
end pisos;

export function techos() -> Decimal<8, 4> is
begin
    var x : Decimal<8, 4> = 2.0000;
    return x'sqrt(4, ceiling);
end techos;

export function media_escalada() -> Matrix<2, 1, Decimal<8, 6>> is
begin
    var M : Matrix<2, 1, Decimal<8, 6>> = [4.000000; 9.000000];
    return M'sqrt(6, half_even);
end media_escalada;

-- unidad con exponentes pares: [m^2] → [m]
unit m;

export function distancia() -> Decimal<8, 4>[m] is
begin
    var a : Decimal<8, 4>[m^2] = 4.0000[m^2];
    return a'sqrt(4, half_even);
end distancia;
";

// ─── A. 'sqrt exacto ─────────────────────────────────────────────────────────

fn cc_disponible() -> bool {
    std::process::Command::new("cc")
        .arg("--version")
        .output()
        .map(|o| o.status.success())
        .unwrap_or(false)
}

#[test]
fn m17_sqrt_irracional_y_cuadrados() {
    let ir = ir_of(RAIZ);
    // √2 = 1.41421356… → half_even a 6: 1.414214 (el umbral entero decide).
    let r = interp::Interp::run_entry(&ir, "raiz2", &[]).unwrap();
    assert_eq!(r.show(), "1.414214", "{}", r.show());
    let r = interp::Interp::run_entry(&ir, "raiz4", &[]).unwrap();
    assert_eq!(r.show(), "2.000000", "{}", r.show());
}

#[test]
fn m17_sqrt_modos_floor_y_ceiling() {
    let ir = ir_of(RAIZ);
    let r = interp::Interp::run_entry(&ir, "pisos", &[]).unwrap();
    assert_eq!(r.show(), "1.4142", "{}", r.show());
    let r = interp::Interp::run_entry(&ir, "techos", &[]).unwrap();
    assert_eq!(r.show(), "1.4143", "{}", r.show());
}

#[test]
fn m17_sqrt_matriz_elementwise() {
    let ir = ir_of(RAIZ);
    let r = interp::Interp::run_entry(&ir, "media_escalada", &[]).unwrap();
    assert_eq!(r.show(), "[2.000000; 3.000000]", "{}", r.show());
}

#[test]
fn m17_sqrt_unidades_pares() {
    let ir = ir_of(RAIZ);
    let r = interp::Interp::run_entry(&ir, "distancia", &[]).unwrap();
    assert_eq!(r.show(), "2.0000", "{}", r.show());
    // Exponente impar → E0402 (espejo del sqrt Approx de M14): [m^3]
    // tendría raíz [m^(3/2)] — no representable.
    let e = render_errores(
        "module m;\n\
         unit m;\n\
         function g() -> Decimal<8, 4> is\n\
         begin\n\
         \x20   var a : Decimal<8, 4>[m^3] = 8.0000[m^3];\n\
         \x20   return a'sqrt(4, half_even);\n\
         end g;\n",
    );
    assert!(e.contains("E0402"), "exponentes impares: {}", e);
}

#[test]
fn m17_sqrt_negativo_es_e0602() {
    // El intervalo del argumento incluye negativos → estático (nuevo código).
    let e = render_errores(
        "module m;\n\
         function g(x : Decimal<8, 4>) -> Decimal<8, 4> is\n\
         begin\n\
         \x20   return x'sqrt(4, half_even);\n\
         end g;\n",
    );
    assert!(e.contains("E0602"), "precondición x ≥ 0: {}", e);
    assert!(e.contains("incluye negativos"), "{}", e);
}

#[test]
fn m17_sqrt_escala_insuficiente_e0203() {
    // 2F = 2 < escala(x) = 4: la raíz correctamente redondeada exige 2F ≥ s.
    let e = render_errores(
        "module m;\n\
         function g() -> Decimal<8, 1> is\n\
         begin\n\
         \x20   var x : Decimal<8, 4> = 2.0000;\n\
         \x20   return x'sqrt(1, half_even);\n\
         end g;\n",
    );
    assert!(e.contains("E0203"), "escala insuficiente: {}", e);
}

#[test]
fn m17_sqrt_presupuesto_e0102() {
    // N = m·10^(2F−s) = 10^24·10^18 = 10^42 > presupuesto i128 (38 dígitos).
    let e = render_errores(
        "module m;\n\
         function g() -> Decimal<25, 9> is\n\
         begin\n\
         \x20   var x : Decimal<25, 0> = 1000000000000000000000000;\n\
         \x20   return x'sqrt(9, half_even);\n\
         end g;\n",
    );
    assert!(e.contains("E0102"), "presupuesto: {}", e);
}

// ─── B. Índices demostrados + orden (ROM std.stat) ───────────────────────────

#[test]
fn m17_mediana_impar_y_par() {
    let ir = load_project(&format!("{}/analisis.aba", EX)).expect("proyecto analisis");
    // Par [4,1,3,2] → ordena [1,2,3,4] → (2+3)/2 = 2.5 (divisor 2 demostrado).
    let v = Val::mat(4, 1, vec![dec(4000000, 6), dec(1000000, 6), dec(3000000, 6), dec(2000000, 6)]);
    let r = interp::Interp::run_entry(&ir, "mediana_muestras", &[v.clone()]).expect("sin abort");
    assert_eq!(r.show(), "Ok(2.500000)", "{}", r.show());
    // La COPIA ordena; el parámetro queda intacto (semántica de valor M16).
    assert_eq!(v.show(), "[4.000000; 1.000000; 3.000000; 2.000000]", "{}", v.show());
}

#[test]
fn m17_min_max_y_rms() {
    let ir = load_project(&format!("{}/analisis.aba", EX)).expect("proyecto analisis");
    let v = Val::mat(4, 1, vec![dec(4000000, 6), dec(1000000, 6), dec(3000000, 6), dec(2000000, 6)]);
    let r = interp::Interp::run_entry(&ir, "extremos", &[v.clone()]).expect("sin abort");
    assert_eq!(r.show(), "Ok(3.000000)", "{}", r.show());
    // RMS exacto: dot = 30 → /4 = 7.5 → sqrt(7.5) = 2.7386128… → 2.738613.
    let r = interp::Interp::run_entry(&ir, "raiz_media", &[v]).expect("sin abort");
    assert_eq!(r.show(), "Ok(2.738613)", "{}", r.show());
}

#[test]
fn m17_mediana_impar_desde_la_rom() {
    // Impar directo contra la ROM: [3,1,2] → mediana 2.
    let ir = load_project(&format!("{}/stdcliente.aba", EX))
        .or_else(|_| load_project(&format!("{}/analisis.aba", EX)))
        .expect("proyecto");
    let v = Val::mat(3, 1, vec![dec(3000000, 6), dec(1000000, 6), dec(2000000, 6)]);
    // mediana es genérica C: una matriz 3×1 liga C=3 (impar).
    let r = interp::Interp::run_entry(&ir, "std.stat.mediana", &[v]).expect("sin abort");
    assert_eq!(r.show(), "2.000000", "{}", r.show());
}

#[test]
fn m17_indice_demostrado_fuera_de_rango_e0403() {
    // var con intervalo [101, 164] frente a la dim C (cota 1..64) → estático.
    let e = render_errores(
        "module m;\n\
         function g(M : Matrix<4, 1, Decimal<6, 2>>) -> Decimal<6, 2> is\n\
         begin\n\
         \x20   var k : Decimal<3, 0> = 0;\n\
         \x20   k := rows(M) + 100;\n\
         \x20   return M[k, 1];\n\
         end g;\n",
    );
    assert!(e.contains("E0403"), "índice fuera de rango: {}", e);
}

#[test]
fn m17_indice_no_entero_e0403() {
    // Con dim GENÉRICA rows(M) ∈ [1, C]: 'div(2) cruza fracciones
    // ([0.5 .. 2.0]) → el índice no es entero (estático). Con dims
    // concretas rows(M) es constante y el índice se demuestra entero.
    let e = render_errores(
        "module m;\n\
         function g<C : Dim in 1..4>(M : Matrix<C, 1, Decimal<6, 2>>) -> Decimal<6, 2> is\n\
         begin\n\
         \x20   var k : Decimal<3, 1> = 0;\n\
         \x20   k := rows(M)'div(2, 1, half_even);\n\
         \x20   return M[k, 1];\n\
         end g;\n",
    );
    assert!(e.contains("E0403"), "índice no entero: {}", e);
}

// ─── C. e2e gcc ──────────────────────────────────────────────────────────────

#[test]
fn m17_e2e_gcc_sqrt_y_mediana() {
    if !cc_disponible() {
        eprintln!("cc no disponible: m17_e2e_gcc_sqrt_y_mediana omitida (el corpus oráculo ya verificó la semántica)");
        return;
    }
    let ir = ir_of(RAIZ);
    let c = backend_c::emit_module(&ir);
    let h = backend_c::emit_header(&ir).expect("header");
    let dir = std::env::temp_dir().join(format!("aba_m17_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    std::fs::write(dir.join("m17a.c"), &c).expect("escribir C");
    std::fs::write(dir.join("m17a.h"), h).expect("escribir H");
    // mediana: cliente con la ROM fusionada (descubre std.stat).
    let med_path = dir.join("m17m.aba");
    std::fs::write(
        &med_path,
        "module m17m;\n\
         \n\
         import std.stat.*;\n\
         \n\
         export function mediana4(v : Matrix<4, 1, Decimal<12, 6>>) -> Result<Decimal<13, 6>> is\n\
         begin\n\
         \x20   return checked(mediana(v));\n\
         end mediana4;\n",
    )
    .expect("escribir med");
    let fused = load_project(med_path.to_str().expect("ruta")).expect("proyecto med+ROM");
    std::fs::write(dir.join("m17m.c"), backend_c::emit_module(&fused)).expect("C med");
    std::fs::write(dir.join("m17m.h"), backend_c::emit_header(&fused).expect("H med")).expect("H");
    std::fs::write(
        dir.join("main.c"),
        "#include <stdio.h>\n\
         #include \"m17a.h\"\n\
         #include \"m17m.h\"\n\
         int main(void) {\n\
         \x20   printf(\"raiz2=%lld.%06lld\\n\", (long long)(abada_m17a_raiz2() / 1000000), (long long)(abada_m17a_raiz2() % 1000000));\n\
         \x20   printf(\"pisos=%lld.%04lld techos=%lld.%04lld\\n\", (long long)(abada_m17a_pisos() / 10000), (long long)(abada_m17a_pisos() % 10000), (long long)(abada_m17a_techos() / 10000), (long long)(abada_m17a_techos() % 10000));\n\
         \x20   static const aba_i128 v[4] = {4000000, 1000000, 3000000, 2000000};\n\
         \x20   aba_res r = abada_m17m_mediana4(v, 4, 1);\n\
         \x20   if (r.ok) printf(\"mediana=%lld.%06lld\\n\", (long long)(r.m / 1000000), (long long)(r.m % 1000000));\n\
         \x20   else printf(\"mediana=Err(%d)\\n\", r.err);\n\
         \x20   return 0;\n\
         }\n",
    )
    .expect("driver");
    let bpath = dir.join("prog");
    let comp = std::process::Command::new("cc")
        .arg(dir.join("m17a.c"))
        .arg(dir.join("m17m.c"))
        .arg(dir.join("main.c"))
        .arg("-I")
        .arg(&dir)
        .arg("-o")
        .arg(&bpath)
        .output()
        .expect("invocar cc");
    assert!(
        comp.status.success(),
        "el C de M17 debe compilar y enlazar: {}\n{}",
        String::from_utf8_lossy(&comp.stderr),
        String::from_utf8_lossy(&comp.stdout)
    );
    let run = std::process::Command::new(&bpath).output().expect("ejecutar");
    assert!(run.status.success(), "sin aborts: {}", String::from_utf8_lossy(&run.stderr));
    let out = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    assert_eq!(
        out.trim(),
        "raiz2=1.414214\npisos=1.4142 techos=1.4143\nmediana=2.500000",
        "{}",
        out
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── D. Regresión ────────────────────────────────────────────────────────────

#[test]
fn m17_corpus_sigue_verde() {
    for f in ["cliente.aba", "simstat.aba", "stdcliente.aba", "analisis.aba"] {
        let p = format!("{}/{}", EX, f);
        let project = link::discover(&p).expect("clausura");
        let flat = link::flatten(&project.deps);
        let out = check::check_project(&project.main, &flat, false);
        assert!(
            out.ok,
            "{} debía verificar: {:?}",
            f,
            out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
        );
    }
}
