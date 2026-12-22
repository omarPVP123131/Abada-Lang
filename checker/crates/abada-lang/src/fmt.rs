//! M26 — FORMATEADOR CANÓNICO: el mismo lenguaje, una sola forma.
//!
//! `fmt_module(&Module) -> String` re-emite el AST en forma canónica:
//! un bloque por sección (module/imports/units/types/consts/functions),
//! una sentencia por línea con indentación de 4 espacios, espacios ` op `
//! en expresiones y paréntesis RE-DERIVADOS por precedencia (el AST no
//! guarda paréntesis: se reconstruyen exactamente los que la gramática
//! exige — el formateador no puede cambiar el significado).
//!
//! INVARIANTE (probado en m26.rs sobre el corpus completo):
//!   parse(fmt(parse(x))) == parse(x)  — igualdad estructural sin spans,
//!   fmt(fmt(x)) == fmt(x)             — idempotencia.
//!
//! Decisiones canónicas:
//!   * imports siempre con wildcard (`import std.money.*;` — el parser
//!     normaliza `import std.money;` al mismo AST: misma semántica);
//!   * unidades de tipos y literales con orden PRESERVADO del término
//!     (`kg * m / s^2` no se reordena — el término siguiente determina
//!     `*` o `/` por el signo de su exponente);
//!   * dims en forma lineal con signo explícito (`C - 1`, no `C + -1`):
//!     el Display de DimExpr no hace round-trip con constantes negativas;
//!   * literales exactos por fmt_val_lit (mantisa+escala intactos),
//!     flotantes con representación más corta y punto garantizado
//!     (`2.0f64`, nunca `2f64`).

use abada_domain::diag::Span;
use abada_domain::interval::fmt_val_lit;
use crate::ast::{
    AttrName, BinOp, CaseAlt, CmpOp, ConstDecl, Expr, ExprKind, ForBound, FunctionDecl, GenericParam,
    LitNum, Module, PropertyDecl, Stmt, StmtKind, TypeDecl, TypeExpr, UnitDecl, UnitTerms,
};

// niveles de precedencia (espejo del parser: or < and < cmp < add < mul < pow < unary < postfix)
const P_OR: i32 = 1;
const P_AND: i32 = 2;
const P_CMP: i32 = 3;
const P_ADD: i32 = 4;
const P_MUL: i32 = 5;
const P_POW: i32 = 6;
const P_POSTFIX: i32 = 8;
const P_ATOM: i32 = 9;

/// M48: una nota del lexer (comentario `-- …`) con posición 1-based.
/// El texto va SIN el `--` inicial (recortado); se re-emite `-- {text}`.
#[derive(Debug, Clone)]
pub struct Note {
    pub line: u32,
    pub col: u32,
    pub text: String,
}

/// Emitter de trivia: las notes se intercalan por LÍNEA — completas de
/// línea ANTES del ítem cuya línea las supera, al final de la línea para
/// las que comparten línea con un ítem de una sola línea (unit/type/const/
/// property/sentencia). INVARIANTE M48: fmt(fmt(x)) == fmt(x) byte a byte
/// (la forma canónica re-escanea idéntico).
struct Emitter<'a> {
    notes: &'a [Note],
    idx: usize,
    out: String,
}

impl<'a> Emitter<'a> {
    fn new(notes: &'a [Note]) -> Self {
        Self { notes, idx: 0, out: String::new() }
    }
    /// notes COMPLETAS de línea anteriores a `line`
    fn antes(&mut self, line: u32, ind: &str) {
        while self.idx < self.notes.len() && self.notes[self.idx].line < line {
            let n = &self.notes[self.idx];
            if n.text.is_empty() {
                self.out.push_str(&format!("{}--\n", ind));
            } else {
                self.out.push_str(&format!("{}-- {}\n", ind, n.text));
            }
            self.idx += 1;
        }
    }
    /// notes de la MISMA línea (trailing) — se consumen sin indent
    fn trailing(&mut self, line: u32) -> String {
        let mut s = String::new();
        while self.idx < self.notes.len() && self.notes[self.idx].line == line {
            if self.notes[self.idx].text.is_empty() {
                s.push_str(" --");
            } else {
                s.push_str(&format!(" -- {}", self.notes[self.idx].text));
            }
            self.idx += 1;
        }
        s
    }
    fn push_str(&mut self, s: &str) {
        self.out.push_str(s);
    }
    /// el resto (notes al final del archivo)
    fn flush(&mut self) {
        while self.idx < self.notes.len() {
            let n = &self.notes[self.idx];
            if n.text.is_empty() {
                self.out.push_str("--\n");
            } else {
                self.out.push_str(&format!("-- {}\n", n.text));
            }
            self.idx += 1;
        }
    }
}

