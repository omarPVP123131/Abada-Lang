//! M27 — SERVIDOR DE LENGUAJE (LSP 3.17) sobre stdio: JSON-RPC 2.0,
//! cero dependencias (serialización manual, como `--diag=json`).
//!
//! El servidor no dice nada nuevo: expone el producto del checker tal cual.
//!
//! * `textDocument/publishDiagnostics` — los diagnósticos E0xxx con el span
//!   del lexer convertido a rango LSP (0-based; el lexer cuenta caracteres,
//!   el corpus es ASCII, así que carácter == unidad UTF-16; el fin del
//!   rango es el fin de línea del span — el checker no conoce longitudes
//!   de token).
//! * `textDocument/formatting` — la forma canónica de M26 (`fmt_module`)
//!   como TextEdit de documento completo.
//! * `textDocument/documentSymbol` — las funciones con su span (units/
//!   types/consts no tienen span en el AST — v0.5 con trivia del lexer).
//!
//! Sincronización FULL (`textDocumentSync: 1`): cada didChange trae el
//! texto completo del buffer. El módulo PRINCIPAL se verifica EN MEMORIA
//! (lo que ve el editor, no lo que dice el disco) y las dependencias
//! locales se descubren desde el directorio del URI en disco
//! (`link::clausura_de`); `std.*` viene de la ROM embebida.

use std::collections::BTreeMap;
use std::io::{BufRead, Write};

use crate::app::check;
use crate::app::link;
use crate::domain::diag::Diagnostic;
use crate::lang::fmt::fmt_module;
use crate::syntax::parse_module;

// ─── JSON mínimo (subconjunto RFC 8259 suficiente para el protocolo) ────────

#[derive(Debug, Clone)]
enum Jv {
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    Arr(Vec<Jv>),
    Obj(Vec<(String, Jv)>),
}

impl Jv {
    fn get(&self, k: &str) -> Option<&Jv> {
        match self {
            Jv::Obj(o) => o.iter().find(|(kk, _)| kk == k).map(|(_, v)| v),
            _ => None,
        }
    }

    fn as_str(&self) -> Option<&str> {
        match self {
            Jv::Str(s) => Some(s),
            _ => None,
        }
    }

    fn as_arr(&self) -> Option<&[Jv]> {
        match self {
            Jv::Arr(a) => Some(a),
            _ => None,
        }
    }

    fn as_f64(&self) -> Option<f64> {
        match self {
            Jv::Num(n) => Some(*n),
            _ => None,
        }
    }
}

fn jparse(s: &str) -> Option<Jv> {
    let b: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    let v = jval(&b, &mut i)?;
    jskip(&b, &mut i);
    if i == b.len() {
        Some(v)
    } else {
        None
    }
}

fn jskip(b: &[char], i: &mut usize) {
    while *i < b.len() && b[*i].is_whitespace() {
        *i += 1;
    }
}

fn jval(b: &[char], i: &mut usize) -> Option<Jv> {
    jskip(b, i);
    match *b.get(*i)? {
        '{' => {
            *i += 1;
            let mut items: Vec<(String, Jv)> = Vec::new();
            jskip(b, i);
            if b.get(*i) == Some(&'}') {
                *i += 1;
                return Some(Jv::Obj(items));
            }
            loop {
                jskip(b, i);
                let k = match jval(b, i)? {
                    Jv::Str(s) => s,
                    _ => return None,
                };
                jskip(b, i);
                if b.get(*i) != Some(&':') {
                    return None;
                }
                *i += 1;
                let v = jval(b, i)?;
                items.push((k, v));
                jskip(b, i);
                match b.get(*i) {
                    Some(',') => *i += 1,
                    Some('}') => {
                        *i += 1;
                        break;
                    }
                    _ => return None,
                }
            }
            Some(Jv::Obj(items))
        }
        '[' => {
            *i += 1;
            let mut items: Vec<Jv> = Vec::new();
            jskip(b, i);
            if b.get(*i) == Some(&']') {
                *i += 1;
                return Some(Jv::Arr(items));
            }
            loop {
                items.push(jval(b, i)?);
                jskip(b, i);
                match b.get(*i) {
                    Some(',') => *i += 1,
                    Some(']') => {
                        *i += 1;
                        break;
                    }
                    _ => return None,
                }
            }
            Some(Jv::Arr(items))
        }
        '"' => Some(Jv::Str(jstring(b, i)?)),
        't' => {
            let lit: String = b[*i..(*i + 4).min(b.len())].iter().collect();
            if lit == "true" {
                *i += 4;
                Some(Jv::Bool(true))
            } else {
                None
            }
        }
        'f' => {
            let lit: String = b[*i..(*i + 5).min(b.len())].iter().collect();
            if lit == "false" {
                *i += 5;
                Some(Jv::Bool(false))
            } else {
                None
            }
        }
        'n' => {
            let lit: String = b[*i..(*i + 4).min(b.len())].iter().collect();
            if lit == "null" {
                *i += 4;
                Some(Jv::Null)
            } else {
                None
            }
        }
        _ => {
            let start = *i;
            while *i < b.len() && (b[*i].is_ascii_digit() || matches!(b[*i], '-' | '+' | '.' | 'e' | 'E')) {
                *i += 1;
            }
            if *i == start {
                return None;
            }
            let s: String = b[start..*i].iter().collect();
            s.parse::<f64>().ok().map(Jv::Num)
        }
    }
}

