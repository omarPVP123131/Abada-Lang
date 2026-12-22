//! M35 — `abada audit`: la superficie de confianza de Ábada (el destilado
//! de `#print axioms` de Lean). "Lo que no está demostrado no se presume"
//! hecho COMANDO: el audit consulta TODO lo que el manifiesto ya registra
//! y lo presenta como un veredicto consultable — sin posturas, sin
//! presunción, con las obligaciones declaradas por su nombre.
//!
//! Secciones (todas deterministas):
//!   * kernel  — huella FNV-1a 64 de kernel.rs y backend_c.rs EMBEBIDAS en
//!     el binario en tiempo de compilación (el binario porta su propia
//!     prueba); el espejo C queda bajo la prueba diferencial de la suite
//!     (M11/M32: gcc compila el C emitido y se compara bit a bit).
//!   * check   — veredicto del checker sobre la clausura completa.
//!   * contratos — ensures de M34: descargadas en firma vs obligaciones
//!     que descarga cada call site.
//!   * assumes — obligaciones `assume(...)` pendientes, con función,
//!     condición y línea (el "sorry" declarado, nunca oculto).
//!   * estrategias — conteo de 'round / 'div / checked / saturate /
//!     auto-descargado (minería textual del manifiesto, documentada).
//!   * externals — llamadas `leer_csv` (superficie E0802), módulos std.*
//!     de la ROM y estado del vendor (abada.lock + pkg verify).
//!   * rng     — std.random presente = determinismo con semilla fija.
//!   * veredicto — CONFIANZA COMPLETA / CONFIANZA PARCIAL (saturate) /
//!     OBLIGACIONES DECLARADAS / FALLA. FIX rc.2 (grieta A): una obligación
//!     de call site sin NINGÚN descargador jamás certifica completa.
//!
//! Con `--prove` el audit INTENTA la descarga por intervalos exactos
//! antes de reportar (mismo motor que el checker).

use abada_checker::app::check;
use abada_checker::app::link;
use abada_checker::lang::ast::{Expr, ExprKind, Module, Stmt, StmtKind};
use abada_checker::tools::pkg::fnv1a64;

/// El núcleo exacto y su espejo C, EMBEBIDOS: el binario porta la huella
/// de lo que compiló (la confianza no se delega: se lee).
const KERNEL_SRC: &str = include_str!("../crates/abada-ir/src/kernel.rs");
const BACKEND_SRC: &str = include_str!("../crates/abada-ir/src/backend_c.rs");

/// Llamadas `leer_csv` en un módulo (recorrido completo del AST).
fn contar_leer_csv(m: &Module) -> usize {
    m.functions.iter().map(|f| stmts(&f.body)).sum()
}

fn stmts(body: &[Stmt]) -> usize {
    body.iter().map(stmt).sum()
}

fn stmt(s: &Stmt) -> usize {
    match &s.kind {
        StmtKind::Let { init, .. } => expr(init),
        StmtKind::Var { init, .. } => expr(init),
        StmtKind::Assign { expr: e, .. } => expr(e),
        StmtKind::SetIndex { row, col, expr: e, .. } => expr(row) + expr(col) + expr(e),
        StmtKind::For { body, .. } => stmts(body),
        StmtKind::While { cond, body } => expr(cond) + stmts(body),
        StmtKind::Case { scrutinee, alts } => {
            expr(scrutinee) + alts.iter().map(|a| stmts(&a.body)).sum::<usize>()
        }
        StmtKind::Return(Some(e)) => expr(e),
        StmtKind::Return(None) => 0,
        StmtKind::Assume { cond } => expr(cond),
        StmtKind::Print { args } => args.iter().map(|a| expr(a)).sum(),
        StmtKind::If { cond, then_body, else_body } => expr(cond) + stmts(then_body) + stmts(else_body),
    }
}

