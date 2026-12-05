//! Batería M48: las TRES fronteras de ARQUITECTURA §6 a la vez.
//!
//! * TRIVIA del lexer en el AST — el formatter conserva los comentarios `--`
//!   en su posición relativa (completos de línea antes del ítem; al final de
//!   la línea cuando comparten línea con una decl/sentencia de una línea) y
//!   es IDEMPOTENTE byte a byte: fmt(fmt_file(x)) == fmt_file(x) sobre TODO
//!   el corpus (examples/ + stdlib/) y el round-trip re-parsea a la MISMA
//!   estructura (los comentarios son trivia: no cambian el significado).
//!   El AST porta el span del módulo y de unit/type/const (las notas se
//!   emiten ANTES de la línea de su decl).
//! * LSP con scopes de referencia reales — documentSymbol lista TODAS las
//!   decls (unit→Struct 23, type→Interface 11, const→Constant 14,
//!   function→Function 12); semanticTokens/full con la leyenda completa
//!   (keyword 14, type 1, function 9, variable 8, parameter 7, number 13,
//!   string 12, comment 16) y los comentarios DENTRO de los tokens;
//!   documentHighlight POR SCOPE (el param `x` de f NO se resalta dentro de
//!   g; un `let` resalta desde su decl); definition de la ROM apunta al
//!   ARCHIVO REAL stdlib/*.aba en disco (ya no null).
//! * `texto(e1, …)` — composición de texto EXACTA que produce una cadena de
//!   frontera (CStr) con el MISMO render de M44 (Val::show / aba_txt_*): el
//!   C emitido (gcc) es ESPEJO byte a byte del intérprete; un flotante
//!   Approx dentro del texto → E9990 (la misma familia honesta que print).
//!
//! E2E sobre el binario real (el editor mínimo de m27–m29).

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const TIMEOUT: Duration = Duration::from_secs(60);
const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
const STD: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/stdlib");

use abada_checker::lang::fmt::strip_spans;
use abada_checker::syntax::parse_module;

// ═══ A. EL FORMATTER CONSERVA LA TRIVIA Y ES IDEMPOTENTE ════════════════════

const CON_COMENTARIOS: &str = concat!(
    "-- ═══ cabecera del módulo ═══\n",
    "-- la segunda línea del banner\n",
    "module prueba;\n",
    "\n",
    "unit m;           -- metro\n",
    "unit s = sec;     -- segundo\n",
    "\n",
    "-- una nota antes del tipo\n",
    "type Vel = Decimal<8, 2>[m/s] where 0.00 .. 300.00;  -- velocidad\n",
    "type Gravedad = Decimal<8, 2>[m/s^2] where 0.00 .. 99.99;\n",
    "\n",
    "const G : Gravedad = 9.81;\n",
    "\n",
    "-- caída libre: el workbench mínimo\n",
    "function caida(t : Decimal<8, 2>[s]) -> Decimal<9, 2>[m] is\n",
    "begin\n",
    "    -- la física: d = ½·g·t²\n",
    "    let t2 = t * t;          -- s²\n",
    "    return (G * t2) * 0.5;   -- m\n",
    "end caida;\n",
);

fn fmt_file(src: &str) -> String {
    abada_checker::tools::fmt::fmt_file(src).expect("fmt_file debía parsear")
}

#[test]
fn m48_fmt_conserva_comentarios_en_su_posicion() {
    let out = fmt_file(CON_COMENTARIOS);
    // el banner COMPLETO antes de `module`
    assert!(out.starts_with("-- ═══ cabecera del módulo ═══\n-- la segunda línea del banner\nmodule prueba;\n"),
        "el banner completo precede al módulo: {}", out);
    // los trailing comparten línea con su decl
    assert!(out.contains("unit m; -- metro\n"), "trailing del unit: {}", out);
    assert!(out.contains("unit s = sec; -- segundo\n"), "trailing del 2º unit: {}", out);
    // la nota completa ANTES del type, el trailing en la misma línea
    assert!(out.contains("-- una nota antes del tipo\ntype Vel = Decimal<8, 2>[m / s] where 0.00 .. 300.00; -- velocidad\n"),
        "nota antes del type + trailing: {}", out);
    // el comentario del CUERPO dentro de la función
    assert!(out.contains("begin\n    -- la física: d = ½·g·t²\n    let t2 = t * t; -- s²\n"),
        "comentario dentro del cuerpo: {}", out);
    // el orden: la nota de la función ANTES de su decl (no después del const)
    let ip = out.find("-- caída libre").expect("nota de la función");
    let ifn = out.find("function caida").expect("decl de la función");
    assert!(ip < ifn, "la nota precede a la decl de la función: {}", out);
}

