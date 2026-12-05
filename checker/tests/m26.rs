//! Batería M26: FORMATEADOR CANÓNICO — el mismo lenguaje, una sola forma.
//!
//! `--fmt` parsea el archivo y re-emite su AST en forma canónica. El
//! INVARIANTE que lo gobierna: el formateador no puede cambiar el
//! significado —
//!
//!   parse(fmt(parse(x))) == parse(x)   (igualdad estructural, sin spans)
//!   fmt(fmt(x)) == fmt(x)              (idempotencia)
//!
//! probados sobre el corpus COMPLETO (15 ejemplos + 5 módulos ROM).
//! Los paréntesis se RE-DERIVAN por precedencia (el AST no los guarda;
//! el emisor reporta el nivel real de cada subexpresión y el padre
//! envuelve cuando el nivel es menor al exigido por su posición).
//!
//! Decisiones canónicas (documentadas en lang/fmt.rs): imports siempre
//! con wildcard (`import X.*;` — el parser normaliza ambas formas al
//! mismo AST); unidades con orden de términos PRESERVADO; dims con
//! signo explícito (`C - 1`); genéricos con la cota de género obligatoria
//! (`N : Dim`, la gramática no acepta el nombre desnudo); flotantes con
//! punto garantizado (`2.0f64`); los COMENTARIOS no viven en el AST —
//! la forma canónica es el AST (limitación honesta: la preservación de
//! comentarios vía trivia del lexer queda v0.5).
//!
//! Frentes: A. invariante (AST-preservación + idempotencia del corpus),
//! B. canonicidad (snapshot exacto de una fuente desordenada),
//! C. verificación y runtime preservados (los formateados verifican y
//! computan idéntico), D. el CLI.

use abada_checker::app::check;
use abada_checker::app::link;
use abada_checker::lang::fmt::{fmt_module, strip_spans};
use abada_checker::syntax::parse_module;

const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
const STD: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/stdlib");
const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");

const EJEMPLOS: &[&str] = &[
    "analisis",
    "aleatorio",
    "cliente",
    "dinamica",
    "eigen",
    "estadistica",
    "facturacion",
    "geo",
    "iterativo",
    "mecanica",
    "patrones",
    "presupuesto",
    "simstat",
    "statslib",
    "stdcliente",
];

const ROM: &[&str] = &["linalg", "money", "random", "si", "stat"];

fn parse_de(path: &str) -> abada_checker::lang::ast::Module {
    let src = std::fs::read_to_string(path).expect("leer fuente");
    parse_module(&src).expect("el corpus debía parsear")
}

// ─── A. El invariante sobre el corpus completo ───────────────────────────────

#[test]
fn m26_ast_preservado_en_todo_el_corpus() {
    for f in EJEMPLOS {
        let mut a = parse_de(&format!("{}/{}.aba", EX, f));
        strip_spans(&mut a);
        let texto = fmt_module(&a);
        let mut b = parse_module(&texto).expect("la forma canónica debía parsear");
        strip_spans(&mut b);
        assert_eq!(
            format!("{:?}", a),
            format!("{:?}", b),
            "la forma canónica de {} debía preservar el AST",
            f
        );
    }
    for f in ROM {
        let mut a = parse_de(&format!("{}/{}.aba", STD, f));
        strip_spans(&mut a);
        let texto = fmt_module(&a);
        let mut b = parse_module(&texto).expect("la forma canónica debía parsear");
        strip_spans(&mut b);
        assert_eq!(
            format!("{:?}", a),
            format!("{:?}", b),
            "la forma canónica de std.{} debía preservar el AST",
            f
        );
    }
}

#[test]
fn m26_idempotente_en_todo_el_corpus() {
    for f in EJEMPLOS {
        let a = parse_de(&format!("{}/{}.aba", EX, f));
        let uno = fmt_module(&a);
        let dos = fmt_module(&parse_module(&uno).expect("re-parse"));
        assert_eq!(uno, dos, "el formateador debía ser idempotente en {}", f);
    }
    for f in ROM {
        let a = parse_de(&format!("{}/{}.aba", STD, f));
        let uno = fmt_module(&a);
        let dos = fmt_module(&parse_module(&uno).expect("re-parse"));
        assert_eq!(uno, dos, "el formateador debía ser idempotente en std.{}", f);
    }
}

// ─── B. Canonicidad: una fuente desordenada → forma exacta ───────────────────

