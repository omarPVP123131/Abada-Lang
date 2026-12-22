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

use std::collections::BTreeMap as Btm;

use abada_app::check;
use abada_app::env::Env;
use abada_app::infer::{declared_interval, fmt_val, Local};
use abada_app::link;
use abada_domain::diag::Diagnostic;
use abada_domain::json::{jescape, jparse, jrender, Jv};
use abada_lang::ast::StmtKind;
use abada_syntax::lexer::{lex, lex_trivia, Kw, Op, Tok};
use abada_syntax::parse_module;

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
                    Some((text, _)) => match crate::fmt::fmt_file(text) {
                        // M48: la forma canónica CONSERVA los comentarios
                        // (trivia del lexer) — fmt_file parsea y re-emite.
                        Ok(canon) => {
                            let (l, c) = pos_fin(text);
                            let edit = format!(
                                "{{\"range\":{{\"start\":{{\"line\":0,\"character\":0}},\"end\":{{\"line\":{},\"character\":{}}}}},\"newText\":\"{}\"}}",
                                l,
                                c,
                                jescape(&canon)
                            );
                            send(&resp(&id, &format!("[{}]", edit)));
                        }
                        Err(_) => send(&resp(&id, "null")), // sin texto canónico que ofrezca
                    },
                }
            }
            (Some("textDocument/hover"), Some(id)) => {
                let u = uri(&params);
                match docs.get(&u) {
                    None => send(&resp_err(&id, -32602, "documento no abierto")),
                    Some((text, _)) => {
                        let (line0, char0) = cursor_pos(&params);
                        match hover_pos(text, &u, line0, char0) {
                            Some(md) => send(&resp(
                                &id,
                                &format!("{{\"contents\":{{\"kind\":\"markdown\",\"value\":\"{}\"}}}}", jescape(&md)),
                            )),
                            None => send(&resp(&id, "null")),
                        }
                    }
                }
            }
            (Some("textDocument/completion"), Some(id)) => {
                let u = uri(&params);
                match docs.get(&u) {
                    None => send(&resp_err(&id, -32602, "documento no abierto")),
                    Some((text, _)) => send(&resp(&id, &completar(text, &u))),
                }
            }
            (Some("textDocument/definition"), Some(id)) => {
                let u = uri(&params);
                match docs.get(&u) {
                    None => send(&resp_err(&id, -32602, "documento no abierto")),
                    Some((text, _)) => {
                        let (line0, char0) = cursor_pos(&params);
                        match definicion(text, &u, line0, char0) {
                            Some(l) => send(&resp(&id, &l)),
                            None => send(&resp(&id, "null")),
                        }
                    }
                }
            }
            (Some("textDocument/documentHighlight"), Some(id)) => {
                let u = uri(&params);
                match docs.get(&u) {
                    None => send(&resp_err(&id, -32602, "documento no abierto")),
                    Some((text, _)) => {
                        let (line0, char0) = cursor_pos(&params);
                        send(&resp(&id, &resaltar(text, line0, char0)));
                    }
                }
            }
            (Some("workspace/didChangeWatchedFiles"), _) => {
                // un hermano cambió en disco: re-publicar TODO lo abierto
                // (la clausura se re-descubre desde el disco en cada pase)
                let abiertos: Vec<(String, String, i64)> = docs
                    .iter()
                    .map(|(u, (t, v))| (u.clone(), t.clone(), *v))
                    .collect();
                for (u, t, v) in abiertos {
                    let ds = diagnosticos(&t, &u);
                    publish(&u, Some(v), &ds);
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
                            // M48: units/types/consts/properties TAMBIÉN son
                            // símbolos — el AST porta su span desde ahora.
                            let mut syms: Vec<String> = Vec::new();
                            for u in &m.units {
                                let r = rango(u.span, &lines);
                                syms.push(format!(
                                    "{{\"name\":\"{}\",\"kind\":23,\"range\":{},\"selectionRange\":{}}}",
                                    jescape(&u.name), r, r
                                ));
                            }
                            for t in &m.types {
                                let r = rango(t.span, &lines);
                                syms.push(format!(
                                    "{{\"name\":\"{}\",\"kind\":11,\"range\":{},\"selectionRange\":{}}}",
                                    jescape(&t.name), r, r
                                ));
                            }
                            for c in &m.consts {
                                let r = rango(c.span, &lines);
                                syms.push(format!(
                                    "{{\"name\":\"{}\",\"kind\":14,\"range\":{},\"selectionRange\":{}}}",
                                    jescape(&c.name), r, r
                                ));
                            }
                            for p in &m.properties {
                                let r = rango(p.span, &lines);
                                syms.push(format!(
                                    "{{\"name\":\"{}\",\"kind\":7,\"range\":{},\"selectionRange\":{}}}",
                                    jescape(&p.name), r, r
                                ));
                            }
                            for f in &m.functions {
                                let r = if f.span.is_real() {
                                    rango(f.span, &lines)
                                } else {
                                    rango_vacio()
                                };
                                syms.push(format!(
                                    "{{\"name\":\"{}\",\"kind\":12,\"range\":{},\"selectionRange\":{}}}",
                                    jescape(&f.name), r, r
                                ));
                            }
                            send(&resp(&id, &format!("[{}]", syms.join(","))));
                        }
                    },
                }
            }
            (Some("textDocument/semanticTokens/full"), Some(id)) => {
                let u = uri(&params);
                match docs.get(&u) {
                    None => send(&resp_err(&id, -32602, "documento no abierto")),
                    Some((text, _)) => send(&resp(&id, &semantico(text))),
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
    let caps = "{\"positionEncoding\":\"utf-16\",\"textDocumentSync\":1,\"documentFormattingProvider\":true,\"documentSymbolProvider\":true,\"hoverProvider\":true,\"definitionProvider\":true,\"documentHighlightProvider\":true,\"semanticTokensProvider\":{\"legend\":{\"tokenTypes\":[\"namespace\",\"type\",\"class\",\"enum\",\"interface\",\"struct\",\"event\",\"parameter\",\"variable\",\"function\",\"method\",\"property\",\"string\",\"number\",\"keyword\",\"modifier\",\"comment\"],\"tokenModifiers\":[]},\"full\":true},\"completionProvider\":{\"resolveProvider\":false}}";
    let result = format!(
        "{{\"capabilities\":{},\"serverInfo\":{{\"name\":\"abada_checker\",\"version\":\"{}\"}}}}",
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
        "{{\"range\":{},\"severity\":1,\"code\":\"{}\",\"source\":\"abada_checker\",\"message\":\"{}\"}}",
        range,
        d.code.id(),
        jescape(&msg)
    )
}

/// 1-based (lexer) → 0-based (LSP). El fin del rango es el FIN DE LÍNEA del
/// span: el checker conoce posición pero no longitud de token.
fn rango(sp: abada_domain::diag::Span, lines: &[&str]) -> String {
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

// ─── M28: hover — lo que el checker ya sabe, en el punto del cursor ─────────

/// Entorno del buffer (como check_project: principal + deps inyectadas).
fn entorno(text: &str, uri: &str) -> Option<(abada_lang::ast::Module, Env)> {
    let m = parse_module(text).ok()?;
    let path = uri_a_ruta(uri);
    let deps = link::clausura_de(&m, &path).unwrap_or_default();
    let mut env = Env::build(&m).ok()?;
    for d in &deps {
        // como check_project: el env de cada dep se INYECTA en el principal
        if let Ok(e) = Env::build(&d.module) {
            abada_app::env::inject_external(&mut env, &e);
        }
    }
    Some((m, env))
}

/// Token bajo el cursor (el lexer es 1-based; LSP es 0-based). Solo Idents
/// y keywords tienen hover: Num/Op no cargan significado consultable.
fn token_en(text: &str, line0: u32, char0: u32) -> Option<TokenHit> {
    let toks = lex(text).ok()?;
    let (l, c) = (line0 + 1, char0 + 1);
    for t in &toks {
        if t.span.line != l {
            continue;
        }
        // Tok::display() es para markdown: viene envuelto en backticks
        let txt = t.tok.display();
        let len = txt.trim_matches('`').chars().count() as u32;
        if len == 0 {
            continue;
        }
        if t.span.col <= c && c < t.span.col + len {
            return Some(match &t.tok {
                Tok::Ident(n) => TokenHit::Ident(n.clone()),
                Tok::Kw(k) => TokenHit::Kw(*k),
                _ => return None,
            });
        }
    }
    None
}

enum TokenHit {
    Ident(String),
    Kw(abada_syntax::lexer::Kw),
}

/// Ayuda de keyword (estática — es la gramática, no el programa).
fn help_kw(k: abada_syntax::lexer::Kw) -> Option<&'static str> {
    use abada_syntax::lexer::Kw::*;
    Some(match k {
        Module => "`module N;` — declaración del módulo (debe cuadrar con el nombre de archivo, M6).",
        Import => "`import X.*;` — importa las firmas exportadas de un módulo hermano o de la ROM `std.*`.",
        Unit => "`unit u;` / `unit u = a * b / c;` — declara una unidad (álgebra dimensional, RFC-0002 §2).",
        Type => "`type T = Decimal<D, F>[u] where lo .. hi;` — alias con contrato de rango.",
        Const => "`const N : T = expr;` — constante de módulo (comprobada en tiempo de verificación).",
        Function => "`function f(...) -> T is begin ... end f;` — declara una función verificable.",
        Property => "`property N(p1 : T1, …) : comparación;` — propiedad nombrada (M34): el solver de intervalos la descarga sin tácticas.",
        Ensures => "`ensures N(args);` — contrato en la firma: instancia una `property`; se descarga en la firma y en cada call site (E0209 si se viola).",
        Export => "`export function f ...` — hace la firma visible a los módulos que importan.",
        Var => "`var x : T = init;` — ÚNICA binding mutable; anotación obligatoria.",
        Is => "`is` — separa la firma del cuerpo en function/unit/type.",
        Begin => "`begin` — abre el cuerpo de la función.",
        End => "`end f;` / `end if;` / `end loop;` / `end case;` — cierra el bloque.",
        Let => "`let x = init;` / `let x : T = init;` — binding inmutable; sin anotación el checker INFIERE la firma.",
        For => "`for i in a..b loop … end loop;` — rango inclusivo base 1; `i` es LoopVar con rango demostrado.",
        In => "`in` — rangos (`for i in 1..N`, `where lo .. hi`, genéricos `Dim in 1..10`).",
        Loop => "`loop` — cierra el cuerpo de `for`/`while`.",
        While => "`while cond loop … end loop;` — iteración con condición.",
        If => "`if cond then … elsif … else … end if;` — condicional; las ramas deben devolver el tipo del retorno.",
        Then => "`then` — cierra la condición del `if`.",
        Elsif => "`elsif cond then …` — rama intermedia del `if`.",
        Else => "`else …` — rama final del `if`.",
        Case => "`case v when Ok(x) => … when Err(e) => … end case;` — desempaquetado de Result (obligatorio para usarlo).",
        When => "`when patrón => …` — brazo del `case`.",
        Return => "`return expr;` — la firma devuelta se asigna al ret con la regla §3.7.",
        Where => "`where lo .. hi` — contrato de rango del tipo (alimenta los intervalos demostrados).",
        And => "`and` — conjunción lógica (nivel 2 de precedencia).",
        Or => "`or` — disyunción lógica (nivel 1 de precedencia).",
        Not => "`not` — negación lógica.",
        True => "`true` — literal Boolean.",
        False => "`false` — literal Boolean.",
        All => "`all k in lo..hi : cuerpo` — cuantificador universal ACOTADO (RFC-0006): la enumeración exacta con presupuesto lo descarga o lo REFUTA con el contraejemplo.",
        Exists => "`exists k in lo..hi : cuerpo` — cuantificador existencial ACOTADO (RFC-0006): el testigo exacto ES la prueba.",
    })
}

/// Render de una firma inferida (el mismo conocimiento que E0501 muestra
/// en sus notas: dígitos, escala, unidades e intervalo demostrado).
fn sig_show(sig: &abada_app::infer::Sig) -> String {
    use abada_app::infer::Sig;
    match sig {
        Sig::Iv(x) => {
            let lo = abada_domain::interval::fmt_val_lit(x.iv.lo, x.scale);
            let hi = abada_domain::interval::fmt_val_lit(x.iv.hi, x.scale);
            format!("intervalo<{}, {}> = {}..{}", x.digits, x.scale, lo, hi)
        }
        Sig::Val(v) => {
            let n = &v.num;
            let mut base = format!("Decimal<{}, {}>", n.digits, n.scale);
            if !n.unit.is_dimensionless() {
                base.push_str(&format!("[{}]", n.unit));
            }
            if let Some((r, c)) = &v.dims {
                base = format!("Matrix<{}, {}> de {}", r, c, base);
            }
            format!(
                "{} — intervalo [{} .. {}]",
                base,
                fmt_val(n.interval.lo, n.scale),
                fmt_val(n.interval.hi, n.scale)
            )
        }
        Sig::FVal(fx) => {
            let u = if fx.unit.is_dimensionless() {
                String::new()
            } else {
                format!("[{}]", fx.unit)
            };
            let d = match &fx.dims {
                Some((r, c)) => format!("Matrix<{}, {}> de ", r, c),
                None => String::new(),
            };
            format!("{}Approx{}{}", d, fx.width, u)
        }
        Sig::Res(inner) => format!("Result<{}>", sig_show(inner)),
        Sig::Bool => "Boolean".to_string(),
        Sig::Str(_) => "CStr".to_string(),
        Sig::Char => "Char — un byte exacto (0..255)".to_string(),
    }
}

/// Firma textual de una función desde FnInfo.
fn fn_signature(info: &abada_app::env::FnInfo) -> String {
    let gens = if info.generics.is_empty() {
        String::new()
    } else {
        let g: Vec<String> = info
            .generics
            .iter()
            .map(|gp| match gp.bound {
                Some((lo, hi)) => format!("{} : Dim in {}..{}", gp.name, lo, hi),
                None => format!("{} : Dim", gp.name),
            })
            .collect();
        format!("<{}>", g.join(", "))
    };
    let ps: Vec<String> = info
        .params
        .iter()
        .map(|(n, t)| format!("{} : {}", n, t.show()))
        .collect();
    format!(
        "{}function {}{}({}) -> {}",
        if info.export { "export " } else { "" },
        info.name,
        gens,
        ps.join(", "),
        info.ret.show()
    )
}

/// Hover REAL: token en (line0, char0) → markdown. Orden de resolución:
/// params y locales del enclosing function → funciones (local o dep) →
/// types → units → consts. Los `let` SIN anotación se re-infieren con el
/// mismo FnCtx del checker (binding en orden hasta la línea del cursor;
/// solo sentencias de nivel superior — v1).
fn hover_pos(text: &str, uri: &str, line0: u32, char0: u32) -> Option<String> {
    match token_en(text, line0, char0)? {
        TokenHit::Kw(k) => help_kw(k).map(String::from),
        TokenHit::Ident(name) => {
            let (m, env) = entorno(text, uri)?;
            let l = line0 + 1;
            // fase LOCAL (solo si hay función que encierre la línea)
            if let Some(f) = m
                .functions
                .iter()
                .filter(|f| f.span.line <= l)
                .last()
            {
                let info = env.fns.get(&f.name)?;
                // params
                if let Some((pn, pt)) = info.params.iter().find(|(pn, _)| *pn == name) {
                    return Some(format!(
                        "**parámetro** `{}` — `{}`\n\nfunción `{}`",
                        pn,
                        pt.show(),
                        f.name
                    ));
                }
                // re-inferencia con el FnCtx del checker: bindings en orden
                let mut notes = Vec::new();
                let mut assumes = Vec::new();
                let mut descargas = Vec::new();
                let mut ctx = abada_app::infer::FnCtx {
                    env: &env,
                    fn_name: f.name.clone(),
                    ret: info.ret.clone(),
                    locals: Btm::new(),
                    dim_bounds: f
                        .generics
                        .iter()
                        .filter_map(|g| g.bound.map(|b| (g.name.clone(), b)))
                        .collect(),
                    loop_counts: Vec::new(),
                    in_checked: false,
                    local_buf: Btm::new(),
                    notes: &mut notes,
                    assumes: &mut assumes,
                    call_site_discharges: &mut descargas,
                    prove: false,
                    oct: None,
                    oct_replay: None,
                    oct_formals: Btm::new(),
                    quant_budget: abada_app::check::QUANT_BUDGET,
                    quant_pts: None,
                };
                for (pn, pt) in &info.params {
                    ctx.locals.insert(pn.clone(), Local::Typed(pt.clone(), false, declared_interval(pt)));
                }
                for st in &f.body {
                    if st.span.line > l {
                        break; // sentencias después del cursor: no existen aún
                    }
                    match &st.kind {
                        StmtKind::Let { name: ln, ann, init } => {
                            if *ln == name {
                                // el hover CAE sobre este let: inferir su init
                                let sig = ctx.infer(init).ok()?;
                                let mut md = format!("**let** `{}` — `{}`", ln, sig_show(&sig));
                                if let Some(te) = ann {
                                    if let Ok(rt) = env.resolve_type(te) {
                                        md.push_str(&format!("\n\nanotación: `{}`", rt.show()));
                                    }
                                }
                                return Some(md);
                            }
                            // binding para los siguientes (los errores ya los
                            // reporta el checker; aquí solo se ignora)
                            if let Ok(sig) = ctx.infer(init) {
                                match ann {
                                    None => {
                                        ctx.locals.insert(ln.clone(), Local::Inferred(sig));
                                    }
                                    Some(te) => {
                                        if let Ok(rt) = env.resolve_type(te) {
                                            let iv = declared_interval(&rt);
                                            ctx.locals.insert(ln.clone(), Local::Typed(rt, false, iv));
                                        }
                                    }
                                }
                            }
                        }
                        StmtKind::Var { name: vn, ty, .. } => {
                            if let Ok(rt) = env.resolve_type(ty) {
                                let iv = declared_interval(&rt);
                                if *vn == name {
                                    return Some(format!(
                                        "**var** `{}` — `{}` (mutable)",
                                        vn,
                                        rt.show()
                                    ));
                                }
                                ctx.locals.insert(vn.clone(), Local::Typed(rt, true, iv));
                            }
                        }
                        _ => {}
                    }
                }
            }
            // module-scope: funciones (local o dependencia), types, units, consts
            if let Some(info) = env.fns.get(&name) {
                let origin = if m.functions.iter().any(|f| f.name == *info.name) {
                    "declarada en este módulo"
                } else {
                    "de una dependencia importada"
                };
                return Some(format!("`{}`\n\n*{}*", fn_signature(info), origin));
            }
            if let Some(t) = env.types.get(&name) {
                return Some(format!("**type** `{}` — `{}`", name, t.show()));
            }
            if let Some(uv) = env.units.get(&name) {
                return Some(format!("**unit** `{}` — `{}`", name, uv));
            }
            if let Some(c) = env.consts.get(&name) {
                return Some(format!("**const** `{}` — `{}`", name, c.show()));
            }
            None
        }
    }
}

/// Completions: TODO el module-scope del entorno + keywords de la gramática.
fn completar(text: &str, uri: &str) -> String {
    let mut items: Vec<String> = Vec::new();
    if let Some((_, env)) = entorno(text, uri) {
        for info in env.fns.values() {
            items.push(format!(
                "{{\"label\":\"{}\",\"kind\":3,\"detail\":\"{}\"}}",
                jescape(&info.name),
                jescape(&fn_signature(info))
            ));
        }
        for (n, t) in &env.types {
            items.push(format!(
                "{{\"label\":\"{}\",\"kind\":22,\"detail\":\"{}\"}}",
                jescape(n),
                jescape(&t.show())
            ));
        }
        for (n, c) in &env.consts {
            items.push(format!(
                "{{\"label\":\"{}\",\"kind\":21,\"detail\":\"{}\"}}",
                jescape(n),
                jescape(&c.show())
            ));
        }
        for (n, uv) in &env.units {
            items.push(format!(
                "{{\"label\":\"{}\",\"kind\":11,\"detail\":\"{}\"}}",
                jescape(n),
                jescape(&uv.to_string())
            ));
        }
    }
    let kws = [
        "let", "var", "if", "elsif", "else", "case", "when", "for", "in", "loop", "while",
        "return", "end", "function", "export", "unit", "type", "const", "import", "module",
        "property", "ensures",
        "checked", "saturate", "assume",
    ];
    for k in kws {
        items.push(format!("{{\"label\":\"{}\",\"kind\":14}}", k));
    }
    format!("[{}]", items.join(","))
}

// ─── M29: definición, resaltado y re-publicación por cambio en disco ────────

/// Posición LSP (0-based) desde los params del request.
fn cursor_pos(params: &Jv) -> (u32, u32) {
    let p = params.get("position");
    let line0 = p
        .and_then(|p| p.get("line"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0) as u32;
    let char0 = p
        .and_then(|p| p.get("character"))
        .and_then(|v| v.as_f64())
        .unwrap_or(0.0) as u32;
    (line0, char0)
}

/// El rango del TOKEN de declaración de `name`: el primer Ident(name) en o
/// después de `since_line` — los spans de las declaraciones apuntan al
/// KEYWORD (`function`/`let`/…); el nombre vive más adelante en la línea.
fn rango_decl(
    toks: &[abada_syntax::lexer::Token],
    name: &str,
    since_line: u32,
    lines: &[&str],
) -> Option<String> {
    toks.iter()
        .find(|t| matches!(&t.tok, Tok::Ident(n) if n.as_str() == name) && t.span.line >= since_line)
        .map(|t| rango(t.span, lines))
}

fn loc(uri: &str, range: &str) -> String {
    format!("{{\"uri\":\"{}\",\"range\":{}}}", jescape(uri), range)
}

fn ruta_a_uri(p: &str) -> String {
    // URI canónico: los file-URI usan '/' SIEMPRE (también en Windows).
    // Con '\' crudo los editores y los clientes LSP no matchean paths —
    // lo destapó el CI real en windows-latest (m29).
    format!("file://{}", p.replace('\\', "/").replace(' ', "%20"))
}

/// textDocument/definition → Location o null. Orden de resolución (el MISMO
/// del nombre en el checker): binding local (param/let/var de la función que
/// encierra) → función local → función de un HERMANO (salta al archivo en
/// disco — el dep ya viene parseado con su path en la clausura) → decl de
/// type/unit/const → null (la ROM no tiene archivo: `std.*` vive embebido).
fn definicion(text: &str, uri: &str, line0: u32, char0: u32) -> Option<String> {
    let name = match token_en(text, line0, char0)? {
        TokenHit::Ident(n) => n,
        TokenHit::Kw(_) => return None,
    };
    let m = parse_module(text).ok()?;
    let lines: Vec<&str> = text.split('\n').collect();
    let toks = lex(text).ok()?;
    let l = line0 + 1;

    // (1) binding local en la función que encierra la línea del cursor
    if let Some(f) = m.functions.iter().filter(|f| f.span.line <= l).last() {
        if f.params.iter().any(|(pn, _)| *pn == name) {
            let r = rango_decl(&toks, &name, f.span.line, &lines)?;
            return Some(loc(uri, &r));
        }
        for st in &f.body {
            if st.span.line > l {
                break;
            }
            let es_decl = match &st.kind {
                StmtKind::Let { name: ln, .. } => ln == &name,
                StmtKind::Var { name: vn, .. } => vn == &name,
                _ => false,
            };
            if es_decl {
                let r = rango_decl(&toks, &name, st.span.line, &lines)?;
                return Some(loc(uri, &r));
            }
        }
    }
    // (2) función local (aunque esté declarada DESPUÉS del cursor)
    if let Some(f) = m.functions.iter().find(|f| f.name == name) {
        let r = rango_decl(&toks, &name, f.span.line, &lines)?;
        return Some(loc(uri, &r));
    }
    // (3) función de un hermano: Location en el ARCHIVO del import
    let path = uri_a_ruta(uri);
    if let Ok(deps) = link::clausura_de(&m, &path) {
        for d in &deps {
            if let Some(f) = d.module.functions.iter().find(|f| f.name == name) {
                if let Ok(src) = std::fs::read_to_string(&d.path) {
                    let ls: Vec<&str> = src.split('\n').collect();
                    let dtoks = lex(&src).ok()?;
                    let r = rango_decl(&dtoks, &name, f.span.line, &ls)?;
                    return Some(loc(&ruta_a_uri(&d.path.to_string_lossy()), &r));
                }
            }
        }
    }
    // (4) decl de type/unit/const en el propio módulo: el token Ident(name)
    // que sigue a Kw(Type|Unit|Const) en la MISMA línea
    let mut kw_de_decl: Option<(Kw, u32)> = None;
    let mut current_line = 0u32;
    for t in &toks {
        if t.span.line != current_line {
            current_line = t.span.line;
            kw_de_decl = None;
        }
        match &t.tok {
            Tok::Kw(k) if matches!(k, Kw::Type | Kw::Unit | Kw::Const) => {
                kw_de_decl = Some((k.clone(), t.span.line));
            }
            Tok::Ident(n) if n.as_str() == name => {
                if let Some((_, kl)) = kw_de_decl {
                    if kl == t.span.line {
                        return Some(loc(uri, &rango(t.span, &lines)));
                    }
                }
            }
            Tok::Op(Op::Semi) => kw_de_decl = None,
            _ => {}
        }
    }
    // (5) M48: la ROM — la función vive en un módulo std.* EMBEBIDO, pero su
    // fuente `.aba` existe como archivo REAL en disco (checker/stdlib/): la
    // Location apunta AL ARCHIVO REAL (go-to-def de std.* ya no es null).
    for seg in abada_app::stdlib::names() {
        if let Some(src) = abada_app::stdlib::lookup(seg) {
            if let Ok(sm) = parse_module(src) {
                if let Some(f) = sm.functions.iter().find(|f| f.name == name) {
                    for cand in rutas_rom(seg) {
                        if let Ok(rsrc) = std::fs::read_to_string(&cand) {
                            let ls: Vec<&str> = rsrc.split('\n').collect();
                            if let Ok(dtoks) = lex(&rsrc) {
                                if let Some(r) = rango_decl(&dtoks, &name, f.span.line, &ls) {
                                    return Some(loc(&ruta_a_uri(&cand.to_string_lossy()), &r));
                                }
                            }
                        }
                    }
                }
            }
        }
    }
    None
}

/// Rutas candidatas del archivo REAL de un módulo ROM `std.X` → `stdlib/X.aba`
/// (relativa al CARGO_MANIFEST_DIR de abada-tools: checker/crates → checker/).
fn rutas_rom(seg: &str) -> Vec<std::path::PathBuf> {
    let archivo = format!("{}.aba", seg.trim_start_matches("std."));
    let mut v = Vec::new();
    if let Ok(mfd) = std::env::var("CARGO_MANIFEST_DIR") {
        let p = std::path::Path::new(&mfd);
        if let Some(b) = p.parent().and_then(|x| x.parent()) {
            v.push(b.join("stdlib").join(&archivo));
        }
    }
    v.push(std::path::PathBuf::from(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../../stdlib"
    ))
    .join(&archivo));
    v
}

/// textDocument/documentHighlight → TODAS las ocurrencias del SÍMBOLO bajo
/// el cursor resuelto POR SCOPE (M48 — ya no léxico): (1) parámetro o
/// (2) binding let/var DENTRO de la función que encierra (un `let` resalta
/// desde su decl; un param, todo el cuerpo); (3) decl de módulo
/// (function/unit/type/const/property) en TODO el archivo. kind 1 = Text.
/// Un nombre sin decl resolvible en el archivo → vacío (honesto).
fn resaltar(text: &str, line0: u32, char0: u32) -> String {
    let name = match token_en(text, line0, char0) {
        Some(TokenHit::Ident(n)) => n,
        _ => return "[]".to_string(),
    };
    let lines: Vec<&str> = text.split('\n').collect();
    let toks = match lex(text) {
        Ok(t) => t,
        Err(_) => return "[]".to_string(),
    };
    let m = match parse_module(text) {
        Ok(m) => m,
        Err(_) => return "[]".to_string(),
    };
    let l = line0 + 1;
    let mut items: Vec<String> = Vec::new();
    // ¿la función que encierra la línea del cursor? (las funciones no anidan:
    // cada una vive de su línea de decl hasta la línea de la siguiente)
    let fs: Vec<&abada_lang::ast::FunctionDecl> = m.functions.iter().collect();
    let mut f_actual: Option<&abada_lang::ast::FunctionDecl> = None;
    let mut fin_actual = u32::MAX;
    for (i, f) in fs.iter().enumerate() {
        let fin = fs.get(i + 1).map(|g| g.span.line).unwrap_or(u32::MAX);
        if f.span.line <= l && l < fin {
            f_actual = Some(f);
            fin_actual = fin;
        }
    }
    if let Some(f) = f_actual {
        // (1) parámetro: TODO el cuerpo de la función (decl + usos)
        if f.params.iter().any(|(pn, _)| *pn == name) {
            for t in &toks {
                if let Tok::Ident(n) = &t.tok {
                    if n.as_str() == name && t.span.line >= f.span.line && t.span.line < fin_actual {
                        items.push(format!("{{\"range\":{},\"kind\":1}}", rango(t.span, &lines)));
                    }
                }
            }
            return format!("[{}]", items.join(","));
        }
        // (2) let/var: la ÚLTIMA decl antes del cursor (scope real con
        // re-declaración: el binding activo en el cursor)
        let mut desde: Option<u32> = None;
        for st in &f.body {
            if st.span.line > l {
                break;
            }
            let es = match &st.kind {
                StmtKind::Let { name: ln, .. } => ln == &name,
                StmtKind::Var { name: vn, .. } => vn == &name,
                _ => false,
            };
            if es {
                desde = Some(st.span.line);
            }
        }
        if let Some(d) = desde {
            for t in &toks {
                if let Tok::Ident(n) = &t.tok {
                    if n.as_str() == name && t.span.line >= d && t.span.line < fin_actual {
                        items.push(format!("{{\"range\":{},\"kind\":1}}", rango(t.span, &lines)));
                    }
                }
            }
            return format!("[{}]", items.join(","));
        }
    }
    // (3) decl de módulo: la función (también hacia adelante) o la decl de
    // unit/type/const/property — TODAS las ocurrencias del archivo
    let es_modulo = m.functions.iter().any(|f| f.name == name)
        || m.units.iter().any(|u| u.name == name)
        || m.types.iter().any(|t| t.name == name)
        || m.consts.iter().any(|c| c.name == name)
        || m.properties.iter().any(|p| p.name == name);
    if es_modulo {
        for t in &toks {
            if let Tok::Ident(n) = &t.tok {
                if n.as_str() == name {
                    items.push(format!("{{\"range\":{},\"kind\":1}}", rango(t.span, &lines)));
                }
            }
        }
        return format!("[{}]", items.join(","));
    }
    "[]".to_string()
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

// ─── M48 Fase B: semanticTokens (highlight semántico, full) ─────────────────

/// Leyenda de tipos de token — ÍNDICES ESTABLES de la propuesta M48
/// (la copia viva vive en `initialize`; esta es la referencia documental):
/// 1=type, 7=parameter, 8=variable, 9=function, 11=property, 12=string,
/// 13=number, 14=keyword, 16=comment (los slots restantes son relleno).
#[allow(dead_code)]
const SEM_TT: [&str; 17] = [
    "namespace", "type", "class", "enum", "interface", "struct", "event",
    "parameter", "variable", "function", "method", "property", "string",
    "number", "keyword", "modifier", "comment",
];

/// Longitud (en chars) del token — el campo `length` de semanticTokens.
fn tok_len(t: &Tok) -> u32 {
    match t {
        Tok::Ident(s) => s.chars().count() as u32,
        Tok::Str(s) => s.chars().count() as u32 + 2, // las comillas
        Tok::Char(b) => {
            // M50: `#c` = 2 chars; los 4 escapes (`\"` `\\` `\n` `\t`) = 3.
            if matches!(b, b'"' | b'\\' | 10 | 9) { 3 } else { 2 }
        }
        Tok::Num(n) => abada_domain::decimal::fmt_val(n.m, n.s).chars().count() as u32,
        Tok::FNum(v, w) => format!("{}f{}", v, w).chars().count() as u32,
        Tok::Kw(k) => k.display().chars().count() as u32 - 2, // display añade backticks
        Tok::Op(o) => o.display().chars().count() as u32,
        Tok::Eof => 0,
    }
}

/// textDocument/semanticTokens/full — clasificación LÉXICA CON CONTEXTO:
/// keywords/numbers/strings directos; idents por vecinos (`function X(` y
/// `X(` → function, `unit|type X` → type, `const|property X` → variable,
/// `n : ` tras `(`|`,` → parameter, `p.q` → property, resto → variable);
/// los comentarios `--` de la trivia como comment. Delta-encoding estándar.
fn semantico(text: &str) -> String {
    let (toks, coms) = match lex_trivia(text) {
        Ok(p) => p,
        Err(_) => return "{\"data\":[]}".to_string(),
    };
    let mut hits: Vec<(u32, u32, u32, u32)> = Vec::new();
    for (i, t) in toks.iter().enumerate() {
        let tipo: u32 = match &t.tok {
            Tok::Kw(_) => 14,
            Tok::Num(_) | Tok::FNum(..) => 13,
            Tok::Str(_) => 12,
            Tok::Char(_) => 12,
            Tok::Ident(_) => {
                let prev = if i > 0 { Some(&toks[i - 1].tok) } else { None };
                let next = toks.get(i + 1).map(|x| &x.tok);
                match (prev, next) {
                    (Some(Tok::Kw(Kw::Function)), _) => 9,
                    (Some(Tok::Kw(Kw::Unit)) | Some(Tok::Kw(Kw::Type)), _) => 1,
                    (Some(Tok::Kw(Kw::Const)) | Some(Tok::Kw(Kw::Property)), _) => 8,
                    (
                        Some(Tok::Op(Op::LParen)) | Some(Tok::Op(Op::Comma)),
                        Some(Tok::Op(Op::Colon)),
                    ) => 7,
                    (Some(Tok::Op(Op::Dot)), _) => 11,
                    (_, Some(Tok::Op(Op::LParen))) => 9,
                    _ => 8,
                }
            }
            _ => continue,
        };
        hits.push((t.span.line - 1, t.span.col - 1, tok_len(&t.tok), tipo));
    }
    for c in &coms {
        hits.push((c.line - 1, c.col - 1, c.text.chars().count() as u32 + 2, 16));
    }
    hits.sort_by_key(|h| (h.0, h.1));
    let mut data: Vec<String> = Vec::new();
    let (mut pl, mut pc) = (0u32, 0u32);
    for (l, c, len, tt) in &hits {
        let dl = l - pl;
        let dc = if dl == 0 { c - pc } else { *c };
        data.push(format!("{},{},{},{},0", dl, dc, len, tt));
        (pl, pc) = (*l, *c);
    }
    format!("{{\"data\":[{}]}}", data.join(","))
}