fn jstring(b: &[char], i: &mut usize) -> Option<String> {
    // entra con b[*i] == '"'
    *i += 1;
    let mut out = String::new();
    loop {
        let c = *b.get(*i)?;
        *i += 1;
        match c {
            '"' => return Some(out),
            '\\' => {
                let e = *b.get(*i)?;
                *i += 1;
                match e {
                    'n' => out.push('\n'),
                    't' => out.push('\t'),
                    'r' => out.push('\r'),
                    'b' => out.push('\u{0008}'),
                    'f' => out.push('\u{000C}'),
                    '"' => out.push('"'),
                    '\\' => out.push('\\'),
                    '/' => out.push('/'),
                    'u' => {
                        let h: String = b.get(*i..*i + 4)?.iter().collect();
                        *i += 4;
                        let cp = u32::from_str_radix(&h, 16).ok()?;
                        if (0xD800..0xDC00).contains(&cp) {
                            // surrogate alta: exige el par baja \uXXXX
                            if b.get(*i) == Some(&'\\') && b.get(*i + 1) == Some(&'u') {
                                *i += 2;
                                let h2: String = b.get(*i..*i + 4)?.iter().collect();
                                *i += 4;
                                let lo = u32::from_str_radix(&h2, 16).ok()?;
                                let c = 0x10000 + ((cp - 0xD800) << 10) + (lo - 0xDC00);
                                out.push(char::from_u32(c)?);
                            } else {
                                return None;
                            }
                        } else {
                            out.push(char::from_u32(cp)?);
                        }
                    }
                    _ => return None,
                }
            }
            _ => out.push(c),
        }
    }
}

fn jescape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn jrender(v: &Jv) -> String {
    match v {
        Jv::Null => "null".to_string(),
        Jv::Bool(b) => b.to_string(),
        Jv::Num(n) if n.is_finite() && n.fract() == 0.0 && n.abs() < 9e15 => {
            format!("{}", *n as i64)
        }
        Jv::Num(n) => format!("{}", n),
        Jv::Str(s) => format!("\"{}\"", jescape(s)),
        Jv::Arr(a) => format!("[{}]", a.iter().map(jrender).collect::<Vec<_>>().join(",")),
        Jv::Obj(o) => format!(
            "{{{}}}",
            o.iter()
                .map(|(k, v)| format!("\"{}\":{}", jescape(k), jrender(v)))
                .collect::<Vec<_>>()
                .join(",")
        ),
    }
}

// ─── Framing LSP: encabezados Content-Length + cuerpo ────────────────────────

fn read_message(r: &mut dyn BufRead) -> Option<String> {
    let mut len: Option<usize> = None;
    loop {
        let mut line = String::new();
        let n = r.read_line(&mut line).ok()?;
        if n == 0 {
            return None; // EOF: el cliente se fue
        }
        let t = line.trim_end_matches(|c| c == '\r' || c == '\n');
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

fn send(body: &str) {
    let out = std::io::stdout();
    let mut lock = out.lock();
    let _ = write!(lock, "Content-Length: {}\r\n\r\n{}", body.as_bytes().len(), body);
    let _ = lock.flush();
}

// ─── Constructores de mensajes ───────────────────────────────────────────────

fn resp(id: &Jv, result: &str) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"id\":{},\"result\":{}}}", jrender(id), result)
}

fn resp_err(id: &Jv, code: i64, msg: &str) -> String {
    format!(
        "{{\"jsonrpc\":\"2.0\",\"id\":{},\"error\":{{\"code\":{},\"message\":\"{}\"}}}}",
        jrender(id),
        code,
        jescape(msg)
    )
}

fn notify(method: &str, params: &str) -> String {
    format!("{{\"jsonrpc\":\"2.0\",\"method\":\"{}\",\"params\":{}}}", method, params)
}

// ─── Estado y bucle del servidor ─────────────────────────────────────────────