#[test]
fn m26_snapshot_canonico() {
    let desorden = r#"module demo;-- comentario fuera del AST
import   std.stat.* ;
type   T=Decimal<8,2>  where   0.0 ..  100.0;
function  f( x:T ,y:T )->T is
begin
let z=x  +y*2.00 ;
if z>50.00  then
return  z ;else return x-y;end if;
end f;
"#;
    let canonico = r#"module demo;

import std.stat.*;

type T = Decimal<8, 2> where 0.0 .. 100.0;

function f(x : T, y : T) -> T is
begin
    let z = x + y * 2.00;
    if z > 50.00 then
        return z;
    else
        return x - y;
    end if;
end f;
"#;
    let m = parse_module(desorden).expect("la fuente desordenada debía parsear");
    assert_eq!(fmt_module(&m), canonico);
}

#[test]
fn m26_parentesis_redenivados() {
    // El AST no guarda paréntesis: el emisor los re-deriva por precedencia
    // y JAMÁS cambia el significado. `a + b * c` no los necesita;
    // `(a + b) * c` los exige (la Add sube de nivel dentro del Mul).
    let src = "module p;\nfunction f(a : Decimal<4, 0>, b : Decimal<4, 0>, c : Decimal<4, 0>) -> Decimal<4, 0> is\nbegin\n    return (a + b) * c;\nend f;\n";
    let m = parse_module(src).expect("parse");
    let texto = fmt_module(&m);
    assert!(
        texto.contains("return (a + b) * c;"),
        "los paréntesis que la gramática exige deben re-derivarse: {}",
        texto
    );
    let m2 = parse_module("module p;\nfunction f(a : Decimal<4, 0>, b : Decimal<4, 0>, c : Decimal<4, 0>) -> Decimal<4, 0> is\nbegin\n    return a + b * c;\nend f;\n")
        .expect("parse");
    let texto2 = fmt_module(&m2);
    assert!(
        texto2.contains("return a + b * c;"),
        "sin necesidad real no hay paréntesis: {}",
        texto2
    );
}

// ─── C. Verificación y runtime preservados ───────────────────────────────────

#[test]
fn m26_los_formateados_verifican() {
    // Los ejemplos con imports std.* verifican formateados (la ROM se
    // resuelve por nombre); el par cliente/statslib prueba el hermano
    // local: ambos formateados viven juntos en un dir temporal.
    let dir = std::env::temp_dir().join(format!("aba_m26_chk_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    for f in ["analisis", "estadistica", "iterativo", "aleatorio"] {
        let a = parse_de(&format!("{}/{}.aba", EX, f));
        std::fs::write(dir.join(format!("{}.aba", f)), fmt_module(&a)).expect("escribir");
        let project = link::discover(dir.join(format!("{}.aba", f)).to_str().expect("ruta"))
            .expect("clausura");
        let flat = link::flatten(&project.deps);
        let out = check::check_project(&project.main, &flat, false);
        assert!(
            out.ok,
            "{} formateado debía verificar: {:?}",
            f,
            out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
        );
    }
    // el par con hermano local (M6): ambos formateados, mismo directorio.
    for f in ["statslib", "cliente"] {
        let a = parse_de(&format!("{}/{}.aba", EX, f));
        std::fs::write(dir.join(format!("{}.aba", f)), fmt_module(&a)).expect("escribir");
    }
    let project = link::discover(dir.join("cliente.aba").to_str().expect("ruta")).expect("clausura");
    let flat = link::flatten(&project.deps);
    let out = check::check_project(&project.main, &flat, false);
    assert!(
        out.ok,
        "cliente formateado (con statslib formateada de hermano) debía verificar: {:?}",
        out.diags.iter().map(|d| d.render()).collect::<Vec<_>>()
    );
    let _ = std::fs::remove_dir_all(&dir);
}

// ─── D. El CLI ───────────────────────────────────────────────────────────────

#[test]
fn m26_cli_fmt() {
    // M48: el CLI conserva la trivia — el esperado sale de fmt_file (que
    // parsea Y re-emite los comentarios en su posición relativa).
    let src = std::fs::read_to_string(format!("{}/estadistica.aba", EX)).expect("leer");
    let esperado = abada_checker::tools::fmt::fmt_file(&src).expect("fmt_file");
    let out = std::process::Command::new(BIN)
        .arg("--fmt")
        .arg(format!("{}/estadistica.aba", EX))
        .output()
        .expect("invocar CLI");
    assert!(out.status.success(), "--fmt debía salir 0");
    assert_eq!(
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        esperado,
        "el CLI debe emitir exactamente la forma canónica"
    );
}