fn expr(e: &Expr) -> usize {
    let hijos: Vec<&Expr> = match &e.kind {
        ExprKind::Literal(..)
        | ExprKind::FLit { .. }
        | ExprKind::StrLit(_)
        | ExprKind::CharLit(_)
        | ExprKind::Ident(_)
        | ExprKind::True
        | ExprKind::False => vec![],
        ExprKind::Neg(x) => vec![x.as_ref()],
        ExprKind::Iv { lo: a, hi: b } => vec![a.as_ref(), b.as_ref()],
        ExprKind::All { binders: _, body: x } | ExprKind::Exists { binders: _, body: x } => vec![x.as_ref()],
        ExprKind::And(a, b) | ExprKind::Or(a, b) => vec![a.as_ref(), b.as_ref()],
        ExprKind::Bin { lhs: a, rhs: b, .. } => vec![a.as_ref(), b.as_ref()],
        ExprKind::Not(x)
        | ExprKind::Checked(x)
        | ExprKind::Saturate(x)
        | ExprKind::Assume(x)
        | ExprKind::Propagate(x) => vec![x.as_ref()],
        ExprKind::Pow { base, .. } => vec![base.as_ref()],
        ExprKind::Call { args, .. } => args.iter().collect(),
        ExprKind::Method { recv, args, .. } => {
            let mut v = vec![recv.as_ref()];
            v.extend(args.iter());
            v
        }
        ExprKind::Index { recv, row, col } => vec![recv.as_ref(), row.as_ref(), col.as_ref()],
        ExprKind::Attr { recv, args, .. } => {
            let mut v = vec![recv.as_ref()];
            v.extend(args.iter());
            v
        }
        ExprKind::Cmp { lhs, rhs, .. } => vec![lhs.as_ref(), rhs.as_ref()],
        ExprKind::MatrixLit(rows) => rows.iter().flatten().collect(),
    };
    let propio = match &e.kind {
        ExprKind::Call { func, .. } if func == "leer_csv" => 1,
        _ => 0,
    };
    propio + hijos.iter().map(|c| expr(c)).sum::<usize>()
}

