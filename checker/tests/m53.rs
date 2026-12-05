//! Batería M53: O-7 CERTIFICADO — las cotas `where` INLINE en la firma.
//!
//! La cota `Decimal<D, F> where lo .. hi` vale EN CUALQUIER posición de
//! tipo del parámetro (o del retorno, o del elemento de un Matrix): el
//! parámetro lleva SU contrato sin necesidad de bautizar un tipo intermedio.
//! Este hito demuestra y LOCKEA el circuito completo:
//!
//! 1. FIRMA PURA: `ensures prop(a, b)` se descarga SOLO con las cotas
//!    inline declaradas (intervalos exactos — nota "DEMOSTRADA en la
//!    firma"). Si las cotas NO alcanzan, la nota honesta lo dice ("NO
//!    demostrable en la firma") y la obligación se descarga en cada call
//!    site — el sistema sigue sound end-to-end (diseño M34).
//! 2. CALL SITE: un argumento fuera de la cota inline del parámetro es
//!    E0501 con el rango del DESTINO mostrado — la cota inline es el
//!    contrato que el llamador debe respetar.
//! 3. RETORNO: la cota inline del retorno es el contrato de destino del
//!    cuerpo (E0501 si el intervalo inferido no cabe).
//! 4. MATRIX: la cota inline en el ELEMENTO alimenta la inferencia.
//! 5. PKG: el contrato (con sus cotas inline) VIAJA con el paquete — el
//!    consumidor lo verifica al fetch (M52) y sus call sites lo respetan
//!    (E0501/E0209 cross-module).
//! 6. HONESTIDAD EN VISTA: el hover muestra la cota (`show()` O-7) — el
//!    editor dice exactamente cuánto sabe el tipo.
//! 7. FMT: la forma canónica conserva las cotas inline, byte a byte.

use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Child, ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
use std::time::Duration;

use abada_checker::app::check::{self, CheckOutcome};
use abada_checker::syntax::parse_module;

const BIN: &str = env!("CARGO_BIN_EXE_abada_checker");
const TIMEOUT: Duration = Duration::from_secs(60);

// ─── API de librería (las notas de la firma viven en CheckOutcome) ───────────

fn check_src(src: &str) -> CheckOutcome {
    let m = parse_module(src).expect("parse");
    check::check_module_prove(&m, false)
}

fn notas(out: &CheckOutcome) -> String {
    out.notes.join(" | ")
}

// ─── Helpers de proceso (patrón m46/m52) ─────────────────────────────────────

fn cli(args: &[&str]) -> (bool, String, String) {
    let out = std::process::Command::new(BIN)
        .args(args)
        .output()
        .expect("invocar CLI");
    (
        out.status.success(),
        String::from_utf8_lossy(&out.stdout).replace("\r\n", "\n"),
        String::from_utf8_lossy(&out.stderr).replace("\r\n", "\n"),
    )
}

/// Dir temporal ÚNICO por test (el CI destapó las carreras entre tests
/// paralelos del mismo binario).
fn dir_de(tag: &str) -> PathBuf {
    let d = std::env::temp_dir().join(format!("abada-m53-{}-{}", tag, std::process::id()));
    let _ = std::fs::remove_dir_all(&d);
    std::fs::create_dir_all(&d).expect("tmpdir");
    d
}

/// Escribe el módulo y corre `--check`. Devuelve (ok, stdout, stderr).
fn chequear(tag: &str, src: &str) -> (bool, String, String) {
    let dir = dir_de(tag);
    let f = dir.join("mod.aba");
    std::fs::write(&f, src).expect("escribir módulo");
    cli(&["--check", f.to_str().expect("ruta")])
}

/// El paquete CON COTAS INLINE: la firma ES el contrato (sin tipos
/// intermedios bautizados). Firma: a ∈ [0, 100000], b ∈ [0, 500] —
/// la ensures NO se demuestra en la firma (a puede ser 0 y b 500):
/// la compuerta real es el call site (diseño M34, honesto).
const LIBCOT: &str = r#"module libcot;
property no_negativo (a : Decimal<6, 2>, b : Decimal<6, 2>) : a >= b;
export function saldo (a : Decimal<6, 2> where 0.0 .. 100000.0, b : Decimal<6, 2> where 0.0 .. 500.0) -> Decimal<8, 2>
    ensures no_negativo(a, b);
is
begin
    return a - b;
end saldo;
"#;