pub fn fmt_module(m: &Module) -> String {
    fmt_module_trivia(m, &[])
}

/// M48: la forma canónica CON la trivia del lexer preservada (comentarios
/// `--` en su posición relativa). `fmt_module` sigue siendo el núcleo
/// puro-AST (sin notes) que usa la batería de igualdad estructural.
pub fn fmt_module_trivia(m: &Module, notes: &[Note]) -> String {
    let mut em = Emitter::new(notes);
    em.antes(m.span.line, "");
    em.push_str(&format!("module {};\n", m.name));
    if !m.imports.is_empty() {
        em.push_str("\n");
        for im in &m.imports {
            em.push_str(&format!("import {}.*;\n", im));
        }
    }
    if !m.units.is_empty() {
        em.push_str("\n");
        for u in &m.units {
            em.antes(u.span.line, "");
            let tr = em.trailing(u.span.line);
            em.push_str(&format!("{}{}\n", fmt_unit(u).trim_end_matches('\n'), tr));
        }
    }
    if !m.types.is_empty() {
        em.push_str("\n");
        for t in &m.types {
            em.antes(t.span.line, "");
            let tr = em.trailing(t.span.line);
            em.push_str(&format!("{}{}\n", fmt_type_decl(t).trim_end_matches('\n'), tr));
        }
    }
    if !m.consts.is_empty() {
        em.push_str("\n");
        for c in &m.consts {
            em.antes(c.span.line, "");
            let tr = em.trailing(c.span.line);
            em.push_str(&format!("{}{}\n", fmt_const(c).trim_end_matches('\n'), tr));
        }
    }
    if !m.properties.is_empty() {
        em.push_str("\n");
        for p in &m.properties {
            em.antes(p.span.line, "");
            let tr = em.trailing(p.span.line);
            em.push_str(&format!("{}{}\n", fmt_property(p).trim_end_matches('\n'), tr));
        }
    }
    for f in &m.functions {
        em.push_str("\n");
        em.antes(f.span.line, "");
        fmt_function_t(f, &mut em);
    }
    em.flush();
    em.out
}

fn fmt_unit(u: &UnitDecl) -> String {
    match &u.def {
        None => format!("unit {};\n", u.name),
        Some(t) => format!("unit {} = {};\n", u.name, fmt_unit_terms(t)),
    }
}

/// Orden PRESERVADO del término: el signo del exponente decide el
/// separador (`*` positivo, `/` negativo) — round-trip exacto.
fn fmt_unit_terms(t: &UnitTerms) -> String {
    let mut out = String::new();
    for (i, (name, e)) in t.iter().enumerate() {
        let mag = e.unsigned_abs();
        if i == 0 {
            out.push_str(name);
        } else if *e > 0 {
            out.push_str(&format!(" * {}", name));
        } else {
            out.push_str(&format!(" / {}", name));
        }
        if mag != 1 {
            out.push_str(&format!("^{}", mag));
        }
    }
    out
}

fn fmt_type_decl(t: &TypeDecl) -> String {
    format!("type {} = {};\n", t.name, fmt_type(&t.ty))
}

fn fmt_const(c: &ConstDecl) -> String {
    format!("const {} : {} = {};\n", c.name, c.ty, fmt_lit(&c.value))
}

