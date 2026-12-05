//! Batería M29: DEFINICIÓN + RESALTADO + RE-PUBLICACIÓN — la línea del
//! editor del marquee queda completa.
//!
//! * `textDocument/definition` → Location o null. Orden de resolución (el
//!   MISMO del nombre en el checker): binding local (param/let/var de la
//!   función que encierra) → función local → función de un HERMANO (salta
//!   al archivo en disco — el dep ya viene parseado con su path en la
//!   clausura de `link::clausura_de`) → decl de type/unit/const (el token
//!   Ident que sigue a Kw(Type|Unit|Const) en la misma línea) → null. La
//!   ROM no tiene archivo: `std.*` vive embebido, `definition` → null.
//!   Los spans de las declaraciones apuntan al KEYWORD — el rango devuelto
//!   es el del TOKEN del nombre (primer Ident en o después de la línea de
//!   la decl).
//! * `textDocument/documentHighlight` → TODAS las ocurrencias del
//!   identificador bajo el cursor, kind 1 (Text): resaltado LÉXICO y
//!   honesto — el checker no construye un mapa de referencias (v0.5 con
//!   scopes reales). Sobre un keyword → `[]`.
//! * `workspace/didChangeWatchedFiles` → re-publica los diagnósticos de
//!   TODO lo abierto: la clausura se re-descubre desde el DISCO en cada
//!   pase, así que un hermano que cambia rompe (o arregla) el buffer
//!   abierto aunque el editor no lo haya tocado.
//!
//! E2E sobre el binario real (el editor mínimo de m27/m28).

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const TIMEOUT: Duration = Duration::from_secs(60);

// ─── El editor mínimo (mismo harness de m27/m28) ─────────────────────────────