/// El paquete cuya firma SÍ se demuestra a solas: min(a)=500 ≥ max(b)=500
/// ⇒ a ≥ b para TODO el dominio declarado — demostración PURA de firma.
const LIBPUR: &str = r#"module libpur;
property no_negativo (a : Decimal<6, 2>, b : Decimal<6, 2>) : a >= b;
export function reservado (a : Decimal<6, 2> where 500.0 .. 100000.0, b : Decimal<6, 2> where 0.0 .. 500.0) -> Decimal<8, 2>
    ensures no_negativo(a, b);
is
begin
    return a - b;
end reservado;
"#;

// ─── 1. FIRMA PURA ───────────────────────────────────────────────────────────

#[test]
fn m53_firma_pura_demuestra_con_cotas_inline() {
    let out = check_src(LIBPUR);
    assert!(out.ok, "las cotas inline prueban la ensures: {:?}", out.diags);
    assert!(
        notas(&out).contains("property no_negativo DEMOSTRADA en la firma"),
        "la descarga de firma con cotas inline es DEMOSTRADA: {}",
        notas(&out)
    );
}

#[test]
fn m53_firma_que_no_alcanza_nota_honesta() {
    // a ∈ [0, 100000], b ∈ [0, 500]: a ≥ b NO se sigue de la firma —
    // el checker lo DICE (nota) y deja la obligación en los call sites
    // (que sí deciden con intervalos reales: tests de abajo). Fail-open
    // DOCUMENTADO del diseño M34: la compuerta dura es el call site.
    let out = check_src(LIBCOT);
    assert!(out.ok, "acepta con la nota honesta: {:?}", out.diags);
    assert!(
        notas(&out).contains("property no_negativo NO demostrable en la firma"),
        "la nota honesta: {}",
        notas(&out)
    );
}

#[test]
fn m53_cota_invertida_es_e0201() {
    let src = r#"module inv;
export function f (a : Decimal<6, 2> where 10.0 .. 0.0) -> Decimal<6, 2>
is
begin
    return a;
end f;
"#;
    let (ok, out, err) = chequear("inv", src);
    assert!(!ok, "la cota invertida debía fallar: {}{}", out, err);
    let todo = format!("{}{}", out, err);
    assert!(todo.contains("E0201"), "E0201: {}", todo);
    assert!(todo.contains("cota where invertida"), "mensaje: {}", todo);
}

// ─── 2. CALL SITE: la cota inline es el contrato del llamador ────────────────

#[test]
fn m53_caller_fuera_de_cota_primer_param_e0501() {
    let consumidor = r#"module c;
import libcot.*;
function uso() -> Decimal<8, 2> is
begin
    return saldo(200000.00, 1.00);
end uso;
"#;
    let dir = dir_de("caller-a");
    std::fs::write(dir.join("libcot.aba"), LIBCOT).expect("libcot");
    std::fs::write(dir.join("c.aba"), consumidor).expect("c");
    let f = dir.join("c.aba");
    let (ok, out, err) = cli(&["--check", f.to_str().expect("ruta")]);
    assert!(!ok, "200000 fuera de [0, 100000] debía fallar: {}{}", out, err);
    let todo = format!("{}{}", out, err);
    assert!(todo.contains("E0501"), "E0501: {}", todo);
    // el destino es la COTA INLINE del parámetro del callee
    assert!(
        todo.contains("rango destino: [0.00 .. 100000.00] (Decimal<6, 2>)"),
        "la cota inline del paquete como destino: {}",
        todo
    );
}

#[test]
fn m53_caller_fuera_de_cota_segundo_param_e0501() {
    let consumidor = r#"module c;
import libcot.*;
function uso() -> Decimal<8, 2> is
begin
    return saldo(5.00, 600.00);
end uso;
"#;
    let dir = dir_de("caller-b");
    std::fs::write(dir.join("libcot.aba"), LIBCOT).expect("libcot");
    std::fs::write(dir.join("c.aba"), consumidor).expect("c");
    let f = dir.join("c.aba");
    let (ok, out, err) = cli(&["--check", f.to_str().expect("ruta")]);
    assert!(!ok, "600 fuera de [0, 500] debía fallar: {}{}", out, err);
    let todo = format!("{}{}", out, err);
    assert!(todo.contains("E0501"), "E0501: {}", todo);
    assert!(
        todo.contains("rango destino: [0.00 .. 500.00] (Decimal<6, 2>)"),
        "la cota del segundo parámetro: {}",
        todo
    );
}

