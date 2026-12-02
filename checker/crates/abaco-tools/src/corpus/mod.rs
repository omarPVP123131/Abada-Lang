//! Corpus de aceptación M0 (RFC-0003 §7): los dos módulos canónicos v0.3
//! construidos como AST manual (M0 no tiene parser) + mutaciones que el
//! checker DEBE rechazar con el código E0xxx esperado.
//!
//! Este módulo es la capa de INFRAESTRUCTURA de pruebas: conoce el AST y el
//! dominio, pero el pipeline (`app`) no sabe nada de él.

pub mod dinamica;
pub mod facturacion;

use abaco_domain::diag::DiagCode;
use abaco_domain::dims::DimExpr;
pub(crate) use abaco_lang::ast::*;

/// Expectativa de un caso del corpus.
pub enum Expect {
    /// El módulo debe verificar sin diagnósticos.
    Accept,
    /// El módulo debe rechazarse con exactamente este código.
    Reject(DiagCode),
}

pub struct Case {
    pub name: &'static str,
    pub expect: Expect,
    pub build: fn() -> Module,
}

/// La suite completa de M0.
pub fn suite() -> Vec<Case> {
    vec![
        Case { name: "dinamica.aba (corpus v0.3)", expect: Expect::Accept, build: || dinamica::build(dinamica::Mut::Base) },
        Case { name: "facturacion.aba (corpus v0.3)", expect: Expect::Accept, build: || facturacion::build(facturacion::Mut::Base) },
        Case { name: "dinamica · sin 'round", expect: Expect::Reject(DiagCode::E0203), build: || dinamica::build(dinamica::Mut::SinRound) },
        Case { name: "dinamica · operandos matmul invertidos", expect: Expect::Reject(DiagCode::E0401), build: || dinamica::build(dinamica::Mut::Operandos) },
        Case { name: "dinamica · unidad de aceleración incorrecta", expect: Expect::Reject(DiagCode::E0301), build: || dinamica::build(dinamica::Mut::UnidadAcel) },
        Case { name: "dinamica · índice base 0", expect: Expect::Reject(DiagCode::E0403), build: || dinamica::build(dinamica::Mut::IndiceCero) },
        Case { name: "dinamica · potencia excede presupuesto", expect: Expect::Reject(DiagCode::E0102), build: || dinamica::build(dinamica::Mut::Potencia) },
        Case { name: "facturacion · sin checked", expect: Expect::Reject(DiagCode::E0501), build: || facturacion::build(facturacion::Mut::SinChecked) },
        Case { name: "facturacion · anotación divergente", expect: Expect::Reject(DiagCode::E0205), build: || facturacion::build(facturacion::Mut::AnotacionMal) },
        Case { name: "facturacion · divisor posiblemente nulo", expect: Expect::Reject(DiagCode::E0601), build: || facturacion::build(facturacion::Mut::DivCero) },
    ]
}

// ===== Helpers de construcción del AST (el "lexer manual" del corpus) =====
// Todos los nodos usan Span::synthetic() (M0: sin parser).

use abaco_domain::diag::Span;

fn e(span: Span, kind: ExprKind) -> Expr {
    Expr { span, kind }
}

fn s(span: Span, kind: StmtKind) -> Stmt {
    Stmt { span, kind }
}

pub(crate) fn terms(list: &[(&str, i32)]) -> UnitTerms {
    list.iter().map(|(k, v)| ((*k).to_string(), *v)).collect()
}

pub(crate) fn lnum(m: i128, s: u8) -> LitNum {
    LitNum::new(m, s)
}

pub(crate) fn dec(d: u8, f: u8, unit: Option<UnitTerms>, range: Option<(LitNum, LitNum)>) -> TypeExpr {
    TypeExpr::Decimal { digits: d, scale: f, unit, range }
}

pub(crate) fn named(n: &str) -> TypeExpr {
    TypeExpr::Named(n.to_string())
}

pub(crate) fn matrix(rows: DimExpr, cols: DimExpr, elem: TypeExpr) -> TypeExpr {
    TypeExpr::Matrix { rows, cols, elem: Box::new(elem) }
}

pub(crate) fn res(t: TypeExpr) -> TypeExpr {
    TypeExpr::Result(Box::new(t))
}

pub(crate) fn fuente(t: TypeExpr) -> TypeExpr {
    TypeExpr::Fuente(Box::new(t))
}

pub(crate) fn kp(name: &str) -> DimExpr {
    DimExpr::param(name)
}

pub(crate) fn kc(v: i64) -> DimExpr {
    DimExpr::konst(v)
}

pub(crate) fn lit(m: i128, s: u8) -> Expr {
    e(Span::synthetic(), ExprKind::Literal(LitNum::new(m, s), None))
}

pub(crate) fn litu(m: i128, s: u8, u: UnitTerms) -> Expr {
    e(Span::synthetic(), ExprKind::Literal(LitNum::new(m, s), Some(u)))
}

pub(crate) fn id(n: &str) -> Expr {
    e(Span::synthetic(), ExprKind::Ident(n.to_string()))
}

pub(crate) fn bin(op: BinOp, l: Expr, r: Expr) -> Expr {
    e(Span::synthetic(), ExprKind::Bin { op, lhs: Box::new(l), rhs: Box::new(r) })
}

pub(crate) fn bin_mul(l: Expr, r: Expr) -> Expr {
    bin(BinOp::Mul, l, r)
}

pub(crate) fn bin_had(l: Expr, r: Expr) -> Expr {
    bin(BinOp::Hadamard, l, r)
}

