//! Batería M27: SERVIDOR DE LENGUAJE — el producto del checker, expuesto.
//!
//! El LSP (`abada_checker lsp`) habla JSON-RPC 2.0 sobre stdio con framing
//! `Content-Length` — SIN dependencias (parser y emisor JSON propios, como
//! `--diag=json`). Lo que publica no es nuevo: son los diagnósticos E0xxx
//! del checker con el span del lexer convertido a rango LSP (0-based), la
//! forma canónica de M26 como TextEdit de documento completo y los símbolos
//! del módulo.
//!
//! Los tests son E2E sobre el binario real: cada test arranca el servidor,
//! le habla por stdio EXACTAMENTE como lo haría un editor y afirma sobre
//! los mensajes que recibe. El servidor no tiene errores propios — si un
//! diagnóstico está mal, está mal el checker (y eso ya lo cubre el resto
//! de la suite).
//!
//! Frentes: A. handshake y ciclo de vida, B. diagnósticos publicados,
//! C. la forma canónica como servicio, D. símbolos y deps desde disco.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const EX: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../examples");
const TIMEOUT: Duration = Duration::from_secs(60);

// ─── El cliente de pruebas: un editor mínimo ─────────────────────────────────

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

    /// Recibe el siguiente mensaje (con tope de tiempo: un servidor colgado
    /// es un fallo de test, no un ciclo infinito).
    fn recibir(&self) -> String {
        match self.rx.recv_timeout(TIMEOUT) {
            Ok(m) => m,
            Err(RecvTimeoutError::Timeout) => panic!("timeout esperando mensaje del servidor LSP"),
            Err(RecvTimeoutError::Disconnected) => panic!("el servidor LSP murió"),
        }
    }

    /// Recibe hasta encontrar un mensaje que contenga `contiene`.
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

    fn cambiar(&mut self, uri: &str, texto: &str, version: i64) {
        self.notificar(
            "textDocument/didChange",
            &format!(
                "{{\"textDocument\":{{\"uri\":\"{}\",\"version\":{}}},\"contentChanges\":[{{\"text\":\"{}\"}}]}}",
                uri,
                version,
                esc(texto)
            ),
        );
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // ciclo de vida limpio: exit cierra el servidor
        let cuerpo = "{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}";
        let _ = write!(self.stdin, "Content-Length: {}\r\n\r\n{}", cuerpo.len(), cuerpo);
        let _ = self.stdin.flush();
        let _ = self.child.wait();
    }
}

/// Lee UN mensaje framed del stdout del servidor (espejo del lado servidor).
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

// ─── A. Handshake y ciclo de vida ────────────────────────────────────────────

#[test]
fn m27_inicializa_con_capacidades() {
    let mut ed = Editor::arrancar();
    let resp = ed.inicializar();
    assert!(resp.contains("\"id\":1"), "eco del id: {}", resp);
    assert!(resp.contains("\"textDocumentSync\":1"), "sync FULL: {}", resp);
    assert!(
        resp.contains("\"documentFormattingProvider\":true"),
        "formatting M26: {}",
        resp
    );
    assert!(resp.contains("\"documentSymbolProvider\":true"), "símbolos: {}", resp);
    assert!(resp.contains("\"positionEncoding\":\"utf-16\""), "{}", resp);
    assert!(resp.contains("abada_checker"), "serverInfo: {}", resp);
}

#[test]
fn m27_metodo_desconocido_es_error_protocolo() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    // hover ya EXISTE (M28) — el desconocido de turno es rename
    ed.pedir(7, "textDocument/rename", "{\"textDocument\":{\"uri\":\"file:///x.aba\"},\"position\":{\"line\":0,\"character\":0},\"newName\":\"y\"}");
    let resp = ed.recibir_hasta("\"id\":7");
    assert!(resp.contains("\"code\":-32601"), "método no implementado: {}", resp);
}

#[test]
fn m27_shutdown_y_exit_limpio() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.pedir(9, "shutdown", "null");
    let resp = ed.recibir_hasta("\"id\":9");
    assert!(resp.contains("\"result\":null"), "shutdown: {}", resp);
    let cuerpo = "{\"jsonrpc\":\"2.0\",\"method\":\"exit\"}";
    ed.enviar(cuerpo);
    // el servidor debe SALIR (0 tras shutdown) — lo probamos por EOF del canal
    loop {
        match ed.rx.recv_timeout(TIMEOUT) {
            Ok(_) => {} // (no esperamos más mensajes, pero si llegan, seguir)
            Err(RecvTimeoutError::Disconnected) => break, // hilo lector murió: EOF
            Err(RecvTimeoutError::Timeout) => panic!("el servidor no salió tras exit"),
        }
    }
    let _ = ed.child.wait();
}

// ─── B. Diagnósticos publicados ──────────────────────────────────────────────

const FONTE_E0900: &str = "module demo;\nfunction  f( -> Decimal<4, 2> is\nbegin\nend f;\n";