#[test]
fn m48_fmt_es_idempotente_byte_a_byte() {
    let o1 = fmt_file(CON_COMENTARIOS);
    let o2 = fmt_file(&o1);
    assert_eq!(o1, o2, "fmt(fmt(x)) == fmt(x) BYTE A BYTE");
}

#[test]
fn m48_fmt_idempotente_en_todo_el_corpus() {
    let mut revisados = 0usize;
    for dir in [EX, STD] {
        let mut archivos: Vec<_> = std::fs::read_dir(dir)
            .expect("corpus presente")
            .filter_map(|e| {
                let p = e.expect("entrada").path();
                if p.extension().and_then(|x| x.to_str()) == Some("aba") {
                    Some(p)
                } else {
                    None
                }
            })
            .collect();
        archivos.sort();
        for p in archivos {
            let src = std::fs::read_to_string(&p).expect("leer fuente");
            let o1 = fmt_file(&src);
            let o2 = fmt_file(&o1);
            assert_eq!(
                o1, o2,
                "fmt(fmt({})) == fmt({}) byte a byte",
                p.display(),
                p.display()
            );
            // round-trip estructural: los comentarios no cambian el AST
            let a = parse_module(&src).expect("el original debía parsear");
            let b = parse_module(&o1).expect("la forma canónica debía parsear");
            let mut a = a;
            let mut b = b;
            strip_spans(&mut a);
            strip_spans(&mut b);
            assert_eq!(
                format!("{:?}", a),
                format!("{:?}", b),
                "parse(fmt({})) == parse({}) — la trivia es trivia",
                p.display(),
                p.display()
            );
            revisados += 1;
        }
    }
    assert!(revisados >= 15, "el corpus completo debía revisarse: {}", revisados);
}

// ═══ B. LSP: documentSymbol / semanticTokens / scopes / ROM ═════════════════

// ─── El editor mínimo (mismo harness de m27–m29) ────────────────────────────

struct Editor {
    #[allow(dead_code)]
    child: Child,
    stdin: ChildStdin,
    rx: Receiver<String>,
}