struct Editor {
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

impl Drop for Editor {
    fn drop(&mut self) {
        let cuerpo = "{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}";
        let _ = write!(self.stdin, "Content-Length: {}\r\n\r\n{}", cuerpo.len(), cuerpo);
        let _ = self.stdin.flush();
        let _ = self.child.wait();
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

// concat! (NO `\` de continuación: Rust se come la SANGRÍA de la línea
// siguiente y las posiciones esperadas se desplazan — hallazgo M29)
const FUENTE: &str = concat!(
    "module demo;\n",
    "import std.stat.*;\n",
    "unit kg;\n",
    "type Peso = Decimal<8, 3>[kg] where 0.0 .. 500.000;\n",
    "const LIMITE : Peso = 99.990;\n",
    "function f(x : Peso) -> Peso is\n",
    "begin\n",
    "    let y = x + x;\n",
    "    return mediana(Matrix<1, 1, Peso>([y]));\n",
    "end f;\n",
    "function g(w : Peso) -> Peso is\n",
    "begin\n",
    "    return f(w);\n",
    "end g;\n",
);

// ─── A. Definition ───────────────────────────────────────────────────────────

#[test]
fn m29_definition_funcion_local() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m29_local.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    // cursor sobre `f` en la LLAMADA `return f(w);`
    let (l, c) = pos_de(FUENTE, "f(w", 0);
    let resp = ed.definition(2, "file:///tmp/m29_local.aba", l, c);
    assert!(resp.contains("\"uri\":\"file:///tmp/m29_local.aba\""), "mismo documento: {}", resp);
    // la decl `function f` está en la línea 5 (0-based) y el token del
    // nombre `f` en el carácter 9 (después de `function `)
    assert!(
        resp.contains("\"start\":{\"line\":5,\"character\":9}"),
        "rango del TOKEN del nombre: {}",
        resp
    );
}

#[test]
fn m29_definition_salta_al_hermano() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    let dir = std::env::temp_dir().join(format!("aba_m29_def_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let helper = "module helper;\nexport function duplica(x : Decimal<4, 2>) -> Decimal<4, 2> is\nbegin\n    return x + x;\nend duplica;\n";
    let main = "module main;\nimport helper.*;\nfunction usa() -> Decimal<4, 2> is\nbegin\n    return duplica(2.50);\nend usa;\n";
    std::fs::write(dir.join("helper.aba"), helper).expect("escribir helper");
    std::fs::write(dir.join("main.aba"), main).expect("escribir main");
    let uri = format!("file://{}/main.aba", dir.display().to_string().replace('\\', "/"));
    ed.abrir(&uri, main);
    let _ = ed.recibir_hasta("publishDiagnostics");
    let (l, c) = pos_de(main, "duplica(2.50", 0);
    let resp = ed.definition(3, &uri, l, c);
    let esperado = format!("file://{}/helper.aba", dir.display().to_string().replace('\\', "/"));
    assert!(resp.contains(&esperado), "salta al ARCHIVO del hermano: {}", resp);
    // `export function duplica` en la línea 1 del helper, nombre en el
    // carácter 16 (después de `export function `)
    assert!(
        resp.contains("\"start\":{\"line\":1,\"character\":16}"),
        "rango en el archivo del hermano: {}",
        resp
    );
}

#[test]
fn m29_definition_rom_apunta_al_archivo_real() {
    // M48: la ROM ya no es null — el fuente std.* existe como ARCHIVO REAL
    // en disco (checker/stdlib/*.aba): la Location apunta a ese archivo.
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m29_rom.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    let (l, c) = pos_de(FUENTE, "mediana", 0);
    let resp = ed.definition(4, "file:///tmp/m29_rom.aba", l, c);
    assert!(
        resp.contains("stdlib/stat.aba"),
        "la ROM debe saltar al archivo real stdlib/stat.aba: {}",
        resp
    );
    assert!(!resp.contains("\"result\":null"), "la ROM ya no es null: {}", resp);
}

#[test]
fn m29_definition_binding_let_y_param() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m29_bind.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    // uso de `y` en el literal de matriz → el `let y`
    let (l, c) = pos_de(FUENTE, "y]));", 0);
    let resp = ed.definition(5, "file:///tmp/m29_bind.aba", l, c);
    assert!(
        resp.contains("\"start\":{\"line\":7,\"character\":8}"),
        "`let y` está en la línea 7, nombre en el carácter 8: {}",
        resp
    );
    // uso de `w` en `return f(w);` → el PARÁMETRO de g
    let (l2, c2) = pos_de(FUENTE, "f(w);", 0);
    let (l2, c2) = (l2, c2 + 2); // f=11, `(`=12, `w`=13: el carácter de `w`
    let resp2 = ed.definition(6, "file:///tmp/m29_bind.aba", l2, c2);
    assert!(
        resp2.contains("\"start\":{\"line\":10,\"character\":11}"),
        "el param `w` de g está en la línea 10, carácter 11: {}",
        resp2
    );
}

#[test]
fn m29_definition_type_unit_const() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m29_scope.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    // uso de `Peso` en la firma de g → la decl `type Peso` (línea 3, char 5)
    let (l, c) = pos_de(FUENTE, "Peso) -> Peso", 0);
    let resp = ed.definition(7, "file:///tmp/m29_scope.aba", l, c);
    assert!(resp.contains("\"start\":{\"line\":3,\"character\":5}"), "type: {}", resp);
    // uso de `kg` en el type → la decl `unit kg` (línea 2, char 5)
    let (l2, c2) = pos_de(FUENTE, "kg] where", 0);
    let resp2 = ed.definition(8, "file:///tmp/m29_scope.aba", l2, c2);
    assert!(resp2.contains("\"start\":{\"line\":2,\"character\":5}"), "unit: {}", resp2);
    // el const en su propia decl (línea 4, char 6)
    let (l3, c3) = pos_de(FUENTE, "LIMITE : Peso", 0);
    let resp3 = ed.definition(9, "file:///tmp/m29_scope.aba", l3, c3);
    assert!(resp3.contains("\"start\":{\"line\":4,\"character\":6}"), "const: {}", resp3);
}

// ─── B. DocumentHighlight ────────────────────────────────────────────────────

#[test]
fn m29_document_highlight_ocurrencias() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m29_hl.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    // `x` aparece 3 veces: el param y dos usos en `let y = x + x;`
    let (l, c) = pos_de(FUENTE, "x : Peso", 0);
    let resp = ed.highlight(10, "file:///tmp/m29_hl.aba", l, c);
    assert_eq!(
        resp.matches("\"kind\":1").count(),
        3,
        "todas las ocurrencias, kind 1 (léxico): {}",
        resp
    );
    assert!(resp.contains("\"start\":{\"line\":5,\"character\":11}"), "el param: {}", resp);
    assert!(resp.contains("\"start\":{\"line\":7,\"character\":12}"), "el primer uso: {}", resp);
}