fn fmt_type(t: &TypeExpr) -> String {
    match t {
        TypeExpr::Decimal { digits, scale, unit, range } => {
            let mut s = format!("Decimal<{}, {}>", digits, scale);
            if let Some(u) = unit {
                s.push_str(&format!("[{}]", fmt_unit_terms(u)));
            }
            if let Some((lo, hi)) = range {
                s.push_str(&format!(" where {} .. {}", fmt_lit(lo), fmt_lit(hi)));
            }
            s
        }
        TypeExpr::Matrix { rows, cols, elem } => {
            format!("Matrix<{}, {}, {}>", fmt_dim(rows), fmt_dim(cols), fmt_type(elem))
        }
        TypeExpr::Result(inner) => format!("Result<{}>", fmt_type(inner)),
        TypeExpr::Fuente(inner) => format!("Fuente<{}>", fmt_type(inner)),
        TypeExpr::Boolean => "Boolean".to_string(),
        TypeExpr::Char => "Char".to_string(),
        TypeExpr::Iv { unit } => match unit {
            None => "intervalo".to_string(),
            Some(u) => format!("intervalo[{}]", fmt_unit_terms(u)),
        },
        TypeExpr::Approx { width, unit } => {
            let mut s = format!("Approx{}", width);
            if let Some(u) = unit {
                s.push_str(&format!("[{}]", fmt_unit_terms(u)));
            }
            s
        }
        TypeExpr::CStr => "CStr".to_string(),
        TypeExpr::Named(n) => n.clone(),
    }
}

/// Dim en forma lineal con signo explícito: `C`, `C - 1`, `3`, `C + 2`.
/// (Los coeficientes de la forma parseada son siempre 1: dim_expr solo
/// suma/resta CONSTANTES.)
fn fmt_dim(d: &abada_domain::dims::DimExpr) -> String {
    let mut out = String::new();
    for (k, _) in &d.coeffs {
        if out.is_empty() {
            out.push_str(k);
        } else {
            out.push_str(&format!(" + {}", k));
        }
    }
    let c = d.constant;
    if c != 0 || out.is_empty() {
        if out.is_empty() {
            out.push_str(&c.to_string());
        } else if c > 0 {
            out.push_str(&format!(" + {}", c));
        } else {
            out.push_str(&format!(" - {}", -c));
        }
    }
    out
}

fn fmt_lit(l: &LitNum) -> String {
    fmt_val_lit(l.m, l.s)
}

fn fmt_generics(gs: &[GenericParam]) -> String {
    if gs.is_empty() {
        return String::new();
    }
    let parts: Vec<String> = gs
        .iter()
        .map(|g| match g.bound {
            Some((lo, hi)) => format!("{} : Dim in {}..{}", g.name, lo, hi),
            // la gramática EXIGE `: Dim` (con o sin rango): la cota de
            // género sin rango es la forma canónica del bound None —
            // el AST la guarda como None y reparsea idéntico.
            None => format!("{} : Dim", g.name),
        })
        .collect();
    format!("<{}>", parts.join(", "))
}

fn fmt_function_t(f: &FunctionDecl, em: &mut Emitter) {
    let mut header = String::new();
    if f.export {
        header.push_str("export ");
    }
    header.push_str("function");
    header.push_str(&format!(" {}{}", f.name, fmt_generics(&f.generics)));
    let params: Vec<String> = f
        .params
        .iter()
        .map(|(n, t)| format!("{} : {}", n, fmt_type(t)))
        .collect();
    if f.ensures.is_empty() {
        header.push_str(&format!("({}) -> {} is\n", params.join(", "), fmt_type(&f.ret)));
    } else {
        // M34: con contratos, `is` baja a su propia línea tras las cláusulas
        // (la forma sin ensures conserva la canónica histórica byte a byte).
        header.push_str(&format!("({}) -> {}\n", params.join(", "), fmt_type(&f.ret)));
        for c in &f.ensures {
            let args = c.args.iter().map(|a| emit(a, 0)).collect::<Vec<_>>().join(", ");
            header.push_str(&format!("    ensures {}({});\n", c.prop, args));
        }
        header.push_str("is\n");
    }
    em.push_str(&header);
    em.push_str("begin\n");
    for s in &f.body {
        em.antes(s.span.line, "    ");
        fmt_stmt_t(s, 1, em);
    }
    em.push_str(&format!("end {};\n", f.name));
}