impl Editor {
    fn arrancar() -> Editor {
        let mut child = Command::new(BIN)
            .arg("lsp")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .expect("arrancar abada_checker lsp");
        let stdout = child.stdout.take().expect("stdout");
        let stdin = child.stdin.take().expect("stdin");
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            let mut r = BufReader::new(stdout);
            while let Some(m) = leer_mensaje(&mut r) {
                if tx.send(m).is_err() {
                    break;
                }
            }
        });
        Editor { child, stdin, rx }
    }

    fn enviar(&mut self, cuerpo: &str) {
        write!(self.stdin, "Content-Length: {}\r\n\r\n{}", cuerpo.len(), cuerpo)
            .expect("escribir al servidor");
        self.stdin.flush().expect("flush");
    }

    fn pedir(&mut self, id: u32, metodo: &str, params: &str) {
        self.enviar(&format!(
            "{{\"jsonrpc\":\"2.0\",\"id\":{},\"method\":\"{}\",\"params\":{}}}",
            id, metodo, params
        ));
    }

    fn notificar(&mut self, metodo: &str, params: &str) {
        self.enviar(&format!(
            "{{\"jsonrpc\":\"2.0\",\"method\":\"{}\",\"params\":{}}}",
            metodo, params
        ));
    }

    fn recibir(&self) -> String {
        match self.rx.recv_timeout(TIMEOUT) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout) => panic!("timeout esperando mensaje del servidor LSP"),
            Err(RecvTimeoutError::Disconnected) => panic!("el servidor LSP murió"),
        }
    }

    fn recibir_hasta(&self, contiene: &str) -> String {
        loop {
            let m = self.recibir();
            if m.contains(contiene) {
                return m;
            }
        }
    }

    fn inicializar(&mut self) -> String {
        self.pedir(
            1,
            "initialize",
            "{\"processId\":null,\"rootUri\":null,\"capabilities\":{}}",
        );
        self.recibir_hasta("\"capabilities\"")
    }

    fn abrir(&mut self, uri: &str, texto: &str) {
        self.notificar(
            "textDocument/didOpen",
            &format!(
                "{{\"textDocument\":{{\"uri\":\"{}\",\"languageId\":\"abada\",\"version\":1,\"text\":\"{}\"}}}}",
                uri,
                esc(texto)
            ),
        );
    }

    fn definition(&mut self, id: u32, uri: &str, linea: u32, caracter: u32) -> String {
        self.pedir(
            id,
            "textDocument/definition",
            &format!(
                "{{\"textDocument\":{{\"uri\":\"{}\"}},\"position\":{{\"line\":{},\"character\":{}}}}}",
                uri, linea, caracter
            ),
        );
        self.recibir_hasta(&format!("\"id\":{}", id))
    }

    fn symbols(&mut self, id: u32, uri: &str) -> String {
        self.pedir(
            id,
            "textDocument/documentSymbol",
            &format!("{{\"textDocument\":{{\"uri\":\"{}\"}}}}", uri),
        );
        self.recibir_hasta(&format!("\"id\":{}", id))
    }

    fn sem_tokens(&mut self, id: u32, uri: &str) -> String {
        self.pedir(
            id,
            "textDocument/semanticTokens/full",
            &format!("{{\"textDocument\":{{\"uri\":\"{}\"}}}}", uri),
        );
        self.recibir_hasta(&format!("\"id\":{}", id))
    }

    fn highlight(&mut self, id: u32, uri: &str, linea: u32, caracter: u32) -> String {
        self.pedir(
            id,
            "textDocument/documentHighlight",
            &format!(
                "{{\"textDocument\":{{\"uri\":\"{}\"}},\"position\":{{\"line\":{},\"character\":{}}}}}",
                uri, linea, caracter
            ),
        );
        self.recibir_hasta(&format!("\"id\":{}", id))
    }
}

fn leer_mensaje(r: &mut dyn BufRead) -> Option<String> {
    let mut len: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = r.read_line(&mut line).ok()?;
        if n == 0 {
            return None;
        }
        let t = line.trim_end();
        if t.is_empty() {
            break;
        }
        if let Some(v) = t.strip_prefix("Content-Length:") {
            len = v.trim().parse::<usize>().ok();
        }
    }
    let mut buf = vec![0u8; len?];
    r.read_exact(&mut buf).ok()?;
    Some(String::from_utf8_lossy(&buf).into_owned())
}

fn esc(s: &str) -> String {
    s.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
}

/// Posición 0-based del PRIMER carácter de la `ocurrencia`-ésima aguja.
fn pos_de(src: &str, aguja: &str, ocurrencia: usize) -> (u32, u32) {
    let mut start = 0usize;
    let mut idx = 0usize;
    for _ in 0..=ocurrencia {
        let p = src[start..].find(aguja).expect("la aguja debía existir");
        idx = start + p;
        start = idx + aguja.len();
    }
    let line = src[..idx].matches('\n').count() as u32;
    let col = idx - src[..idx].rfind('\n').map(|p| p + 1).unwrap_or(0);
    (line, col as u32)
}

// concat! (NO `\` de continuación: Rust se come la SANGRÍA — hallazgo M29)
const FUENTE: &str = concat!(
    "-- banner del módulo de scopes\n",
    "module mscopes;\n",
    "\n",
    "unit m;                        -- metro\n",
    "type Peso = Decimal<6, 3>[kg] where 0.000 .. 500.000;\n",
    "const LIM : Peso = 75.000;     -- el límite del workbench\n",
    "\n",
    "function f(x : Peso) -> Peso is\n",
    "begin\n",
    "    let y = x + x;\n",
    "    return y;\n",
    "end f;\n",
    "\n",
    "function g() -> Peso is\n",
    "begin\n",
    "    let x = 75.000;\n",
    "    return x;\n",
    "end g;\n",
);