/// El servidor NO tiene errores propios: lo que publica es del checker.
pub fn run() -> ! {
    let stdin = std::io::stdin();
    let mut r = stdin.lock();
    let mut docs: BTreeMap<String, (String, i64)> = BTreeMap::new();
    let mut shutdown = false;
    while let Some(msg) = read_message(&mut r) {
        let j = match jparse(&msg) {
            Some(j) => j,
            None => continue, // basura fuera del protocolo: ignorar
        };
        let method = j.get("method").and_then(|m| m.as_str()).map(String::from);
        let id = j.get("id").cloned();
        let params = j.get("params").cloned().unwrap_or(Jv::Null);

        let uri = |p: &Jv| -> String {
            p.get("textDocument")
                .and_then(|t| t.get("uri"))
                .and_then(|u| u.as_str())
                .unwrap_or("")
                .to_string()
        };

        match (method.as_deref(), id) {
            (Some("initialize"), Some(id)) => send(&initialize(&id)),
            (Some("initialized"), _) => {} // handshake completo
            (Some("shutdown"), Some(id)) => {
                shutdown = true;
                send(&resp(&id, "null"));
            }
            (Some("exit"), _) => std::process::exit(if shutdown { 0 } else { 1 }),
            (Some("textDocument/didOpen"), _) => {
                let (u, text, ver) = match abrir(&params) {
                    Some(t) => t,
                    None => continue,
                };
                let diags = diagnosticos(&text, &u);
                docs.insert(u.clone(), (text, ver));
                publish(&u, Some(ver), &diags);
            }
            (Some("textDocument/didChange"), _) => {
                let u = uri(&params);
                let (text, ver) = match cambiar(&params) {
                    Some(t) => t,
                    None => continue,
                };
                let diags = diagnosticos(&text, &u);
                docs.insert(u.clone(), (text, ver));
                publish(&u, Some(ver), &diags);
            }
            (Some("textDocument/didClose"), _) => {
                let u = uri(&params);
                if docs.remove(&u).is_some() {
                    publish(&u, None, "[]");
                }
            }
            (Some("textDocument/formatting"), Some(id)) => {
                let u = uri(&params);
                match docs.get(&u) {
                    None => send(&resp_err(&id, -32602, "documento no abierto")),
                    Some((text, _)) => match parse_module(text) {
                        Ok(m) => {
                            let (l, c) = pos_fin(text);
                            let edit = format!(
                                "{{\"range\":{{\"start\":{{\"line\":0,\"character\":0}},\"end\":{{\"line\":{},\"character\":{}}}}},\"newText\":\"{}\"}}",
                                l,
                                c,
                                jescape(&fmt_module(&m))
                            );
                            send(&resp(&id, &format!("[{}]", edit)));
                        }
                        Err(_) => send(&resp(&id, "null")), // sin texto canónico que ofrezca
                    },
                }
            }
            (Some("textDocument/documentSymbol"), Some(id)) => {
                let u = uri(&params);
                match docs.get(&u) {
                    None => send(&resp_err(&id, -32602, "documento no abierto")),
                    Some((text, _)) => match parse_module(text) {
                        Err(_) => send(&resp(&id, "[]")),
                        Ok(m) => {
                            let lines: Vec<&str> = text.split('\n').collect();
                            let syms: Vec<String> = m
                                .functions
                                .iter()
                                .map(|f| {
                                    let r = if f.span.is_real() {
                                        rango(f.span, &lines)
                                    } else {
                                        rango_vacio()
                                    };
                                    format!(
                                        "{{\"name\":\"{}\",\"kind\":12,\"range\":{},\"selectionRange\":{}}}",
                                        jescape(&f.name),
                                        r,
                                        r
                                    )
                                })
                                .collect();
                            send(&resp(&id, &format!("[{}]", syms.join(","))));
                        }
                    },
                }
            }
            (Some(m), Some(id)) => send(&resp_err(
                &id,
                -32601,
                &format!("método no implementado: {}", m),
            )),
            (Some(_), None) => {} // notificación desconocida: ignorar en silencio
            _ => {}               // respuestas del cliente / ruido: ignorar
        }
    }
    std::process::exit(0); // EOF del cliente
}

fn initialize(id: &Jv) -> String {
    let caps = "{\"positionEncoding\":\"utf-16\",\"textDocumentSync\":1,\"documentFormattingProvider\":true,\"documentSymbolProvider\":true}";
    let result = format!(
        "{{\"capabilities\":{},\"serverInfo\":{{\"name\":\"abaco_checker\",\"version\":\"{}\"}}}}",
        caps,
        env!("CARGO_PKG_VERSION")
    );
    resp(id, &result)
}