#[test]
fn m29_document_highlight_keyword_es_vacio() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m29_hlkw.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    let (l, c) = pos_de(FUENTE, "let y", 0);
    let resp = ed.highlight(11, "file:///tmp/m29_hlkw.aba", l, c);
    assert!(resp.contains("\"result\":[]"), "un keyword no se resalta: {}", resp);
}

// ─── C. Re-publicación por cambio en disco ───────────────────────────────────

#[test]
fn m29_watch_republica_al_cambiar_hermano() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    let dir = std::env::temp_dir().join(format!("aba_m29_watch_{}", std::process::id()));
    std::fs::create_dir_all(&dir).expect("dir");
    let helper = "module helper;\nexport function duplica(x : Decimal<4, 2>) -> Decimal<4, 2> is\nbegin\n    return x + x;\nend duplica;\n";
    let main = "module main;\nimport helper.*;\nfunction usa() -> Decimal<4, 2> is\nbegin\n    let r = duplica(2.50);\n    return r;\nend usa;\n";
    std::fs::write(dir.join("helper.aba"), helper).expect("escribir helper");
    std::fs::write(dir.join("main.aba"), main).expect("escribir main");
    let uri = format!("file://{}/main.aba", dir.display().to_string().replace('\\', "/"));
    let helper_uri = format!("file://{}/helper.aba", dir.display().to_string().replace('\\', "/"));
    ed.abrir(&uri, main);
    let pub1 = ed.recibir_hasta("publishDiagnostics");
    assert!(pub1.contains("\"diagnostics\":[]"), "el buffer inicia limpio: {}", pub1);
    // el HERMANO cambia en disco (el editor no tocó el buffer): la firma
    // nueva rompe la llamada en el buffer abierto
    let helper2 = "module helper;\nexport function duplica(x : Matrix<3, 3, Decimal<4, 2>>) -> Decimal<4, 2> is\nbegin\n    return x[1, 1] + x[1, 1];\nend duplica;\n";
    std::fs::write(dir.join("helper.aba"), helper2).expect("reescribir helper");
    ed.notificar(
        "workspace/didChangeWatchedFiles",
        &format!("{{\"changes\":[{{\"uri\":\"{}\",\"type\":2}}]}}", helper_uri),
    );
    let pub2 = ed.recibir_hasta("publishDiagnostics");
    assert!(pub2.contains(&format!("\"uri\":\"{}\"", uri)), "re-publica el buffer ABIERTO: {}", pub2);
    assert!(
        !pub2.contains("\"diagnostics\":[]"),
        "el cambio del hermano rompe el buffer: {}",
        pub2
    );
}

// ─── D. Capacidades ──────────────────────────────────────────────────────────

#[test]
fn m29_capabilities_declara_definicion_y_resaltado() {
    let mut ed = Editor::arrancar();
    let resp = ed.inicializar();
    assert!(resp.contains("\"definitionProvider\":true"), "{}", resp);
    assert!(resp.contains("\"documentHighlightProvider\":true"), "{}", resp);
}