#[test]
fn m48_document_symbol_todas_las_decls() {
    let mut ed = Editor::arrancar();
    let caps = ed.inicializar();
    assert!(
        caps.contains("\"documentSymbolProvider\":true"),
        "símbolos: {}",
        caps
    );
    ed.abrir("file:///tmp/m48_syms.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    let resp = ed.symbols(5, "file:///tmp/m48_syms.aba");
    // unit → Struct(23)
    assert!(
        resp.contains("\"name\":\"m\",\"kind\":23"),
        "unit → Struct(23): {}",
        resp
    );
    // type → Interface(11)
    assert!(
        resp.contains("\"name\":\"Peso\",\"kind\":11"),
        "type → Interface(11): {}",
        resp
    );
    // const → Constant(14)
    assert!(
        resp.contains("\"name\":\"LIM\",\"kind\":14"),
        "const → Constant(14): {}",
        resp
    );
    // function → Function(12), con selectionRange
    assert!(
        resp.contains("\"name\":\"f\",\"kind\":12") && resp.contains("\"name\":\"g\",\"kind\":12"),
        "funciones: {}",
        resp
    );
    assert!(resp.contains("\"selectionRange\""), "selectionRange: {}", resp);
}

#[test]
fn m48_semantic_tokens_leyenda_completa_con_comentarios() {
    let mut ed = Editor::arrancar();
    let caps = ed.inicializar();
    // la leyenda se anuncia en initialize
    assert!(
        caps.contains("\"semanticTokensProvider\"") && caps.contains("\"comment\""),
        "leyenda anunciada: {}",
        caps
    );
    ed.abrir("file:///tmp/m48_sem.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    let resp = ed.sem_tokens(6, "file:///tmp/m48_sem.aba");
    let data = decodificar(&resp);
    // decodifica el delta-encoding a (linea, col, len, tipo) absolutos
    let mut hay_comment = false;
    let mut hay_number = false;
    let mut hay_param = false;
    let mut hay_function = false;
    let mut hay_type = false;
    let mut hay_keyword = false;
    for (_l, _c, _len, tt) in &data {
        match tt {
            16 => hay_comment = true,   // comment — ¡la trivia es código!
            13 => hay_number = true,    // 75.000
            7 => hay_param = true,      // x : Peso
            9 => hay_function = true,   // f / g
            1 => hay_type = true,       // unit m / type Peso
            14 => hay_keyword = true,   // unit/type/const/function…
            _ => {}
        }
    }
    assert!(hay_comment, "comentario(16) presente: {}", resp);
    assert!(hay_number, "number(13) presente: {}", resp);
    assert!(hay_param, "parameter(7) presente: {}", resp);
    assert!(hay_function, "function(9) presente: {}", resp);
    assert!(hay_type, "type(1) presente: {}", resp);
    assert!(hay_keyword, "keyword(14) presente: {}", resp);
    // el banner (línea 0) es comment
    assert!(
        data.iter().any(|(l, _c, _len, tt)| *l == 0 && *tt == 16),
        "el banner de la línea 0 es comment: {}",
        resp
    );
    // el número del const está en la línea del const (línea 5, 0-based)
    assert!(
        data.iter().any(|(l, _c, _len, tt)| *l == 5 && *tt == 13),
        "75.000 es number en la línea del const: {}",
        resp
    );
}

/// Extrae y decodifica `"data":[…]` de semanticTokens → [(line, col, len, type)].
fn decodificar(resp: &str) -> Vec<(u32, u32, u32, u32)> {
    let i = resp.find("\"data\":[").expect("data presente");
    let j = resp[i..].find(']').expect("data cierra") + i;
    let nums: Vec<u32> = resp[i + 8..j]
        .split(',')
        .filter_map(|x| x.trim().parse::<u32>().ok())
        .collect();
    let mut out = Vec::new();
    let (mut pl, mut pc) = (0u32, 0u32);
    for chunk in nums.chunks(5) {
        let (dl, dc, len, tt, _mod) = (chunk[0], chunk[1], chunk[2], chunk[3], chunk[4]);
        let l = pl + dl;
        let c = if dl == 0 { pc + dc } else { dc };
        out.push((l, c, len, tt));
        (pl, pc) = (l, c);
    }
    out
}

#[test]
fn m48_highlight_por_scope_no_cruza_funciones() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m48_hl.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    // el param `x` de f: decl + 2 usos = 3 — y NO los 2 `x` de g (scope real;
    // el resaltado léxico de v0.5 habría dado 5)
    let (lf, cf) = pos_de(FUENTE, "x : Peso", 0);
    let rf = ed.highlight(7, "file:///tmp/m48_hl.aba", lf, cf);
    assert_eq!(
        rf.matches("\"kind\":1").count(),
        3,
        "el param x de f resalta SOLO su scope: {}",
        rf
    );
    // el `let x` de g: decl + uso = 2 — y NO los 3 de f
    let (lg, cg) = pos_de(FUENTE, "x = 75.000", 0);
    let rg = ed.highlight(8, "file:///tmp/m48_hl.aba", lg, cg);
    assert_eq!(
        rg.matches("\"kind\":1").count(),
        2,
        "el let x de g resalta SOLO su scope: {}",
        rg
    );
}

#[test]
fn m48_definition_rom_apunta_al_archivo_real() {
    const ROM_SRC: &str = concat!(
        "module mrom;\n",
        "import std.stat.*;\n",
        "\n",
        "function usa(x : Decimal<4, 2>) -> Decimal<4, 2> is\n",
        "begin\n",
        "    return mediana(x);\n",
        "end usa;\n",
    );
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m48_rom.aba", ROM_SRC);
    let _ = ed.recibir_hasta("publishDiagnostics");
    let (l, c) = pos_de(ROM_SRC, "mediana", 0);
    let resp = ed.definition(9, "file:///tmp/m48_rom.aba", l, c);
    assert!(
        resp.contains("stdlib/stat.aba") && !resp.contains("\"result\":null"),
        "go-to-def de la ROM → el archivo REAL stdlib/stat.aba: {}",
        resp
    );
}

// ═══ C. texto(): COMPOSICIÓN DE TEXTO EXACTA ════════════════════════════════

const TEXTO_SRC: &str = concat!(
    "module mtexto;\n",
    "\n",
    "export function linea(g : Decimal<4, 2>) -> Decimal<4, 2> is\n",
    "begin\n",
    "    print(texto(\"g = \", g, \" m/s2\"));\n",
    "    return g;\n",
    "end linea;\n",
    "\n",
    "export function informe() -> Decimal<0, 0> is\n",
    "begin\n",
    "    let r = 1.50..3.00;\n",
    "    print(texto(\"iv = \", r, \" ancho = \", r'width));\n",
    "    print(texto(\"mat = \", [1.00, 2.00; 3.00, 4.00]));\n",
    "    return 0;\n",
    "end informe;\n",
    "\n",
    "export function canal() -> Decimal<4, 2> is\n",
    "begin\n",
    "    print(texto(\"canal = \", checked(2.50), \" bool = \", true, \" n = \", 42));\n",
    "    return 2.50;\n",
    "end canal;\n",
    "\n",
    "export function anidada() -> Decimal<0, 0> is\n",
    "begin\n",
    "    print(texto(texto(\"[\", 1.25, \"]\"), \" + \", texto(\"[\", 2.50, \"]\")));\n",
    "    return 0;\n",
    "end anidada;\n",
);

fn cli(args: &[&str]) -> (bool, String, String) {
    let out = Command::new(BIN).args(args).output().expect("invocar CLI");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&out.stderr).into_owned(),
    )
}

