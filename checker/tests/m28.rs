//! Batería M28: HOVER + COMPLETIONS — el editor ya no solo VE el producto,
//! lo EXPLICA.
//!
//! `textDocument/hover` responde con lo que el checker YA SABE, en el punto
//! del cursor: la firma completa de una función (local o de dependencia/ROM,
//! con genéricos y unidades resueltas), el tipo de un parámetro, un alias de
//! tipo, una unidad, una constante, y — lo más valioso — la firma INFERIDA
//! de un `let` sin anotación (dígitos, escala, unidades e intervalo
//! demostrado: el mismo conocimiento que E0501 muestra en sus notas, aquí
//! sin esperar al error). Un `let` sin anotación se re-infiere con el MISMO
//! FnCtx del checker (bindings en orden hasta la línea del cursor; solo
//! sentencias de nivel superior — v1). Los keywords de la gramática tienen
//! ayuda estática. Fuera de todo símbolo → null.
//!
//! `textDocument/completion` devuelve el module-scope del entorno (funciones
//! kind 3 — incluidas las de la ROM inyectada, tipos 22, constantes 21,
//! unidades 11) más los keywords de la gramática (14) y las envolturas de
//! rango (checked/saturate/assume).
//!
//! Resolución del token bajo el cursor: el LEXER (Tok::Ident/Kw con span
//! 1-based → 0-based LSP). `Tok::display()` viene en markdown (backticks) —
//! el hit-test usa el lexema pelado. E2E sobre el binario real, como m27.

use std::io::{BufRead, BufReader, Write};
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const TIMEOUT: Duration = Duration::from_secs(60);

// ─── El cliente de pruebas (el mismo editor mínimo de m27) ───────────────────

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

    fn hover(&mut self, id: u32, uri: &str, linea: u32, caracter: u32) -> String {
        self.pedir(
            id,
            "textDocument/hover",
            &format!(
                "{{\"textDocument\":{{\"uri\":\"{}\"}},\"position\":{{\"line\":{},\"character\":{}}}}}",
                uri, linea, caracter
            ),
        );
        self.recibir_hasta(&format!("\"id\":{}", id))
    }

    fn completar(&mut self, id: u32, uri: &str) -> String {
        self.pedir(
            id,
            "textDocument/completion",
            &format!("{{\"textDocument\":{{\"uri\":\"{}\"}}}}", uri),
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

/// Posición 0-based (línea, carácter) de la `ocurrencia`-ésima aguja —
/// apunta al PRIMER carácter del token (el hit-test del servidor parte ahí).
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

const FUENTE: &str = "module demo;\n\
import std.stat.*;\n\
unit kg;\n\
type Peso = Decimal<8, 3>[kg] where 0.0 .. 500.000;\n\
const LIMITE : Peso = 99.990;\n\
function f(x : Peso) -> Peso is\n\
begin\n\
    let y = x + x;\n\
    let z : Peso = y'round(3, half_even);\n\
    return mediana(Matrix<1, 1, Peso>([y]));\n\
end f;\n\
function g(w : Peso) -> Peso is\n\
begin\n\
    return f(w);\n\
end g;\n";

// ─── A. Hover: lo que el checker ya sabe ─────────────────────────────────────

#[test]
fn m28_hover_funcion_local_en_el_punto_de_llamada() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m28_local.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    let (l, c) = pos_de(FUENTE, "f(", 1); // occ 0 = decl, occ 1 = la llamada en g
    let resp = ed.hover(2, "file:///tmp/m28_local.aba", l, c);
    assert!(resp.contains("function f(x : Decimal<8, 3>[kg] where 0.000 .. 500.000) -> Decimal<8, 3>[kg] where 0.000 .. 500.000"),
        "firma completa resuelta: {}", resp);
    assert!(resp.contains("declarada en este módulo"), "origen: {}", resp);
}

#[test]
fn m28_hover_funcion_de_la_rom_con_genericos() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m28_rom.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    let (l, c) = pos_de(FUENTE, "mediana", 0);
    let resp = ed.hover(3, "file:///tmp/m28_rom.aba", l, c);
    assert!(resp.contains("export function mediana<C : Dim in 1..64>"), "{}", resp);
    assert!(resp.contains("Matrix<C, 1, Decimal<12, 6>>"), "genérico en la firma: {}", resp);
    assert!(resp.contains("de una dependencia importada"), "origen: {}", resp);
}

#[test]
fn m28_hover_let_sin_anotacion_muestra_la_firma_inferida() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m28_infer.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    // hover sobre la VARIABLE en su uso (línea del `return`): la binding
    // debe estar viva y su firma inferida disponible
    let (l, c) = pos_de(FUENTE, "y]));", 0);
    let resp = ed.hover(4, "file:///tmp/m28_infer.aba", l, c);
    // y = x + x con x : Decimal<8, 3> [0.000 .. 500.000] → Decimal<9, 3>
    // (presupuesto de dígitos del checker: +1 de acarreo) y [0.000 .. 1000.000]
    assert!(resp.contains("Decimal<9, 3>[kg]"), "firma inferida real: {}", resp);
    assert!(resp.contains("intervalo [0.000 .. 1000.000]"), "intervalo demostrado: {}", resp);
    assert!(resp.contains("**let** `y`"), "{}", resp);
}