/// El audit completo: reporte determinista + veredicto (Ok => el fuente
/// verifica, aunque declare obligaciones; Err solo si la clausura falla).
pub fn run(path: &str, prove: bool) -> Result<(String, bool), String> {
    let project =
        link::discover(path).map_err(|e| format!("E0100: la clausura del proyecto falla: {}", e))?;
    let flat = link::flatten(&project.deps);
    let outcome = check::check_project(&project.main, &flat, prove);

    let mut r = String::new();
    r.push_str(&format!("══ AUDIT — {} ══\n", project.main.name));
    r.push_str(&format!("fuente:       {}\n", path));
    r.push_str(&format!(
        "kernel:       {} (kernel.rs) · {} (backend_c.rs) · espejo C bajo prueba diferencial (M11/M32)\n",
        fnv1a64(KERNEL_SRC),
        fnv1a64(BACKEND_SRC)
    ));

    if outcome.ok {
        r.push_str(&format!(
            "check:        OK · {} nota(s) en manifiesto\n",
            outcome.notes.len()
        ));
    } else {
        r.push_str(&format!(
            "check:        FALLA · {} diagnóstico(s)\n",
            outcome.diags.len()
        ));
    }

    // contratos (M34) del módulo principal
    let ensures: usize = project.main.functions.iter().map(|f| f.ensures.len()).sum();
    let demostradas = outcome
        .notes
        .iter()
        .filter(|n| n.contains("DEMOSTRADA en la firma"))
        .count();
    let oblig_call = outcome
        .notes
        .iter()
        .filter(|n| n.contains("NO demostrable en la firma"))
        .count();
    r.push_str(&format!(
        "contratos:    {} ensures · {} descargada(s) en firma · {} obligación(es) de call site\n",
        ensures, demostradas, oblig_call
    ));
    // FIX rc.2 (grieta A): obligaciones que NADIE descargó — ni la firma
    // (no demostrable) ni NINGÚN call site del módulo (no hay / no bastan).
    // Los call sites externos heredan la obligación: el veredicto no la
    // puede contar como cubierta.
    let sin_desc = &outcome.undischarged_call_obligations;
    r.push_str(&format!(
        "pendientes:   {} obligación(es) de call site SIN descargar (ningún call site del módulo las cubre)\n",
        sin_desc.len()
    ));

    // assumes: el sorry declarado, por su nombre
    r.push_str(&format!(
        "assumes:      {} obligación(es) de prueba\n",
        outcome.assumes.len()
    ));
    for a in &outcome.assumes {
        let lin = format!(" (línea {})", a.span.line);
        r.push_str(&format!("  · {}: {}{}\n", a.func, a.detail, lin));
    }

    // estrategias: minería textual del manifiesto (documentada en ARQUITECTURA)
    let is_auto = |n: &str| n.contains("auto-descargado") || n.contains("DESCARGADO por --prove");
    let cnt = |f: &dyn Fn(&String) -> bool| outcome.notes.iter().filter(|n| f(n)).count();
    let n_round = cnt(&|n: &String| n.contains("'round"));
    let n_div = cnt(&|n: &String| n.contains("'div"));
    let n_checked = cnt(&|n: &String| n.contains("checked") && !is_auto(n));
    let n_sat = cnt(&|n: &String| n.contains("saturate"));
    let n_auto = cnt(&|n: &String| is_auto(n));
    r.push_str(&format!(
        "estrategias:  'round={} · 'div={} · checked={} · saturate={} · auto-descargado={}\n",
        n_round, n_div, n_checked, n_sat, n_auto
    ));

    // externals: CSV (superficie E0802), ROM std.* y vendor
    let rom = project.main.imports.iter().filter(|i| i.starts_with("std.")).count();
    let csv = contar_leer_csv(&project.main)
        + flat.iter().map(|m| contar_leer_csv(m)).sum::<usize>();
    let dir = std::path::Path::new(path)
        .parent()
        .unwrap_or(std::path::Path::new("."))
        .to_path_buf();
    let vendor = if dir.join(abada_checker::tools::pkg::LOCK).exists() {
        match abada_checker::tools::pkg::verify(&dir) {
            Ok(rep) => format!("lock presente · {}", rep.trim()),
            Err(e) => format!("lock presente · verify FALLA: {}", e),
        }
    } else {
        "sin abada.lock (no es un paquete vendorizado)".to_string()
    };
    r.push_str(&format!(
        "externals:    csv={} · rom={} módulo(s) std.* · vendor: {}\n",
        csv, rom, vendor
    ));

    // rng: el determinismo como política
    let rng = if project.main.imports.iter().any(|i| i.contains("random")) {
        "std.random — LCG determinista con semilla fija (reproducible bit a bit)"
    } else {
        "ausente"
    };
    r.push_str(&format!("rng:          {}\n", rng));

    // veredicto
    if !outcome.ok {
        r.push_str(&format!(
            "veredicto:    FALLA DE VERIFICACIÓN — {} diagnóstico(s) pendientes\n",
            outcome.diags.len()
        ));
        return Ok((r, false));
    }
    // FIX rc.2 (grieta A + C): el veredicto cuenta TODAS las obligaciones
    // vivas — assumes declarados, call sites sin descargar y saturate (el
    // recorte es explícito y registrado, pero NO certificado).
    let pend = sin_desc.len();
    if outcome.assumes.is_empty() && pend == 0 && n_sat == 0 {
        r.push_str("veredicto:    CONFIANZA COMPLETA — 0 obligaciones sin descargar\n");
    } else if outcome.assumes.is_empty() && pend == 0 {
        r.push_str(&format!(
            "veredicto:    CONFIANZA PARCIAL — saturate={} recorta valores: pérdida EXPLÍCITA pero no certificada\n",
            n_sat
        ));
    } else {
        r.push_str(&format!(
            "veredicto:    OBLIGACIONES DECLARADAS: {} — honestidad sobre presunción (--prove las intenta descargar)\n",
            outcome.assumes.len() + pend
        ));
        for (f, p) in sin_desc {
            r.push_str(&format!(
                "  · call site sin descargar: `{f}` — property `{p}` no se demostró en la firma y NINGÚN call site del módulo la descarga (los call sites externos heredan la obligación)\n"
            ));
        }
        if n_sat > 0 {
            r.push_str(&format!(
                "  · saturate={n_sat}: recorte de valor EXPLÍCITO pero no certificado — el manifiesto lo registra, el veredicto no lo cubre\n"
            ));
        }
    }
    Ok((r, true))
}