#[test]
fn m48_texto_oraculos_exactos() {
    let f = std::env::temp_dir().join("m48_texto_a.aba");
    let f = f.to_str().unwrap();
    std::fs::write(f, TEXTO_SRC).expect("escribir fuente");
    // la composición es EXACTA: los decimales a su escala, sin suciedad binaria
    let (ok, out, err) = cli(&["--exec", f, "linea", "[9.81]"]);
    assert!(ok, "linea debía correr: {}{}", out, err);
    assert_eq!(
        out.lines().next().expect("primera línea"),
        "g = 9.81 m/s2",
        "el oráculo de la composición: {:?}",
        out
    );
    // los renders canónicos de M44 dentro del texto: iv/width/mat
    let (ok2, out2, err2) = cli(&["--exec", f, "informe", "[]"]);
    assert!(ok2, "informe debía correr: {}{}", out2, err2);
    let ls: Vec<&str> = out2.lines().collect();
    assert!(
        ls.contains(&"iv = 1.50..3.00 ancho = 1.50"),
        "intervalo en el texto: {:?}",
        out2
    );
    assert!(
        ls.contains(&"mat = [1.00, 2.00; 3.00, 4.00]"),
        "matriz en el texto: {:?}",
        out2
    );
    // el render del canal: Ok(2.50), bool y entero en su canónica
    let (ok3, out3, err3) = cli(&["--exec", f, "canal", "[]"]);
    assert!(ok3, "canal debía correr: {}{}", out3, err3);
    assert!(
        out3.lines().any(|l| l == "canal = Ok(2.50) bool = true n = 42"),
        "canal/bool/entero en el texto: {:?}",
        out3
    );
    // anidada: el resultado de un texto entra como argumento de otro
    let (ok4, out4, err4) = cli(&["--exec", f, "anidada", "[]"]);
    assert!(ok4, "anidada debía correr: {}{}", out4, err4);
    assert_eq!(
        out4.lines().next().expect("primera línea"),
        "[1.25] + [2.50]",
        "texto de texto: {:?}",
        out4
    );
}