#[test]
fn m53_exec_satisfecho_4_00() {
    let consumidor = r#"module c;
import libcot.*;
function uso() -> Decimal<8, 2> is
begin
    return saldo(5.00, 1.00);
end uso;
"#;
    let dir = dir_de("exec-ok");
    std::fs::write(dir.join("libcot.aba"), LIBCOT).expect("libcot");
    std::fs::write(dir.join("c.aba"), consumidor).expect("c");
    let f = dir.join("c.aba");
    let (ok, out, err) = cli(&["--exec", f.to_str().expect("ruta"), "uso", "[]"]);
    assert!(ok, "saldo(5, 1) debía correr: {}{}", out, err);
    assert_eq!(out.trim(), "4.00", "oráculo exacto: {}", out);
}

#[test]
fn m53_e0209_contraejemplo_con_cotas_reales() {
    let consumidor = r#"module c;
import libcot.*;
function uso() -> Decimal<8, 2> is
begin
    return saldo(1.00, 5.00);
end uso;
"#;
    let dir = dir_de("e0209");
    std::fs::write(dir.join("libcot.aba"), LIBCOT).expect("libcot");
    std::fs::write(dir.join("c.aba"), consumidor).expect("c");
    let f = dir.join("c.aba");
    let (ok, out, err) = cli(&["--check", f.to_str().expect("ruta")]);
    assert!(!ok, "saldo(1, 5) viola no_negativo: {}{}", out, err);
    let todo = format!("{}{}", out, err);
    assert!(todo.contains("E0209"), "E0209: {}", todo);
    assert!(todo.contains("no_negativo"), "la propiedad: {}", todo);
    assert!(todo.contains("a ∈ [1.00 .. 1.00]"), "contraejemplo a: {}", todo);
    assert!(todo.contains("b ∈ [5.00 .. 5.00]"), "contraejemplo b: {}", todo);
    assert!(todo.contains("a ≥ b"), "cuerpo renderizado: {}", todo);
}

// ─── 3. RETORNO con cota inline: el contrato de destino del cuerpo ───────────

#[test]
fn m53_retorno_con_cota_es_el_destino_e0501() {
    let src = r#"module ret;
export function nunca_negativo (a : Decimal<6, 2> where 0.0 .. 10.0, b : Decimal<6, 2> where 0.0 .. 10.0) -> Decimal<7, 2> where 0.0 .. 5.0
is
begin
    return a - b;
end nunca_negativo;
"#;
    let (ok, out, err) = chequear("ret-bad", src);
    assert!(!ok, "a − b ∈ [−10 .. 10] no cabe en [0 .. 5]: {}{}", out, err);
    let todo = format!("{}{}", out, err);
    assert!(todo.contains("E0501"), "E0501: {}", todo);
    assert!(
        todo.contains("rango destino: [0.00 .. 5.00]"),
        "la cota inline del RETORNO es el destino: {}",
        todo
    );
}

#[test]
fn m53_retorno_con_cota_satisfecho_exec_6_50() {
    let src = r#"module ret;
export function dentro (a : Decimal<6, 2> where 5.0 .. 10.0) -> Decimal<6, 2> where 0.0 .. 10.0
is
begin
    return a - 1.00;
end dentro;
"#;
    let dir = dir_de("ret-ok");
    let f = dir.join("ret.aba");
    std::fs::write(&f, src).expect("escribir");
    let (ok, out, err) = cli(&["--check", f.to_str().expect("ruta")]);
    assert!(ok, "[4 .. 9] cabe en [0 .. 10]: {}{}", out, err);
    let (ok, out, err) = cli(&["--exec", f.to_str().expect("ruta"), "dentro", "[7.50]"]);
    assert!(ok, "exec: {}{}", out, err);
    assert_eq!(out.trim(), "6.50", "oráculo exacto: {}", out);
}

// ─── 4. MATRIX: la cota inline en el ELEMENTO alimenta la inferencia ─────────

const LIBMAT: &str = r#"module libmat;
export function total (v : Matrix<4, 2, Decimal<8, 3> where 0.0 .. 10.0>) -> Decimal<12, 3>
is
begin
    return sum(v);
end total;
"#;

#[test]
fn m53_matrix_elemento_con_cota_acepta() {
    let (ok, out, err) = chequear("mat-ok", LIBMAT);
    assert!(ok, "Matrix con cota en el elemento: {}{}", out, err);
}

#[test]
fn m53_matrix_suma_contra_cota_de_retorno_e0501() {
    // 8 elementos ≤ 10 cada uno ⇒ sum ∈ [0 .. 80]: no cabe en [0 .. 50]
    let src = r#"module mat;
export function media50 (v : Matrix<4, 2, Decimal<8, 3> where 0.0 .. 10.0>) -> Decimal<9, 3> where 0.0 .. 50.0
is
begin
    return sum(v);
end media50;
"#;
    let (ok, out, err) = chequear("mat-bad", src);
    assert!(!ok, "sum ∈ [0 .. 80] no cabe en [0 .. 50]: {}{}", out, err);
    let todo = format!("{}{}", out, err);
    assert!(todo.contains("E0501"), "E0501: {}", todo);
    assert!(todo.contains("rango destino: [0.000 .. 50.000]"), "destino: {}", todo);
}