/// M34: `property NAME(params) : comparación;` — forma canónica en una línea.
fn fmt_property(p: &PropertyDecl) -> String {
    let params = p
        .params
        .iter()
        .map(|(n, t)| format!("{} : {}", n, fmt_type(t)))
        .collect::<Vec<_>>()
        .join(", ");
    format!("property {}({}) : {};\n", p.name, params, emit(&p.body, 0))
}

/// M48: la sentencia con su trivia — notes completas de línea ANTES (con el
/// indent del nivel) y trailing en la MISMA línea para las de una línea.
/// M48: TODA la sentencia se escribe DIRECTAMENTE en el emisor (el orden de
/// los comentarios queda garantizado: los de un cuerpo multi-línea caen
/// DENTRO del bloque, no antes de su cabecera). Los comentarios al final de
/// la línea de la cabecera (for/while/case/if) viajan INLINE.
fn fmt_stmt_t(s: &Stmt, depth: usize, em: &mut Emitter) {
    let ind = "    ".repeat(depth);
    let tr = em.trailing(s.span.line);
    match &s.kind {
        StmtKind::Let { name, ann, init } => match ann {
            None => em.push_str(&format!("{}let {} = {};{}\n", ind, name, emit(&init, 1), tr)),
            Some(t) => em.push_str(&format!(
                "{}let {} : {} = {};{}\n",
                ind,
                name,
                fmt_type(t),
                emit(&init, 1),
                tr
            )),
        },
        StmtKind::Var { name, ty, init } => em.push_str(&format!(
            "{}var {} : {} = {};{}\n",
            ind,
            name,
            fmt_type(ty),
            emit(&init, 1),
            tr
        )),
        StmtKind::Assign { name, expr } => {
            em.push_str(&format!("{}{} := {};{}\n", ind, name, emit(&expr, 1), tr))
        }
        StmtKind::SetIndex { name, row, col, expr } => em.push_str(&format!(
            "{}{}[{}, {}] := {};{}\n",
            ind,
            name,
            emit(&row, 1),
            emit(&col, 1),
            emit(&expr, 1),
            tr
        )),
        StmtKind::For { var, from, to, body } => {
            let to_s = match to {
                ForBound::Num(n) => n.to_string(),
                ForBound::Param(p) => p.clone(),
            };
            em.push_str(&format!(
                "{}for {} in {}..{} loop{}\n",
                ind, var, from, to_s, tr
            ));
            for b in body {
                em.antes(b.span.line, &"    ".repeat(depth + 1));
                fmt_stmt_t(b, depth + 1, em);
            }
            em.push_str(&format!("{}end loop;\n", ind));
        }
        StmtKind::While { cond, body } => {
            em.push_str(&format!("{}while {} loop{}\n", ind, emit(&cond, 1), tr));
            for b in body {
                em.antes(b.span.line, &"    ".repeat(depth + 1));
                fmt_stmt_t(b, depth + 1, em);
            }
            em.push_str(&format!("{}end loop;\n", ind));
        }
        StmtKind::Case { scrutinee, alts } => {
            em.push_str(&format!("{}case {} is{}\n", ind, emit(&scrutinee, 1), tr));
            for a in alts {
                fmt_alt_t(a, depth, em);
            }
            em.push_str(&format!("{}end case;\n", ind));
        }
        StmtKind::Return(e) => match e {
            None => em.push_str(&format!("{}return;{}\n", ind, tr)),
            Some(e) => em.push_str(&format!("{}return {};{}\n", ind, emit(&e, 1), tr)),
        },
        StmtKind::Assume { cond } => {
            em.push_str(&format!("{}assume({});{}\n", ind, emit(&cond, 1), tr))
        }
        StmtKind::Print { args } => {
            let parts: Vec<String> = args.iter().map(|a| emit(a, 1)).collect();
            em.push_str(&format!("{}print({});{}\n", ind, parts.join(", "), tr));
        }
        StmtKind::If { cond, then_body, else_body } => {
            em.push_str(&format!("{}if {} then{}\n", ind, emit(&cond, 1), tr));
            for b in then_body {
                em.antes(b.span.line, &"    ".repeat(depth + 1));
                fmt_stmt_t(b, depth + 1, em);
            }
            if !else_body.is_empty() {
                em.push_str(&format!("{}else\n", ind));
                for b in else_body {
                    em.antes(b.span.line, &"    ".repeat(depth + 1));
                    fmt_stmt_t(b, depth + 1, em);
                }
            }
            em.push_str(&format!("{}end if;\n", ind));
        }
    }
}

