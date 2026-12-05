//! M49 — FUZZING determinista del lexer/parser y del formatter (camino a
//! v1.0): bytes ARBITRARIOS no pueden tumbar el proceso. El LCG (FNV-style)
//! es reproducible: la semilla 0xABA_C0DE genera SIEMPRE el mismo corpus
//! adversarial. Nada de.inputs es válido en general — la garantía es
//! NO PANIC: errores de sintaxis E0900 limpios o, si parsea, un formatter
//! idempotente (fmt(fmt(x)) == fmt(x) también para el corpus FUZZEADO).
//!
//! El parser se llama CON la trivia (lex_trivia) y con el formatter real:
//! los tres caminos de texto (lex, parse, fmt) deben sobrevivir a TODO.

use abada_checker::syntax::parse_module;
use abada_checker::tools::fmt::fmt_file;

/// LCG determinista (el mismo espíritu del RNG de std.random, M24): el corpus
/// es reproducible y el fallo (si existiera) queda documentado con la semilla.
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0 >> 16
    }

    fn byte(&mut self) -> u8 {
        (self.next() & 0xff) as u8
    }
}

/// Cadena adversarial: mezcla de bytes válidos del lenguaje, ASCII raro,
/// UTF-8 multibyte y cortes a mitad de token.
fn adversarial(rng: &mut Lcg, len: usize) -> String {
    let mut b = Vec::with_capacity(len);
    for _ in 0..len {
        let r = rng.next() % 100;
        let c = if r < 55 {
            // bytes plausibles del lenguaje
            let pool = b"module0123456789abcfuntisdel--()[]<>,;:.=/*x\r\n\t\\\"'?\xc3";
            pool[(rng.next() as usize) % pool.len()]
        } else if r < 80 {
            rng.byte()
        } else {
            // multibyte UTF-8 (á, ñ, ─) — el fuente real los usa
            [0xc3, 0xa1, 0xc2, 0xb7, 0xe2, 0x94, 0x80][
                (rng.next() as usize) % 7
            ]
        };
        b.push(c);
    }
    String::from_utf8_lossy(&b).into_owned()
}

#[test]
fn m49_fuzz_lex_parse_fmt_no_panic() {
    let mut rng = Lcg(0xABAC0DE);
    let mut parseados = 0usize;
    for i in 0..3000 {
        // MITAD adversarial PURO (bytes arbitrarios: no panic es la garantía),
        // MITAD plantilla válida con bytes adversariales INSERTADOS en las
        // zonas donde el lexer los trata como trivia/contenido (comentarios,
        // strings): esos SÍ deben parsear y el formatter conservar el ruido.
        let src = if i % 2 == 0 {
            adversarial(&mut rng, (i % 160) + 8)
        } else {
            let ruido = adversarial(&mut rng, (i % 40) + 1);
            let ruido_str = ruido.replace('\n', " ").replace('"', "'");
            format!(
                "-- {}\nmodule mz{};\nunit m; -- {}\nfunction f{}() -> Decimal<4, 2> is\nbegin\n    return 1.00;\nend f{};\n",
                ruido_str,
                i,
                ruido_str,
                i,
                i
            )
        };
        // (1) el formatter (lex_trivia + parse + re-emisión) NO PUEDE panicar
        if let Ok(f1) = fmt_file(&src) {
            parseados += 1;
            // (2) si PARSEA, el formatter es idempotente TAMBIÉN aquí
            let f2 = fmt_file(&f1).expect("la forma canónica debía re-parsear");
            assert_eq!(f1, f2, "fmt(fmt(fuzz)) == fmt(fuzz) en la iteración {i}");
        }
        // (3) el parseador directo tampoco (el formatter ya pasa por él,
        //     pero un error de parse en fmt_file corta antes de devolver)
        let _ = parse_module(&src);
    }
    // la mitad plantilla debe parsear (el adversarial puro casi nunca lo hace)
    assert!(parseados > 1000, "las plantillas debían parsear: {parseados}");
}

#[test]
fn m49_fuzz_truncado_token_a_token() {
    // prefijos crecientes de un módulo VÁLIDO: cada truncamiento debe
    // sobrevivir (cortes a mitad de literal, de comentario, de string…)
    let completo = concat!(
        "-- banner con comentario\n",
        "module mz;\n",
        "unit m; -- metro\n",
        "type P = Decimal<8, 2>[m] where 0.00 .. 100.00;\n",
        "const K : Decimal<4, 2> = 1.50;\n",
        "function f(x : Decimal<8, 2>[m]) -> Decimal<8, 2>[m] is\n",
        "begin\n",
        "    let s = \"texto \\\"con\\\" escapes\n\";\n",
        "    return x * 2.00;\n",
        "end f;\n",
    );
    let bytes = completo.as_bytes();
    for corte in 0..bytes.len() {
        let src = String::from_utf8_lossy(&bytes[..corte]).into_owned();
        if let Ok(f1) = fmt_file(&src) {
            let f2 = fmt_file(&f1).expect("el prefijo canónico debía re-parsear");
            assert_eq!(f1, f2, "idempotente al corte {corte}");
        }
        let _ = parse_module(&src);
    }
}

// ═══ E. BENCHMARKS DEL ORÁCULO (camino a v1.0): el rendimiento MIDE ═════════

#[test]
fn m49_bench_oraculo_caida_ok() {
    // el bench M18 sobre el 28º cliente: ns/iter medidos, sin panic
    let caida = format!("{}/caida.aba", EX);
    let (ok, out, err) = cli(&[
        "--bench",
        caida.as_str(),
        "d_hi",
        "3",
    ]);
    assert!(ok, "bench debía correr: {}{}", out, err);
    assert!(out.contains("ns/iter") || err.contains("ns/iter"), "{} {}", out, err);
}

const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");

fn cli(args: &[&str]) -> (bool, String, String) {
    let out = std::process::Command::new(env!("CARGO_BIN_EXE_abada_checker"))
        .args(args)
        .output()
        .expect("invocar CLI");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}