// ─── 5. PKG: el contrato con cotas inline VIAJA y se aplica ──────────────────

fn publicar(tag: &str, name: &str, src: &str, version: &str) -> PathBuf {
    let reg = dir_de(&format!("{}-reg", tag));
    let paq = dir_de(&format!("{}-pkg", tag));
    std::fs::write(paq.join(format!("{}.aba", name)), src).expect("módulo");
    std::fs::write(
        paq.join("abada.pkg"),
        format!("{{\"pkg\":\"{}\",\"version\":\"{}\",\"entry\":null,\"deps\":[]}}\n", name, version),
    )
    .expect("manifiesto");
    let (ok, out, err) = cli(&["pkg", "publish", paq.to_str().expect("ruta"), reg.to_str().expect("ruta")]);
    assert!(ok, "el publish debía salir: {}{}", out, err);
    reg
}

fn consumidor_con(tag: &str, reg: &PathBuf, version: &str, cuerpo: &str) -> (PathBuf, PathBuf) {
    // '/' siempre: un path con '\' crudo dentro de JSON no es JSON válido
    let cons = dir_de(&format!("{}-cons", tag));
    std::fs::write(cons.join("main.aba"), cuerpo).expect("main");
    std::fs::write(
        cons.join("abada.pkg"),
        format!(
            "{{\"pkg\":\"consumidor\",\"version\":\"0.1.0\",\"entry\":\"main.aba\",\"registry\":\"{}\",\"deps\":[{{\"name\":\"libcot\",\"version\":\"{}\"}}]}}\n",
            reg.to_str().expect("ruta").replace('\\', "/"),
            version
        ),
    )
    .expect("manifiesto del consumidor");
    let (ok, out, err) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(ok, "el fetch debía salir: {}{}", out, err);
    let main = cons.join("main.aba");
    (cons, main)
}

#[test]
fn m53_pkg_publish_registra_el_contrato_con_cotas() {
    // el publish REPORTA el contrato; el list lo muestra por versión
    let reg = dir_de("pkg-pub-reg");
    let paq = dir_de("pkg-pub-pkg");
    std::fs::write(paq.join("libcot.aba"), LIBCOT).expect("módulo");
    std::fs::write(
        paq.join("abada.pkg"),
        "{\"pkg\":\"libcot\",\"version\":\"1.0.0\",\"entry\":null,\"deps\":[]}\n",
    )
    .expect("manifiesto");
    let (ok, out, err) = cli(&["pkg", "publish", paq.to_str().expect("ruta"), reg.to_str().expect("ruta")]);
    assert!(ok, "publish: {}{}", out, err);
    assert!(
        out.contains("contrato: 1 propiedades, 1 ensures, 0 assume"),
        "el reporte del publish: {}",
        out
    );
    let (ok, out, _) = cli(&["pkg", "list", reg.to_str().expect("ruta")]);
    assert!(ok, "{}", out);
    assert!(
        out.contains("(props: 1, ensures: 1, assume: 0)"),
        "list con contrato: {}",
        out
    );
}

#[test]
fn m53_pkg_fetch_verifica_y_la_cota_se_aplica_al_consumidor() {
    let reg = publicar("pkg-fetch", "libcot", LIBCOT, "1.0.0");
    let (cons, _main) = consumidor_con(
        "pkg-fetch",
        &reg,
        "1.0.0",
        "module consumidor;\nimport libcot.*;\nfunction uso() -> Decimal<8, 2> is\nbegin\n    return saldo(5.00, 1.00);\nend uso;\n",
    );
    let (ok, out, _) = cli(&["pkg", "fetch", cons.to_str().expect("ruta")]);
    assert!(ok, "{}", out);
    assert!(
        out.contains("contrato verificado: 1 props, 1 ensures, 0 assume"),
        "la verificación del fetch: {}",
        out
    );
}

#[test]
fn m53_pkg_cota_inline_fuera_e0501_cross_module() {
    let reg = publicar("pkg-e0501", "libcot", LIBCOT, "1.0.0");
    let (_cons, main) = consumidor_con(
        "pkg-e0501",
        &reg,
        "1.0.0",
        "module consumidor;\nimport libcot.*;\nfunction uso() -> Decimal<8, 2> is\nbegin\n    return saldo(200000.00, 1.00);\nend uso;\n",
    );
    let (ok, out, err) = cli(&["--check", main.to_str().expect("ruta")]);
    assert!(!ok, "la cota inline del PAQUETE obliga al consumidor: {}{}", out, err);
    let todo = format!("{}{}", out, err);
    assert!(todo.contains("E0501"), "E0501: {}", todo);
    assert!(
        todo.contains("rango destino: [0.00 .. 100000.00] (Decimal<6, 2>)"),
        "la cota del paquete como destino: {}",
        todo
    );
}