fn abrir(params: &Jv) -> Option<(String, String, i64)> {
    let td = params.get("textDocument")?;
    let uri = td.get("uri")?.as_str()?.to_string();
    let text = td.get("text")?.as_str()?.to_string();
    let version = td.get("version").and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
    Some((uri, text, version))
}

/// Sync FULL: el ÚLTIMO contentChange trae el texto completo.
fn cambiar(params: &Jv) -> Option<(String, i64)> {
    let td = params.get("textDocument")?;
    let version = td.get("version").and_then(|v| v.as_f64()).unwrap_or(0.0) as i64;
    let text = params
        .get("contentChanges")?
        .as_arr()?
        .last()?
        .get("text")?
        .as_str()?
        .to_string();
    Some((text, version))
}

// ─── Diagnósticos: el producto del checker con ropa LSP ──────────────────────

/// Parse + verificación EN MEMORIA del buffer. Deps locales desde el disco
/// del URI; `std.*` desde la ROM. Si la clausura falla (buffer sin archivo
/// con imports locales), los diagnósticos del checker lo reportan.
fn diagnosticos(text: &str, uri: &str) -> String {
    let lines: Vec<&str> = text.split('\n').collect();
    let module = match parse_module(text) {
        Err(d) => return format!("[{}]", lsp_diag(&d, &lines)),
        Ok(m) => m,
    };
    let path = uri_a_ruta(uri);
    let deps = link::clausura_de(&module, &path).unwrap_or_default();
    let flat = link::flatten(&deps);
    let out = check::check_project(&module, &flat, false);
    let items: Vec<String> = out.diags.iter().map(|d| lsp_diag(d, &lines)).collect();
    format!("[{}]", items.join(","))
}

fn lsp_diag(d: &Diagnostic, lines: &[&str]) -> String {
    let range = match d.span {
        Some(sp) if sp.is_real() => rango(sp, lines),
        _ => rango_vacio(),
    };
    let mut msg = d.detail.clone();
    if let Some(h) = &d.help {
        msg.push_str(&format!("\nayuda: {}", h));
    }
    format!(
        "{{\"range\":{},\"severity\":1,\"code\":\"{}\",\"source\":\"abaco_checker\",\"message\":\"{}\"}}",
        range,
        d.code.id(),
        jescape(&msg)
    )
}

/// 1-based (lexer) → 0-based (LSP). El fin del rango es el FIN DE LÍNEA del
/// span: el checker conoce posición pero no longitud de token.
fn rango(sp: crate::domain::diag::Span, lines: &[&str]) -> String {
    let l = (sp.line as usize).saturating_sub(1);
    let c = (sp.col as usize).saturating_sub(1);
    if l < lines.len() {
        let fin = lines[l].chars().count() as u32;
        format!(
            "{{\"start\":{{\"line\":{},\"character\":{}}},\"end\":{{\"line\":{},\"character\":{}}}}}",
            l, c, l, fin
        )
    } else {
        rango_vacio()
    }
}

fn rango_vacio() -> String {
    "{{\"start\":{\"line\":0,\"character\":0},\"end\":{\"line\":0,\"character\":0}}}".to_string()
}

/// Fin del documento como posición LSP: línea/char tras el último byte.
fn pos_fin(text: &str) -> (u32, u32) {
    let parts: Vec<&str> = text.split('\n').collect();
    let l = (parts.len() - 1) as u32;
    let c = parts[parts.len() - 1].chars().count() as u32;
    (l, c)
}

/// `file:///a/b%20c.aba` → `/a/b c.aba` (decodificación %XX mínima).
fn uri_a_ruta(uri: &str) -> String {
    let s = uri.strip_prefix("file://").unwrap_or(uri);
    let s = match s.strip_prefix("localhost/") {
        Some(rest) => format!("/{}", rest),
        None => s.to_string(),
    };
    let b = s.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i < b.len() {
        if b[i] == b'%' && i + 2 < b.len() {
            if let Ok(v) = u8::from_str_radix(std::str::from_utf8(&b[i + 1..i + 3]).unwrap_or(""), 16) {
                out.push(v);
                i += 3;
                continue;
            }
        }
        out.push(b[i]);
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

fn publish(uri: &str, version: Option<i64>, diags: &str) {
    let ver = match version {
        Some(v) => format!("\"version\":{},", v),
        None => String::new(),
    };
    let params = format!(
        "{{\"uri\":\"{}\",{}\"diagnostics\":{}}}",
        jescape(uri),
        ver,
        diags
    );
    send(&notify("textDocument/publishDiagnostics", &params));
}