#[test]
fn m28_hover_let_anotado_muestra_la_resolucion() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m28_ann.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    let (l, c) = pos_de(FUENTE, "z", 0); // el objetivo del `let z`
    let resp = ed.hover(5, "file:///tmp/m28_ann.aba", l, c);
    assert!(resp.contains("**let** `z`"), "{}", resp);
    // 'round(3) estrecha el presupuesto: y (9,3) → 1000.000 = 4 enteros + 3 escala
    assert!(resp.contains("Decimal<7, 3>[kg]"), "inferida: {}", resp);
    assert!(resp.contains("anotación: `Decimal<8, 3>[kg] where 0.000 .. 500.000`"), "la anotación resuelta: {}", resp);
}

#[test]
fn m28_hover_parametro_tipo_unidad_constante() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m28_scope.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    let casos: Vec<(&str, usize, &str)> = vec![
        ("x", 0, "**parámetro** `x` — `Decimal<8, 3>[kg] where 0.000 .. 500.000`"), // O-7: la cota es visible
        ("Peso", 1, "**type** `Peso` — `Decimal<8, 3>[kg] where 0.000 .. 500.000`"), // O-7 // en la decl del tipo
        ("kg", 0, "**unit** `kg`"),                            // en `unit kg;`
        ("LIMITE", 0, "**const** `LIMITE` — `Decimal<8, 3>[kg] where 0.000 .. 500.000`"), // O-7
    ];
    for (i, (aguja, occ, esperado)) in casos.iter().enumerate() {
        let (l, c) = pos_de(FUENTE, aguja, *occ);
        let resp = ed.hover((10 + i as u32) * 100, "file:///tmp/m28_scope.aba", l, c);
        assert!(resp.contains(esperado), "hover de {}: {} (esperado {})", aguja, resp, esperado);
    }
}

#[test]
fn m28_hover_keyword_null_y_buffer_roto() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m28_kw.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    let (l, c) = pos_de(FUENTE, "let", 0);
    let resp = ed.hover(700, "file:///tmp/m28_kw.aba", l, c);
    assert!(resp.contains("binding inmutable"), "ayuda de keyword: {}", resp);
    // posición en blanco (entre tokens) → null
    let (l2, c2) = pos_de(FUENTE, "= x + x;", 0);
    let resp2 = ed.hover(701, "file:///tmp/m28_kw.aba", l2, c2 + 1);
    assert!(resp2.contains("\"result\":null"), "espacio no es hover: {}", resp2);
    // buffer ROTO → sin entorno → null (los diagnósticos ya dijeron por qué)
    let roto = "module demo;\nfunction f( -> Decimal<4, 2> is\nend f;\n";
    ed.abrir("file:///tmp/m28_roto.aba", roto);
    let _ = ed.recibir_hasta("E0900");
    let resp3 = ed.hover(702, "file:///tmp/m28_roto.aba", 1, 9);
    assert!(resp3.contains("\"result\":null"), "sin parse no hay hover: {}", resp3);
}

// ─── B. Completions: el module-scope + la gramática ──────────────────────────

#[test]
fn m28_completions_cubren_module_scope_y_gramatica() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    ed.abrir("file:///tmp/m28_comp.aba", FUENTE);
    let _ = ed.recibir_hasta("publishDiagnostics");
    let resp = ed.completar(800, "file:///tmp/m28_comp.aba");
    // función local (kind 3) con firma en el detail
    assert!(resp.contains("\"label\":\"f\",\"kind\":3"), "fn local: {}", resp);
    // función de la ROM (el env inyecta std.stat)
    assert!(resp.contains("\"label\":\"mediana\",\"kind\":3"), "fn de la ROM: {}", resp);
    assert!(resp.contains("Matrix<C, 1, Decimal<12, 6>>"), "detail con firma: {}", resp);
    // tipo, constante y unidad
    assert!(resp.contains("\"label\":\"Peso\",\"kind\":22"), "tipo: {}", resp);
    assert!(resp.contains("\"label\":\"LIMITE\",\"kind\":21"), "constante: {}", resp);
    assert!(resp.contains("\"label\":\"kg\",\"kind\":11"), "unidad: {}", resp);
    // keywords + envolturas de rango
    for kw in ["\"label\":\"let\",\"kind\":14", "\"label\":\"case\",\"kind\":14",
               "\"label\":\"checked\",\"kind\":14", "\"label\":\"saturate\",\"kind\":14",
               "\"label\":\"assume\",\"kind\":14"] {
        assert!(resp.contains(kw), "keyword: {} en {}", kw, resp);
    }
}

// ─── C. Capacidades ──────────────────────────────────────────────────────────

#[test]
fn m28_capabilities_declara_hover_y_completion() {
    let mut ed = Editor::arrancar();
    let resp = ed.inicializar();
    assert!(resp.contains("\"hoverProvider\":true"), "{}", resp);
    assert!(resp.contains("\"completionProvider\":{\"resolveProvider\":false}"), "{}", resp);
}