fn fmt_alt_t(a: &CaseAlt, depth: usize, em: &mut Emitter) {
    let ind = "    ".repeat(depth);
    let tag = if a.is_ok {
        format!("Ok({})", a.binding)
    } else {
        format!("Err({})", a.binding)
    };
    em.push_str(&format!("{}when {} =>\n", ind, tag));
    for b in &a.body {
        em.antes(b.span.line, &"    ".repeat(depth + 1));
        fmt_stmt_t(b, depth + 1, em);
    }
}

// ─── emisor de expresiones con paréntesis por precedencia ───────────────────

fn bin_token(op: &BinOp) -> (&'static str, i32) {
    match op {
        BinOp::Add => (" + ", P_ADD),
        BinOp::Sub => (" - ", P_ADD),
        BinOp::Mul => (" * ", P_MUL),
        BinOp::Div => (" / ", P_MUL),
        BinOp::Hadamard => (" .* ", P_MUL),
    }
}

fn cmp_token(op: &CmpOp) -> &'static str {
    match op {
        CmpOp::Eq => " = ",
        CmpOp::In => " in ",
        CmpOp::Ne => " /= ",
        CmpOp::Lt => " < ",
        CmpOp::Le => " <= ",
        CmpOp::Gt => " > ",
        CmpOp::Ge => " >= ",
    }
}

fn attr_token(a: &AttrName) -> &'static str {
    match a {
        AttrName::Round => "round",
        AttrName::Div => "div",
        AttrName::Abs => "abs",
        AttrName::Transpose => "transpose",
        AttrName::Mod => "mod",
        AttrName::Sqrt => "sqrt",
        AttrName::Nroot => "nroot",
        AttrName::Lo => "lo",
        AttrName::Hi => "hi",
        AttrName::Width => "width",
        AttrName::Deriv => "deriv",
    }
}

/// El nivel REAL del hijo lo reporta emit2; el padre envuelve en
/// paréntesis cuando ese nivel es menor al exigido por su posición
/// (los paréntesis se RE-DERIVAN de la precedencia — el AST no los
/// guarda y el formateador no puede cambiar el significado).
fn wrap(e: &Expr, min: i32) -> String {
    let (s, lvl) = emit2(e);
    if lvl < min {
        format!("({})", s)
    } else {
        s
    }
}

fn emit(e: &Expr, _min: i32) -> String {
    emit2(e).0
}