pub(crate) fn bin_add(l: Expr, r: Expr) -> Expr {
    bin(BinOp::Add, l, r)
}

pub(crate) fn pow_e(b: Expr, n: u32) -> Expr {
    e(Span::synthetic(), ExprKind::Pow { base: Box::new(b), exp: n })
}

pub(crate) fn idx(recv: Expr, row: Expr, col: Expr) -> Expr {
    e(Span::synthetic(), ExprKind::Index { recv: Box::new(recv), row: Box::new(row), col: Box::new(col) })
}

pub(crate) fn call1(f: &str, a: Expr) -> Expr {
    e(Span::synthetic(), ExprKind::Call { func: f.to_string(), generics: vec![], args: vec![a] })
}

pub(crate) fn calln(f: &str, args: Vec<Expr>) -> Expr {
    e(Span::synthetic(), ExprKind::Call { func: f.to_string(), generics: vec![], args })
}

pub(crate) fn callg(f: &str, gen: Vec<i64>, args: Vec<Expr>) -> Expr {
    e(Span::synthetic(), ExprKind::Call { func: f.to_string(), generics: gen, args })
}

pub(crate) fn method(recv: Expr, name: &str) -> Expr {
    e(Span::synthetic(), ExprKind::Method { recv: Box::new(recv), name: name.to_string(), args: vec![] })
}

pub(crate) fn round_attr(recv: Expr, f: u8, mode: &str) -> Expr {
    e(
        Span::synthetic(),
        ExprKind::Attr { recv: Box::new(recv), name: AttrName::Round, args: vec![lit(f as i128, 0), id(mode)] },
    )
}

pub(crate) fn div_attr(recv: Expr, y: Expr, f: u8, mode: &str) -> Expr {
    e(
        Span::synthetic(),
        ExprKind::Attr { recv: Box::new(recv), name: AttrName::Div, args: vec![y, lit(f as i128, 0), id(mode)] },
    )
}

pub(crate) fn checked(e_: Expr) -> Expr {
    e(Span::synthetic(), ExprKind::Checked(Box::new(e_)))
}

pub(crate) fn cmp_ge(l: Expr, r: Expr) -> Expr {
    e(Span::synthetic(), ExprKind::Cmp { op: CmpOp::Ge, lhs: Box::new(l), rhs: Box::new(r) })
}

pub(crate) fn mlit(rows: Vec<Vec<Expr>>) -> Expr {
    e(Span::synthetic(), ExprKind::MatrixLit(rows))
}

pub(crate) fn let_(n: &str, init: Expr) -> Stmt {
    s(Span::synthetic(), StmtKind::Let { name: n.to_string(), ann: None, init })
}

pub(crate) fn let_ann(n: &str, ann: TypeExpr, init: Expr) -> Stmt {
    s(Span::synthetic(), StmtKind::Let { name: n.to_string(), ann: Some(ann), init })
}

pub(crate) fn var_(n: &str, ty: TypeExpr, init: Expr) -> Stmt {
    s(Span::synthetic(), StmtKind::Var { name: n.to_string(), ty, init })
}

pub(crate) fn assign_(n: &str, e_: Expr) -> Stmt {
    s(Span::synthetic(), StmtKind::Assign { name: n.to_string(), expr: e_ })
}

pub(crate) fn ret(e_: Expr) -> Stmt {
    s(Span::synthetic(), StmtKind::Return(Some(e_)))
}

pub(crate) fn for_(var: &str, from: i64, to: ForBound, body: Vec<Stmt>) -> Stmt {
    s(Span::synthetic(), StmtKind::For { var: var.to_string(), from, to, body })
}

pub(crate) fn if3(cond: Expr, then_body: Vec<Stmt>, else_body: Vec<Stmt>) -> Stmt {
    s(Span::synthetic(), StmtKind::If { cond, then_body, else_body })
}

pub(crate) fn genp(name: &str, bound: Option<(i64, i64)>) -> GenericParam {
    GenericParam { name: name.to_string(), bound }
}

pub(crate) fn fndecl(
    export: bool,
    name: &str,
    generics: Vec<GenericParam>,
    params: Vec<(&str, TypeExpr)>,
    ret: TypeExpr,
    body: Vec<Stmt>,
) -> FunctionDecl {
    FunctionDecl {
        span: Span::synthetic(),
        export,
        name: name.to_string(),
        generics,
        params: params.into_iter().map(|(k, v)| (k.to_string(), v)).collect(),
        ret,
        ensures: Vec::new(),
        body,
    }
}

pub(crate) fn unit_base(name: &str) -> UnitDecl {
    UnitDecl { span: abaco_domain::diag::Span::synthetic(), name: name.to_string(), def: None }
}

pub(crate) fn unit_def(name: &str, def: UnitTerms) -> UnitDecl {
    UnitDecl { span: abaco_domain::diag::Span::synthetic(), name: name.to_string(), def: Some(def) }
}

pub(crate) fn module(name: &str, units: Vec<UnitDecl>, types: Vec<TypeDecl>, consts: Vec<ConstDecl>, functions: Vec<FunctionDecl>) -> Module {
    Module { span: abaco_domain::diag::Span::synthetic(), name: name.to_string(), imports: Vec::new(), units, types, consts, properties: Vec::new(), functions }
}

pub(crate) fn tdecl(name: &str, ty: TypeExpr) -> TypeDecl {
    TypeDecl { span: abaco_domain::diag::Span::synthetic(), name: name.to_string(), ty }
}