#[test]
fn m27_error_de_parse_con_rango_lsp() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m27_parse.aba", FONTE_E0900);
    let pub1 = ed.recibir_hasta("publishDiagnostics");
    assert!(pub1.contains("\"code\":\"E0900\""), "código del parser: {}", pub1);
    // span del lexer 1-based, línea 2 → LSP 0-based línea 1
    assert!(pub1.contains("\"start\":{\"line\":1"), "línea 0-based: {}", pub1);
    assert!(pub1.contains("\"severity\":1"), "error: {}", pub1);
    assert!(pub1.contains("\"source\":\"abada_checker\""), "{}", pub1);
}

#[test]
fn m27_diagnostico_semantico_e0501() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    // módulo SIN imports (buffer sin archivo en disco) y SIN necesidad de
    // hermanos: la semántica del checker corre en memoria.
    let fuente = "module demo;\ntype T = Decimal<4, 2> where 0.0 .. 100.0;\nfunction f(x : T) -> T is\nbegin\n    let y = x + x;\n    return y;\nend f;\n";
    ed.abrir("file:///tmp/m27_semantico.aba", fuente);
    let pub1 = ed.recibir_hasta("E0501");
    // `return y` está en la línea 6 del archivo → 0-based 5
    assert!(pub1.contains("\"start\":{\"line\":5"), "línea del return: {}", pub1);
    assert!(pub1.contains("ayuda:"), "la ayuda viaja en el mensaje: {}", pub1);
}

#[test]
fn m27_did_change_republica_limpio() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m27_cambia.aba", FONTE_E0900);
    let pub1 = ed.recibir_hasta("E0900");
    assert!(pub1.contains("\"version\":1"), "{}", pub1);
    // el editor arregla el buffer → el servidor Republica VACÍO (limpia)
    ed.cambiar("file:///tmp/m27_cambia.aba", "module demo;\n", 2);
    let pub2 = ed.recibir_hasta("\"diagnostics\":[]");
    assert!(pub2.contains("\"version\":2"), "versión del buffer: {}", pub2);
}

// ─── C. La forma canónica como servicio ──────────────────────────────────────

const FONTE_DESORDENADA: &str = "module  demo;\nfunction  f( x:Decimal<4,2> )->Decimal<4, 2> is\nbegin\nreturn  x ;\nend f;\n";

#[test]
fn m27_formatting_devuelve_la_forma_canonica() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m27_fmt.aba", FONTE_DESORDENADA);
    let _ = ed.recibir_hasta("publishDiagnostics"); // (sin diags o con ellos: igual)
    ed.pedir(
        3,
        "textDocument/formatting",
        "{\"textDocument\":{\"uri\":\"file:///tmp/m27_fmt.aba\"},\"options\":{\"tabSize\":4}}",
    );
    let resp = ed.recibir_hasta("\"newText\"");
    assert!(
        resp.contains(r#"module demo;\n\nfunction f(x : Decimal<4, 2>) -> Decimal<4, 2> is"#),
        "forma canónica M26: {}",
        resp
    );
    assert!(resp.contains(r#"return x;"#), "espaciado ` op `: {}", resp);
    assert!(resp.contains("\"line\":0,\"character\":0"), "rango desde el inicio: {}", resp);
}

#[test]
fn m27_formatting_en_buffer_roto_es_null() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m27_fmt_roto.aba", FONTE_E0900);
    let _ = ed.recibir_hasta("E0900");
    ed.pedir(
        4,
        "textDocument/formatting",
        "{\"textDocument\":{\"uri\":\"file:///tmp/m27_fmt_roto.aba\"},\"options\":{\"tabSize\":4}}",
    );
    let resp = ed.recibir_hasta("\"id\":4");
    assert!(resp.contains("\"result\":null"), "sin texto canónico: {}", resp);
}

// ─── D. Símbolos y dependencias desde disco ──────────────────────────────────

#[test]
fn m27_document_symbol_funciones() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    let fuente = "module demo;\nfunction uno() -> Decimal<4, 2> is\nbegin\n    return 1.0;\nend uno;\nfunction dos(x : Decimal<4, 2>) -> Decimal<4, 2> is\nbegin\n    return x;\nend dos;\n";
    ed.abrir("file:///tmp/m27_syms.aba", fuente);
    let _ = ed.recibir_hasta("publishDiagnostics");
    ed.pedir(5, "textDocument/documentSymbol", "{\"textDocument\":{\"uri\":\"file:///tmp/m27_syms.aba\"}}");
    let resp = ed.recibir_hasta("\"kind\":12");
    assert!(resp.contains("\"name\":\"uno\""), "{}", resp);
    assert!(resp.contains("\"name\":\"dos\""), "{}", resp);
    assert!(resp.contains("\"selectionRange\""), "{}", resp);
}

#[test]
fn m27_deps_locales_desde_disco() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    // el buffer COINCIDE con el archivo real (cliente + statslib de hermano):
    // la clausura se descubre desde el directorio del URI en disco.
    let src = std::fs::read_to_string(format!("{}/cliente.aba", EX)).expect("leer cliente.aba");
    let uri = format!("file://{}/cliente.aba", EX.replace('\\', "/"));
    ed.abrir(&uri, &src);
    let pub1 = ed.recibir_hasta("publishDiagnostics");
    assert!(
        pub1.contains("\"diagnostics\":[]"),
        "cliente.aba verificaba en disco y debía verificar en el buffer: {}",
        pub1
    );
}