fn emit2(e: &Expr) -> (String, i32) {
    let lvl = P_ATOM;
    match &e.kind {
        ExprKind::All { binders, body } => {
            let (bt, _) = emit2(body);
            (format!("all {} : {}", crate::ast::show_binders(binders), bt), lvl)
        }
        ExprKind::Exists { binders, body } => {
            let (bt, _) = emit2(body);
            (format!("exists {} : {}", crate::ast::show_binders(binders), bt), lvl)
        }
        ExprKind::Literal(l, unit) => (
            match unit {
                None => fmt_lit(l),
                Some(u) => format!("{}[{}]", fmt_lit(l), fmt_unit_terms(u)),
            },
            lvl,
        ),
        ExprKind::FLit { v, width, suffix } => {
            let mut txt = format!("{}", v);
            if !txt.contains('.') && !txt.contains('e') && !txt.contains('E') {
                txt.push_str(".0");
            }
            let sfx = if *width == 32 { "f32" } else { "f64" };
            let s = match suffix {
                None => format!("{}{}", txt, sfx),
                Some(u) => format!("{}{}[{}]", txt, sfx, fmt_unit_terms(u)),
            };
            (s, lvl)
        }
        ExprKind::StrLit(s) => (format!("\"{}\"", escape_str(s)), lvl),
        ExprKind::CharLit(b) => (format!("#{}", escape_char(*b)), lvl),
        // M43: el intervalo se emite sin paréntesis externos; los extremos
        // exigen al menos nivel de suma (.. liga más débil que +).
        ExprKind::Iv { lo, hi } => (format!("{}..{}", emit(lo, P_ADD + 1), emit(hi, P_ADD + 1)), P_CMP),
        ExprKind::Ident(n) => (n.clone(), lvl),
        ExprKind::True => ("true".to_string(), lvl),
        ExprKind::False => ("false".to_string(), lvl),
        ExprKind::Checked(inner) => (format!("checked({})", emit(inner, 1)), P_POSTFIX),
        ExprKind::Saturate(inner) => (format!("saturate({})", emit(inner, 1)), P_POSTFIX),
        ExprKind::Assume(inner) => (format!("assume({})", emit(inner, 1)), P_POSTFIX),
        ExprKind::Call { func, generics, args } => {
            let gs = if generics.is_empty() {
                String::new()
            } else {
                format!(
                    "<{}>",
                    generics.iter().map(|g| g.to_string()).collect::<Vec<_>>().join(", ")
                )
            };
            let as_: Vec<String> = args.iter().map(|a| emit(a, 1)).collect();
            (format!("{}{}({})", func, gs, as_.join(", ")), P_POSTFIX)
        }
        ExprKind::Method { recv, name, args } => {
            let as_: Vec<String> = args.iter().map(|a| emit(a, 1)).collect();
            (
                format!("{}.{}({})", wrap(recv, P_POSTFIX), name, as_.join(", ")),
                P_POSTFIX,
            )
        }
        ExprKind::Index { recv, row, col } => (
            format!(
                "{}[{}, {}]",
                wrap(recv, P_POSTFIX),
                emit(row, 1),
                emit(col, 1)
            ),
            P_POSTFIX,
        ),
        ExprKind::Attr { recv, name, args } => {
            let as_: Vec<String> = args.iter().map(|a| emit(a, 1)).collect();
            (
                format!("{}'{}({})", wrap(recv, P_POSTFIX), attr_token(name), as_.join(", ")),
                P_POSTFIX,
            )
        }
        ExprKind::Pow { base, exp } => (format!("{}^{}", wrap(base, P_POSTFIX), exp), P_POW),
        ExprKind::Neg(inner) => (format!("-{}", wrap(inner, P_POSTFIX)), 7),
        ExprKind::Not(inner) => (format!("not {}", wrap(inner, 7)), 7),
        ExprKind::And(a, b) => (
            format!("{}and {}", wrap(a, P_AND), wrap(b, P_AND + 1)),
            P_AND,
        ),
        ExprKind::Or(a, b) => (
            format!("{}or {}", wrap(a, P_OR), wrap(b, P_OR + 1)),
            P_OR,
        ),
        ExprKind::Cmp { op, lhs, rhs } => (
            format!("{}{}{}", wrap(lhs, P_CMP + 1), cmp_token(op), wrap(rhs, P_CMP + 1)),
            P_CMP,
        ),
        ExprKind::Bin { op, lhs, rhs } => {
            let (tok, lvl) = bin_token(op);
            // asociativo por la izquierda: el lhs puede repetir nivel
            // (cadena desnuda "a + b + c"), el rhs exige el nivel superior.
            (
                format!("{}{}{}", wrap(lhs, lvl), tok, wrap(rhs, lvl + 1)),
                lvl,
            )
        }
        ExprKind::Propagate(inner) => {
            let s = format!("{}?", emit(inner, 1));
            (s, 1)
        }
        ExprKind::MatrixLit(rows) => {
            let rs: Vec<String> = rows
                .iter()
                .map(|r| r.iter().map(|c| emit(c, 1)).collect::<Vec<_>>().join(", "))
                .collect();
            (format!("[{}]", rs.join("; ")), lvl)
        }
    }
}

pub fn strip_spans(m: &mut Module) {
    // M48: el módulo y las decls de module-scope también portan span.
    m.span = Span::synthetic();
    for u in &mut m.units {
        u.span = Span::synthetic();
    }
    for t in &mut m.types {
        t.span = Span::synthetic();
    }
    for c in &mut m.consts {
        c.span = Span::synthetic();
    }
    // M34: propiedades — span propio + cuerpo.
    for p in &mut m.properties {
        p.span = Span::synthetic();
        strip_expr(&mut p.body);
    }
    for f in &mut m.functions {
        f.span = Span::synthetic();
        // M34: cláusulas ensures — span propio + argumentos.
        for c in &mut f.ensures {
            c.span = Span::synthetic();
            for a in &mut c.args {
                strip_expr(a);
            }
        }
        for s in &mut f.body {
            strip_stmt(s);
        }
    }
}