#[test]
fn m48_texto_flotante_approx_es_e9990() {
    const MALO: &str = concat!(
        "module mmalo;\n",
        "function malo() -> CStr is\n",
        "begin\n",
        "    return texto(\"x = \", 2.0f64);\n",
        "end malo;\n",
    );
    let f = std::env::temp_dir().join("m48_texto_malo.aba");
    let f = f.to_str().unwrap();
    std::fs::write(f, MALO).expect("escribir");
    let (ok, _out, err) = cli(&["--exec", f, "malo", "[]"]);
    assert!(!ok, "texto de flotante Approx debía fallar");
    assert!(err.contains("E9990"), "E9990 honesto: {}", err);
}

#[test]
fn m48_texto_espejo_gcc_byte_a_byte() {
    // el C emitido dice LO MISMO que el intérprete, byte a byte (gcc):
    // cada función IMPRIME su composición; el C segment == el stdout del
    // intérprete SIN la línea final del valor de retorno (--exec la añade).
    let f = std::env::temp_dir().join("m48_texto_b.aba");
    let f = f.to_str().unwrap();
    std::fs::write(f, TEXTO_SRC).expect("escribir fuente");
    let dir = std::env::temp_dir().join(format!("aba_m48_c_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let (ok_emit, _so, se) = cli(&["--emit-c", f, dir.to_str().expect("ruta")]);
    assert!(ok_emit, "emit-c falló: {}", se);
    let mut driver = String::from("#include <stdio.h>\n#include \"mtexto.h\"\nint main(void) {\n");
    for (name, args) in [("linea", "(981)"), ("informe", "()"), ("canal", "()"), ("anidada", "()")] {
        driver.push_str(&format!(
            "    printf(\"###{}\\n\"); abada_mtexto_{}{};\n",
            name, name, args
        ));
    }
    driver.push_str("    return 0;\n}\n");
    std::fs::write(dir.join("main.c"), driver).expect("driver");
    let bpath = dir.join("prog");
    let comp = Command::new("cc")
        .arg(dir.join("mtexto.c"))
        .arg(dir.join("main.c"))
        .arg("-I")
        .arg(&dir)
        .arg("-lm")
        .arg("-o")
        .arg(&bpath)
        .output()
        .expect("invocar cc");
    assert!(
        comp.status.success(),
        "el C de salida debe compilar y enlazar (-lm): {}",
        String::from_utf8_lossy(&comp.stderr)
    );
    let run = Command::new(&bpath).output().expect("correr el C");
    let c_out = String::from_utf8_lossy(&run.stdout).replace("\r\n", "\n");
    for (name, args) in [("linea", "[9.81]"), ("informe", "[]"), ("canal", "[]"), ("anidada", "[]")] {
        let (ok, out, err) = cli(&["--exec", f, name, args]);
        assert!(ok, "--exec {} debía correr: {}{}", name, out, err);
        // el stdout del intérprete SIN la línea del valor de retorno
        let mut ls: Vec<&str> = out.lines().collect();
        ls.pop(); // el println del retorno (--exec solo)
        let seg_r = ls.join("\n");
        let marca = format!("###{}\n", name);
        let seg_c = c_out
            .split(&marca)
            .nth(1)
            .unwrap_or("")
            .split("###")
            .next()
            .unwrap_or("")
            .trim_end_matches('\n')
            .to_string();
        assert_eq!(seg_r, seg_c, "ESPEJO byte a byte de {}", name);
    }
}