#[test]
fn m53_pkg_e0209_cross_module_con_cotas() {
    let reg = publicar("pkg-e0209", "libcot", LIBCOT, "1.0.0");
    let (_cons, main) = consumidor_con(
        "pkg-e0209",
        &reg,
        "1.0.0",
        "module consumidor;\nimport libcot.*;\nfunction uso() -> Decimal<8, 2> is\nbegin\n    return saldo(1.00, 5.00);\nend uso;\n",
    );
    let (ok, out, err) = cli(&["--check", main.to_str().expect("ruta")]);
    assert!(!ok, "viola la ensures del paquete: {}{}", out, err);
    let todo = format!("{}{}", out, err);
    assert!(todo.contains("E0209"), "E0209: {}", todo);
    assert!(todo.contains("no_negativo"), "propiedad del paquete: {}", todo);
}

#[test]
fn m53_pkg_exec_satisfecho_4_00() {
    let reg = publicar("pkg-exec", "libcot", LIBCOT, "1.0.0");
    let (_cons, main) = consumidor_con(
        "pkg-exec",
        &reg,
        "1.0.0",
        "module consumidor;\nimport libcot.*;\nfunction uso() -> Decimal<8, 2> is\nbegin\n    return saldo(5.00, 1.00);\nend uso;\n",
    );
    let (ok, out, err) = cli(&["--exec", main.to_str().expect("ruta"), "uso", "[]"]);
    assert!(ok, "exec cross-package: {}{}", out, err);
    assert_eq!(out.trim(), "4.00", "oráculo exacto: {}", out);
}

// ─── 6. HONESTIDAD EN VISTA: el hover muestra la cota (show() O-7) ───────────

const HOV: &str = r#"module hov;
export function f (a : Decimal<6, 2> where 0.0 .. 100000.0, m : Matrix<4, 2, Decimal<8, 3> where 0.0 .. 10.0>) -> Decimal<8, 2>
is
begin
    return a;
end f;
"#;

// ─── El editor mínimo de pruebas (el mismo cliente de m27/m28) ───────────────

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
        // '/' siempre: los file-URI son canónicos incluso en Windows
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

#[test]
fn m53_hover_muestra_la_cota_inline() {
    let mut ed = Editor::arrancar();
    ed.inicializar();
    let uri = "file:///tmp/m53_hover.aba";
    ed.abrir(uri, HOV);
    let _ = ed.recibir_hasta("publishDiagnostics");
    // el parámetro `a`: la cota inline EN VISTA (show() O-7)
    let (l, c) = pos_de(HOV, "(a :", 0);
    let resp = ed.hover(10, uri, l, c + 1);
    assert!(
        resp.contains("Decimal<6, 2> where 0.00 .. 100000.00"),
        "el hover del parámetro muestra su contrato: {}",
        resp
    );
    // el parámetro `m`: la cota del ELEMENTO también
    let (l2, c2) = pos_de(HOV, "m :", 0);
    let resp2 = ed.hover(11, uri, l2, c2);
    assert!(
        resp2.contains("Decimal<8, 3> where 0.000 .. 10.000"),
        "el hover del elemento de Matrix: {}",
        resp2
    );
}

// ─── 7. FMT: la forma canónica conserva las cotas inline ─────────────────────

#[test]
fn m53_fmt_conserva_las_cotas_inline_y_es_idempotente() {
    let dir = dir_de("fmt");
    let f = dir.join("libcot.aba");
    std::fs::write(&f, LIBCOT).expect("escribir");
    let p = f.to_str().expect("ruta").to_string();
    let (ok, out1, err1) = cli(&["--fmt", &p]);
    assert!(ok, "fmt: {}{}", out1, err1);
    let f1 = dir.join("uno.aba");
    std::fs::write(&f1, &out1).expect("fmt 1");
    let (ok2, out2, err2) = cli(&["--fmt", f1.to_str().expect("ruta")]);
    assert!(ok2, "fmt 2: {}{}", out2, err2);
    assert_eq!(out1, out2, "fmt idempotente byte a byte");
    assert_eq!(out1.matches(" where ").count(), 2, "las dos cotas inline: {}", out1);
}