fn strip_stmt(s: &mut Stmt) {
    s.span = Span::synthetic();
    match &mut s.kind {
        StmtKind::Let { init, .. } => strip_expr(init),
        StmtKind::Var { init, .. } => strip_expr(init),
        StmtKind::Assign { expr, .. } => strip_expr(expr),
        StmtKind::SetIndex { row, col, expr, .. } => {
            strip_expr(row);
            strip_expr(col);
            strip_expr(expr);
        }
        StmtKind::For { body, .. } => {
            for b in body {
                strip_stmt(b);
            }
        }
        StmtKind::While { cond, body } => {
            strip_expr(cond);
            for b in body {
                strip_stmt(b);
            }
        }
        StmtKind::Case { scrutinee, alts } => {
            strip_expr(scrutinee);
            for a in alts {
                for b in &mut a.body {
                    strip_stmt(b);
                }
            }
        }
        StmtKind::Return(Some(e)) => strip_expr(e),
        StmtKind::Return(None) => {}
        StmtKind::Assume { cond } => strip_expr(cond),
        StmtKind::Print { args } => {
            for a in args {
                strip_expr(a);
            }
        }
        StmtKind::If { cond, then_body, else_body } => {
            strip_expr(cond);
            for b in then_body {
                strip_stmt(b);
            }
            for b in else_body {
                strip_stmt(b);
            }
        }
    }
}

fn strip_expr(e: &mut Expr) {
    e.span = Span::synthetic();
    match &mut e.kind {
        // M48: el literal de intervalo porta spans internos (lo/hi) — la
        // trivia que mueve líneas los reveló; el strip los sintetiza TAMBIÉN.
        ExprKind::Iv { lo, hi } => {
            strip_expr(lo);
            strip_expr(hi);
        }
        ExprKind::Neg(x) | ExprKind::Not(x) | ExprKind::Checked(x) | ExprKind::Saturate(x)
        | ExprKind::Assume(x) | ExprKind::Propagate(x) => strip_expr(x),
        ExprKind::And(a, b) | ExprKind::Or(a, b) => {
            strip_expr(a);
            strip_expr(b);
        }
        ExprKind::Bin { lhs, rhs, .. } => {
            strip_expr(lhs);
            strip_expr(rhs);
        }
        ExprKind::Pow { base, .. } => strip_expr(base),
        ExprKind::Call { args, .. } => {
            for a in args {
                strip_expr(a);
            }
        }
        ExprKind::Method { recv, args, .. } => {
            strip_expr(recv);
            for a in args {
                strip_expr(a);
            }
        }
        ExprKind::Index { recv, row, col } => {
            strip_expr(recv);
            strip_expr(row);
            strip_expr(col);
        }
        ExprKind::Attr { recv, args, .. } => {
            strip_expr(recv);
            for a in args {
                strip_expr(a);
            }
        }
        ExprKind::Cmp { lhs, rhs, .. } => {
            strip_expr(lhs);
            strip_expr(rhs);
        }
        ExprKind::MatrixLit(rows) => {
            for r in rows {
                for c in r {
                    strip_expr(c);
                }
            }
        }
        _ => {}
    }
}


/// M44: re-escape de cadenas para la forma canónica — el ESPEJO exacto del
/// lexer (que acepta `\"`, `\\`, `\n`, `\t`). Sin esto, una cadena con
/// salto de línea se re-emite CRUDO y la forma canónica se rompe.
/// M50: el escape de UN byte para el literal `#…` (los mismos 4 de la cadena).
fn escape_char(b: u8) -> String {
    match b {
        b'"' => "\\\"".to_string(),
        b'\\' => "\\\\".to_string(),
        10 => "\\n".to_string(),
        9 => "\\t".to_string(),
        c => (c as char).to_string(),
    }
}

fn escape_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}
