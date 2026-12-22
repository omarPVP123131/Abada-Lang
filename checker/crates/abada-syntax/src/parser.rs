//! Parser de Ábada v0.1 (RFC-0003 §4–§6): descenso recursivo + precedencia
//! climbing. Produce el AST de `lang` con spans reales.
//!
//! Desambiguaciones implementadas:
//! * `[` en posición *primaria* → literal de matriz; `[` tras un valor → índice;
//!   `[` tras un número → sufijo de unidad (se consume en `primary`).
//! * `<` tras un identificador → llamada genérica SOLO si el patrón
//!   `<int(,int)*>(` completa; en otro caso es comparación (se resuelve arriba).
//! * `elsif/else` se anida como `If` dentro de `else_body`.

use abada_domain::diag::{DiagCode, Diagnostic, Span};
use abada_domain::dims::DimExpr;
use abada_lang::ast::{
    CaseAlt, ConstDecl, CmpOp, AttrName, EnsuresClause, Expr, ExprKind, ForBound, FunctionDecl, GenericParam,
    LitNum, Module, PropertyDecl, Stmt, StmtKind, TypeDecl, TypeExpr, UnitDecl, UnitTerms,
    Bound, QuantBinder,
};
use crate::lexer::{Kw, Op, Tok, Token};

// Kw y Op son Copy (ver lexer.rs)

pub struct Parser {
    toks: Vec<Token>,
    pos: usize,
}

impl Parser {
    pub fn new(toks: Vec<Token>) -> Self {
        Self { toks, pos: 0 }
    }

    // ===== infraestructura =====

    fn peek(&self) -> &Token {
        self.toks.get(self.pos).unwrap_or_else(|| self.toks.last().expect("lexer produce Eof"))
    }

    fn bump(&mut self) -> Token {
        let t = self.peek().clone();
        if self.pos < self.toks.len() - 1 {
            self.pos += 1;
        }
        t
    }

    fn at_kw(&self, k: Kw) -> bool {
        matches!(&self.peek().tok, Tok::Kw(x) if *x == k)
    }

    fn at_op(&self, o: Op) -> bool {
        matches!(&self.peek().tok, Tok::Op(x) if *x == o)
    }

    fn at_eof(&self) -> bool {
        matches!(self.peek().tok, Tok::Eof)
    }

    fn err(&self, msg: impl Into<String>) -> Diagnostic {
        Diagnostic::new(DiagCode::E0900, format!("{} — se encontró {}", msg.into(), self.peek().tok.display()))
            .with_span(self.peek().span)
            .with_context("parser")
    }

    fn expect_kw(&mut self, k: Kw) -> Result<Span, Diagnostic> {
        if self.at_kw(k) {
            Ok(self.bump().span)
        } else {
            Err(self.err(format!("se esperaba `{}`", k.display())))
        }
    }

    fn expect_op(&mut self, o: Op) -> Result<Span, Diagnostic> {
        if self.at_op(o) {
            Ok(self.bump().span)
        } else {
            Err(self.err(format!("se esperaba `{}`", o.display())))
        }
    }

    fn expect_ident(&mut self) -> Result<(String, Span), Diagnostic> {
        match &self.peek().tok {
            Tok::Ident(s) => {
                let (s, sp) = (s.clone(), self.peek().span);
                self.bump();
                Ok((s, sp))
            }
            _ => Err(self.err("se esperaba un identificador")),
        }
    }

    /// Entero sin signo (token numérico de escala 0).
    fn int_lit(&mut self) -> Result<(i64, Span), Diagnostic> {
        match &self.peek().tok {
            Tok::Num(n) if n.s == 0 && n.m >= 0 => {
                let v = i64::try_from(n.m).map_err(|_| self.err("entero fuera de i64"))?;
                let sp = self.peek().span;
                self.bump();
                Ok((v, sp))
            }
            _ => Err(self.err("se esperaba un entero sin signo")),
        }
    }

    /// Número con signo opcional (para cotas `where`).
    fn signed_num(&mut self) -> Result<(LitNum, Span), Diagnostic> {
        let neg = if self.at_op(Op::Minus) {
            self.bump();
            true
        } else {
            false
        };
        match &self.peek().tok {
            Tok::Num(n) => {
                let mut lit = *n;
                if neg {
                    lit.m = -lit.m;
                }
                let sp = self.peek().span;
                self.bump();
                Ok((lit, sp))
            }
            _ => Err(self.err("se esperaba un número")),
        }
    }

    // ===== programa =====

    pub fn parse_module(&mut self) -> Result<Module, Diagnostic> {
        let sp_mod = self.peek().span;
        self.expect_kw(Kw::Module)?;
        let (first, _) = self.expect_ident()?;
        // M7: nombre punteado para el namespace de la stdlib (`std.money`).
        let mut name = first;
        while self.at_op(Op::Dot) {
            self.bump();
            let (seg, _) = self.expect_ident()?;
            name.push('.');
            name.push_str(&seg);
        }
        self.expect_op(Op::Semi)?;

        let mut units = Vec::new();
        let mut types = Vec::new();
        let mut consts = Vec::new();
        let mut properties = Vec::new();
        let mut functions = Vec::new();
        let mut imports = Vec::new();

        while !self.at_eof() {
            match &self.peek().tok {
                Tok::Kw(Kw::Import) => {
                    imports.extend(self.import_decl()?);
                }
                Tok::Kw(Kw::Unit) => {
                    units.push(self.unit_decl()?);
                }
                Tok::Kw(Kw::Type) => {
                    types.push(self.type_decl()?);
                }
                Tok::Kw(Kw::Const) => {
                    consts.push(self.const_decl()?);
                }
                Tok::Kw(Kw::Property) => {
                    properties.push(self.property_decl()?);
                }
                Tok::Kw(Kw::Export) | Tok::Kw(Kw::Function) => {
                    functions.push(self.function_decl()?);
                }
                _ => return Err(self.err("declaración no reconocida (se esperaba import/unit/type/const/property/function)")),
            }
        }

        Ok(Module { span: sp_mod, name, imports, units, types, consts, properties, functions })
    }

    /// `import a.b.*;` → `["a"]` (primer segmento: el nombre de módulo
    /// buscable como archivo hermano `a.aba`; M6).
    fn import_decl(&mut self) -> Result<Vec<String>, Diagnostic> {
        self.expect_kw(Kw::Import)?;
        let (first, _) = self.expect_ident()?;
        // Camino punteado completo como UN string: `std.money;` → "std.money"
        // y `statslib.*;` → "statslib" (el wildcard no forma parte del nombre).
        let mut root = first;
        loop {
            if self.at_op(Op::Dot) {
                self.bump();
                if self.at_op(Op::Star) {
                    self.bump();
                    break;
                }
                let (seg, _) = self.expect_ident()?;
                root.push('.');
                root.push_str(&seg);
            } else if self.at_op(Op::DotMul) {
                // `std.si.*;` — el lexer une `.*`; en contexto de import es wildcard
                self.bump();
                break;
            } else {
                break;
            }
        }
        self.expect_op(Op::Semi).map(|_| vec![root])
    }

    // ===== unidades =====

    fn unit_decl(&mut self) -> Result<UnitDecl, Diagnostic> {
        let sp = self.peek().span;
        self.expect_kw(Kw::Unit)?;
        let (name, _) = self.expect_ident()?;
        let def = if self.at_op(Op::Eq) {
            self.bump();
            Some(self.unit_expr()?)
        } else {
            None
        };
        self.expect_op(Op::Semi)?;
        Ok(UnitDecl { span: sp, name, def })
    }

    /// `unit_expr`: términos con `*` y `/`; `/` invierte el signo de los exponentes
    /// del término siguiente (incluye paréntesis).
    fn unit_expr(&mut self) -> Result<UnitTerms, Diagnostic> {
        let mut terms = self.unit_term(1)?;
        loop {
            if self.at_op(Op::Star) {
                self.bump();
                terms.extend(self.unit_term(1)?);
            } else if self.at_op(Op::Slash) {
                self.bump();
                terms.extend(self.unit_term(-1)?);
            } else {
                break;
            }
        }
        Ok(terms)
    }

    fn unit_term(&mut self, sign: i32) -> Result<UnitTerms, Diagnostic> {
        if self.at_op(Op::LParen) {
            self.bump();
            let inner = self.unit_expr()?;
            self.expect_op(Op::RParen)?;
            return Ok(inner.into_iter().map(|(k, e)| (k, sign * e)).collect());
        }
        let (name, _) = self.expect_ident()?;
        let exp = if self.at_op(Op::Caret) {
            self.bump();
            let (n, _) = self.int_lit()?;
            i32::try_from(n).map_err(|_| self.err("exponente de unidad fuera de i32"))?
        } else {
            1
        };
        Ok(vec![(name, sign * exp)])
    }

    // ===== tipos =====

    fn type_decl(&mut self) -> Result<TypeDecl, Diagnostic> {
        let sp = self.peek().span;
        self.expect_kw(Kw::Type)?;
        let (name, _) = self.expect_ident()?;
        self.expect_op(Op::Eq)?;
        let ty = self.type_expr()?;
        self.expect_op(Op::Semi)?;
        Ok(TypeDecl { span: sp, name, ty })
    }

    fn type_expr(&mut self) -> Result<TypeExpr, Diagnostic> {
        let (name, _) = match &self.peek().tok {
            Tok::Ident(s) => (s.clone(), self.peek().span),
            _ => return Err(self.err("se esperaba un tipo")),
        };
        self.bump();
        match name.as_str() {
                "Decimal" => {
                    self.expect_op(Op::Lt)?;
                    let (digits, _) = self.int_lit()?;
                    self.expect_op(Op::Comma)?;
                    let (scale, _) = self.int_lit()?;
                    self.expect_op(Op::Gt)?;
                    let unit = if self.at_op(Op::LBracket) {
                        self.bump();
                        let t = self.unit_expr()?;
                        self.expect_op(Op::RBracket)?;
                        Some(t)
                    } else {
                        None
                    };
                    let range = if self.at_kw(Kw::Where) {
                        self.bump();
                        let (lo, _) = self.signed_num()?;
                        self.expect_op(Op::DotDot)?;
                        let (hi, _) = self.signed_num()?;
                        Some((lo, hi))
                    } else {
                        None
                    };
                    Ok(TypeExpr::Decimal { digits: digits as u8, scale: scale as u8, unit, range })
                }
                // M47: el builtin `intervalo` con unidad opcional — la
                // unidad anotada es CONTRATO (igual que Decimal[u]).
                "intervalo" => {
                    let unit = if self.at_op(Op::LBracket) {
                        self.bump();
                        let t = self.unit_expr()?;
                        self.expect_op(Op::RBracket)?;
                        Some(t)
                    } else {
                        None
                    };
                    Ok(TypeExpr::Iv { unit })
                }
                "Matrix" => {
                    self.expect_op(Op::Lt)?;
                    let rows = self.dim_expr()?;
                    self.expect_op(Op::Comma)?;
                    let cols = self.dim_expr()?;
                    self.expect_op(Op::Comma)?;
                    // M4: el elemento puede ser un tipo completo (Approx64[s],
                    // Decimal<…>[u]…), no solo un alias nominal.
                    let elem = self.type_expr()?;
                    self.expect_op(Op::Gt)?;
                    Ok(TypeExpr::Matrix {
                        rows,
                        cols,
                        elem: Box::new(elem),
                    })
                }
                "Result" => {
                    self.expect_op(Op::Lt)?;
                    let inner = self.type_expr()?;
                    self.expect_op(Op::Gt)?;
                    Ok(TypeExpr::Result(Box::new(inner)))
                }
                "Fuente" => {
                    self.expect_op(Op::Lt)?;
                    let inner = self.type_expr()?;
                    self.expect_op(Op::Gt)?;
                    Ok(TypeExpr::Fuente(Box::new(inner)))
                }
                "Boolean" => Ok(TypeExpr::Boolean),
                "CStr" => Ok(TypeExpr::CStr),
                "Char" => Ok(TypeExpr::Char),
                "Approx64" | "Approx32" => {
                    let width = if name == "Approx64" { 64 } else { 32 };
                    let unit = if self.at_op(Op::LBracket) {
                        self.bump();
                        // M10: comodín de unidad `[*]` / `[*^2]` — el
                        // parámetro es transparente a unidades y la
                        // ligadura ocurre en cada llamada.
                        let t = if self.at_op(Op::Star) {
                            self.bump();
                            let e = if self.at_op(Op::Caret) {
                                self.bump();
                                match self.peek().tok.clone() {
                                    Tok::Num(n) if n.s == 0 && n.m > 0 => {
                                        self.bump();
                                        n.m as i32
                                    }
                                    _ => return Err(self.err("exponente del comodín `[*^n]` debe ser entero > 0")),
                                }
                            } else {
                                1
                            };
                            vec![("*".to_string(), e)]
                        } else {
                            self.unit_expr()?
                        };
                        self.expect_op(Op::RBracket)?;
                        Some(t)
                    } else {
                        None
                    };
                    Ok(TypeExpr::Approx { width, unit })
                }
                _ => Ok(TypeExpr::Named(name)),
        }
    }

    /// `dim_expr`: entero | identificador | dim ± entero (forma lineal, QF-LIA).
    fn dim_expr(&mut self) -> Result<DimExpr, Diagnostic> {
        let base = match &self.peek().tok {
            Tok::Num(n) if n.s == 0 && n.m >= 0 => {
                let v = i64::try_from(n.m).map_err(|_| self.err("dimensión fuera de i64"))?;
                self.bump();
                DimExpr::konst(v)
            }
            Tok::Ident(s) => {
                let name = s.clone();
                self.bump();
                DimExpr::param(&name)
            }
            _ => return Err(self.err("se esperaba una dimensión (entero o parámetro)")),
        };
        let mut acc = base;
        loop {
            if self.at_op(Op::Plus) {
                self.bump();
                let (k, _) = self.int_lit()?;
                acc = acc.add(&DimExpr::konst(k));
            } else if self.at_op(Op::Minus) {
                self.bump();
                let (k, _) = self.int_lit()?;
                acc = acc.sub(&DimExpr::konst(k));
            } else {
                break;
            }
        }
        Ok(acc)
    }

    fn const_decl(&mut self) -> Result<ConstDecl, Diagnostic> {
        let sp = self.peek().span;
        self.expect_kw(Kw::Const)?;
        let (name, _) = self.expect_ident()?;
        self.expect_op(Op::Colon)?;
        let (ty, _) = self.expect_ident()?;
        self.expect_op(Op::Eq)?;
        let (value, _) = self.signed_num()?;
        self.expect_op(Op::Semi)?;
        Ok(ConstDecl { span: sp, name, ty, value })
    }

    // ===== funciones =====

    // ===== propiedades (M34: property/ensures — el destilado de Lean) =====

    /// `property NAME(p1 : T1, p2 : T2) : comparación;` — la propiedad
    /// nombra el contrato; el solver de intervalos es la táctica.
    fn property_decl(&mut self) -> Result<PropertyDecl, Diagnostic> {
        let start_span = self.peek().span;
        self.expect_kw(Kw::Property)?;
        let (name, _) = self.expect_ident()?;
        self.expect_op(Op::LParen)?;
        let mut params = Vec::new();
        if !self.at_op(Op::RParen) {
            loop {
                let (pn, _) = self.expect_ident()?;
                self.expect_op(Op::Colon)?;
                let pt = self.type_expr()?;
                params.push((pn, pt));
                if self.at_op(Op::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
        }
        self.expect_op(Op::RParen)?;
        self.expect_op(Op::Colon)?;
        let body = self.expr()?;
        self.expect_op(Op::Semi)?;
        Ok(PropertyDecl { span: start_span, name, params, body })
    }

    fn function_decl(&mut self) -> Result<FunctionDecl, Diagnostic> {
        let start_span = self.peek().span;
        let export = if self.at_kw(Kw::Export) {
            self.bump();
            true
        } else {
            false
        };
        self.expect_kw(Kw::Function)?;
        let (name, _) = self.expect_ident()?;

        let generics = if self.at_op(Op::Lt) {
            self.bump();
            let mut gs = Vec::new();
            loop {
                let (gname, _) = self.expect_ident()?;
                self.expect_op(Op::Colon)?;
                let (dim_kw, _) = self.expect_ident()?;
                if dim_kw != "Dim" {
                    return Err(self.err("los parámetros genéricos deben ser `: Dim`"));
                }
                let bound = if self.at_kw(Kw::In) {
                    self.bump();
                    let (lo, _) = self.int_lit()?;
                    self.expect_op(Op::DotDot)?;
                    let (hi, _) = self.int_lit()?;
                    Some((lo, hi))
                } else {
                    None
                };
                gs.push(GenericParam { name: gname, bound });
                if self.at_op(Op::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
            self.expect_op(Op::Gt)?;
            gs
        } else {
            Vec::new()
        };

        self.expect_op(Op::LParen)?;
        let mut params = Vec::new();
        if !self.at_op(Op::RParen) {
            loop {
                let (pn, _) = self.expect_ident()?;
                self.expect_op(Op::Colon)?;
                let pt = self.type_expr()?;
                params.push((pn, pt));
                if self.at_op(Op::Comma) {
                    self.bump();
                } else {
                    break;
                }
            }
        }
        self.expect_op(Op::RParen)?;
        self.expect_op(Op::ThinArrow)?;
        let ret = self.type_expr()?;
        // M34: cláusulas `ensures P(args);` — contratos del destilado Lean,
        // descargados en la firma y en cada call site por intervalos.
        let mut ensures = Vec::new();
        while self.at_kw(Kw::Ensures) {
            let es = self.peek().span;
            self.bump();
            let (prop, _) = self.expect_ident()?;
            self.expect_op(Op::LParen)?;
            let mut args = Vec::new();
            if !self.at_op(Op::RParen) {
                loop {
                    args.push(self.expr()?);
                    if self.at_op(Op::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
            }
            self.expect_op(Op::RParen)?;
            self.expect_op(Op::Semi)?;
            ensures.push(EnsuresClause { span: es, prop, args });
        }
        self.expect_kw(Kw::Is)?;
        self.expect_kw(Kw::Begin)?;
        let body = self.stmt_block(&[Kw::End])?;
        self.expect_kw(Kw::End)?;
        let (end_name, _) = self.expect_ident()?;
        if end_name != name {
            return Err(Diagnostic::new(
                DiagCode::E0900,
                format!(
                    "el cierre `end {};` no coincide con la función `{}`",
                    end_name, name
                ),
            )
            .with_span(start_span)
            .with_context("parser"));
        }
        self.expect_op(Op::Semi)?;
        Ok(FunctionDecl { span: start_span, export, name, generics, params, ret, ensures, body })
    }

    // ===== sentencias =====

    /// Bloque de sentencias hasta una keyword de cierre (que no consume).
    fn stmt_block(&mut self, stops: &[Kw]) -> Result<Vec<Stmt>, Diagnostic> {
        let mut out = Vec::new();
        loop {
            if self.at_eof() {
                return Err(self.err("fin de archivo inesperado dentro de un bloque"));
            }
            if let Tok::Kw(k) = &self.peek().tok {
                if stops.contains(k) {
                    break;
                }
            }
            out.push(self.stmt()?);
        }
        Ok(out)
    }

    fn stmt(&mut self) -> Result<Stmt, Diagnostic> {
        let span = self.peek().span;
        match &self.peek().tok {
            Tok::Kw(Kw::Let) => {
                self.bump();
                let (name, _) = self.expect_ident()?;
                let ann = if self.at_op(Op::Colon) {
                    self.bump();
                    Some(self.type_expr()?)
                } else {
                    None
                };
                self.expect_op(Op::Eq)?;
                let init = self.expr()?;
                self.expect_op(Op::Semi)?;
                Ok(Stmt { span, kind: StmtKind::Let { name, ann, init } })
            }
            Tok::Kw(Kw::Var) => {
                self.bump();
                let (name, _) = self.expect_ident()?;
                self.expect_op(Op::Colon)?;
                let ty = self.type_expr()?;
                self.expect_op(Op::Eq)?;
                let init = self.expr()?;
                self.expect_op(Op::Semi)?;
                Ok(Stmt { span, kind: StmtKind::Var { name, ty, init } })
            }
            Tok::Kw(Kw::Return) => {
                self.bump();
                let e = if self.at_op(Op::Semi) { None } else { Some(self.expr()?) };
                self.expect_op(Op::Semi)?;
                Ok(Stmt { span, kind: StmtKind::Return(e) })
            }
            Tok::Kw(Kw::If) => self.if_stmt(span),
            Tok::Kw(Kw::Case) => self.case_stmt(span),
            Tok::Kw(Kw::For) => self.for_stmt(span),
            Tok::Kw(Kw::While) => {
                self.bump();
                let cond = self.expr()?;
                self.expect_kw(Kw::Loop)?;
                let body = self.stmt_block(&[Kw::End])?;
                self.expect_kw(Kw::End)?;
                self.expect_kw(Kw::Loop)?;
                self.expect_op(Op::Semi)?;
                Ok(Stmt { span, kind: StmtKind::While { cond, body } })
            }
            Tok::Ident(_) => {
                let (name, _) = self.expect_ident()?;
                if name == "assume" && self.at_op(Op::LParen) {
                    // assume(cond); — obligación de prueba como sentencia (M4).
                    self.bump();
                    let cond = self.expr()?;
                    self.expect_op(Op::RParen)?;
                    self.expect_op(Op::Semi)?;
                    return Ok(Stmt { span, kind: StmtKind::Assume { cond } });
                }
                if name == "print" && self.at_op(Op::LParen) {
                    // M44: print(e1, e2, …); — salida de texto (efecto, sin
                    // valor). Los separadores son EXPLÍCITOS (cadenas):
                    // print concatena los renders y cierra con \n.
                    self.bump();
                    let mut args = vec![self.expr()?];
                    while self.at_op(Op::Comma) {
                        self.bump();
                        args.push(self.expr()?);
                    }
                    self.expect_op(Op::RParen)?;
                    self.expect_op(Op::Semi)?;
                    return Ok(Stmt { span, kind: StmtKind::Print { args } });
                }
                if self.at_op(Op::LBracket) {
                    // M15: `M[fila, col] := expr;` — escritura a elemento.
                    self.bump();
                    let row = self.expr()?;
                    self.expect_op(Op::Comma)?;
                    let col = self.expr()?;
                    self.expect_op(Op::RBracket)?;
                    if !self.at_op(Op::Assign) {
                        return Err(self.err("una asignación a elemento requiere `:=`"));
                    }
                    self.bump();
                    let e = self.expr()?;
                    self.expect_op(Op::Semi)?;
                    return Ok(Stmt { span, kind: StmtKind::SetIndex { name, row, col, expr: e } });
                }
                if !self.at_op(Op::Assign) {
                    return Err(self.err(
                        "sentencia no reconocida: una asignación requiere `:=` (las asignaciones solo operan sobre `var`)",
                    ));
                }
                self.bump();
                let e = self.expr()?;
                self.expect_op(Op::Semi)?;
                Ok(Stmt { span, kind: StmtKind::Assign { name, expr: e } })
            }
            _ => Err(self.err(
                "se esperaba una sentencia (let/var/asignación/return/if/case/for/while)",
            )),
        }
    }

    fn if_stmt(&mut self, span: Span) -> Result<Stmt, Diagnostic> {
        self.expect_kw(Kw::If)?;
        let mut branches: Vec<(Expr, Vec<Stmt>)> = Vec::new();
        let cond = self.expr()?;
        self.expect_kw(Kw::Then)?;
        let then_body = self.stmt_block(&[Kw::Elsif, Kw::Else, Kw::End])?;
        branches.push((cond, then_body));
        let mut else_body: Vec<Stmt> = Vec::new();
        loop {
            if self.at_kw(Kw::Elsif) {
                self.bump();
                let c = self.expr()?;
                self.expect_kw(Kw::Then)?;
                let t = self.stmt_block(&[Kw::Elsif, Kw::Else, Kw::End])?;
                branches.push((c, t));
            } else if self.at_kw(Kw::Else) {
                self.bump();
                else_body = self.stmt_block(&[Kw::End])?;
            } else {
                break;
            }
        }
        self.expect_kw(Kw::End)?;
        self.expect_kw(Kw::If)?;
        self.expect_op(Op::Semi)?;
        // Anida elsif: if a then … elsif b then … else … ≡ if a else [if b else […]]
        let mut tail = else_body;
        for (c, t) in branches.into_iter().rev() {
            tail = vec![Stmt { span, kind: StmtKind::If { cond: c, then_body: t, else_body: tail } }];
        }
        Ok(tail.pop().expect("if_stmt siempre produce al menos un If"))
    }

    fn case_stmt(&mut self, span: Span) -> Result<Stmt, Diagnostic> {
        self.expect_kw(Kw::Case)?;
        let scrutinee = self.expr()?;
        self.expect_kw(Kw::Is)?;
        let mut alts = Vec::new();
        while self.at_kw(Kw::When) {
            self.bump();
            let (tag, _) = self.expect_ident()?;
            let is_ok = match tag.as_str() {
                "Ok" => true,
                "Err" => false,
                _ => return Err(self.err("las alternativas de `case` son `Ok(...)` o `Err(...)`")),
            };
            self.expect_op(Op::LParen)?;
            let (binding, _) = self.expect_ident()?;
            self.expect_op(Op::RParen)?;
            self.expect_op(Op::FatArrow)?;
            let body = self.stmt_block(&[Kw::When, Kw::End])?;
            alts.push(CaseAlt { is_ok, binding, body });
        }
        self.expect_kw(Kw::End)?;
        self.expect_kw(Kw::Case)?;
        self.expect_op(Op::Semi)?;
        Ok(Stmt { span, kind: StmtKind::Case { scrutinee, alts } })
    }

    fn for_stmt(&mut self, span: Span) -> Result<Stmt, Diagnostic> {
        self.expect_kw(Kw::For)?;
        let (var, _) = self.expect_ident()?;
        self.expect_kw(Kw::In)?;
        let (from_lit, _) = self.signed_num()?;
        let from = i64::try_from(from_lit.m).map_err(|_| self.err("inicio de rango fuera de i64"))?;
        self.expect_op(Op::DotDot)?;
        let to = match &self.peek().tok {
            Tok::Num(n) if n.s == 0 && n.m >= 0 => {
                let v = i64::try_from(n.m).map_err(|_| self.err("fin de rango fuera de i64"))?;
                self.bump();
                ForBound::Num(v)
            }
            Tok::Ident(s) => {
                let name = s.clone();
                self.bump();
                ForBound::Param(name)
            }
            _ => return Err(self.err("se esperaba un entero o parámetro como fin del rango")),
        };
        self.expect_kw(Kw::Loop)?;
        let body = self.stmt_block(&[Kw::End])?;
        self.expect_kw(Kw::End)?;
        self.expect_kw(Kw::Loop)?;
        self.expect_op(Op::Semi)?;
        Ok(Stmt { span, kind: StmtKind::For { var, from, to, body } })
    }

    // ===== expresiones (precedencia §5) =====

    fn expr(&mut self) -> Result<Expr, Diagnostic> {
        let e = self.or_expr()?;
        if self.at_op(Op::Question) {
            self.bump();
            return Ok(Expr {
                span: e.span,
                kind: ExprKind::Propagate(Box::new(e)),
            });
        }
        Ok(e)
    }

    fn or_expr(&mut self) -> Result<Expr, Diagnostic> {
        let mut l = self.and_expr()?;
        while self.at_kw(Kw::Or) {
            self.bump();
            let r = self.and_expr()?;
            let sp = l.span;
            l = Expr { span: sp, kind: ExprKind::Or(Box::new(l), Box::new(r)) };
        }
        Ok(l)
    }

    fn and_expr(&mut self) -> Result<Expr, Diagnostic> {
        let mut l = self.cmp_expr()?;
        while self.at_kw(Kw::And) {
            self.bump();
            let r = self.cmp_expr()?;
            let sp = l.span;
            l = Expr { span: sp, kind: ExprKind::And(Box::new(l), Box::new(r)) };
        }
        Ok(l)
    }

    /// Comparación NO asociativa: `a < b < c` es error (el `<` sobrante
    /// aborta en el nivel del llamador).
    fn cmp_expr(&mut self) -> Result<Expr, Diagnostic> {
        let l = self.range_expr()?;
        let op = match &self.peek().tok {
            Tok::Op(Op::Eq) => Some(CmpOp::Eq),
            Tok::Op(Op::Ne) => Some(CmpOp::Ne),
            Tok::Op(Op::Lt) => Some(CmpOp::Lt),
            Tok::Op(Op::Le) => Some(CmpOp::Le),
            Tok::Op(Op::Gt) => Some(CmpOp::Gt),
            Tok::Op(Op::Ge) => Some(CmpOp::Ge),
            _ => None,
        };
        if let Some(op) = op {
            self.bump();
            let r = self.add_expr()?;
            let sp = l.span;
            return Ok(Expr { span: sp, kind: ExprKind::Cmp { op, lhs: Box::new(l), rhs: Box::new(r) } });
        }
        // M43: membresía/contención — `x in r` / `r1 in r2`.
        if self.at_kw(Kw::In) {
            self.bump();
            let r = self.range_expr()?;
            let sp = l.span;
            return Ok(Expr { span: sp, kind: ExprKind::Cmp { op: CmpOp::In, lhs: Box::new(l), rhs: Box::new(r) } });
        }
        Ok(l)
    }

    /// M43: construcción de intervalo `a..b` — se liga más fuerte que las
    /// comparaciones (y que `in`) y más débil que la suma.
    fn range_expr(&mut self) -> Result<Expr, Diagnostic> {
        let l = self.add_expr()?;
        if self.at_op(Op::DotDot) {
            let sp = l.span;
            self.bump();
            let r = self.add_expr()?;
            return Ok(Expr { span: sp, kind: ExprKind::Iv { lo: Box::new(l), hi: Box::new(r) } });
        }
        Ok(l)
    }

    fn add_expr(&mut self) -> Result<Expr, Diagnostic> {
        let mut l = self.mul_expr()?;
        loop {
            let op = if self.at_op(Op::Plus) {
                abada_lang::ast::BinOp::Add
            } else if self.at_op(Op::Minus) {
                abada_lang::ast::BinOp::Sub
            } else {
                break;
            };
            self.bump();
            let r = self.mul_expr()?;
            let sp = l.span;
            l = Expr {
                span: sp,
                kind: ExprKind::Bin { op, lhs: Box::new(l), rhs: Box::new(r) },
            };
        }
        Ok(l)
    }

    fn mul_expr(&mut self) -> Result<Expr, Diagnostic> {
        let mut l = self.pow_expr()?;
        loop {
            let op = if self.at_op(Op::Star) {
                abada_lang::ast::BinOp::Mul
            } else if self.at_op(Op::Slash) {
                abada_lang::ast::BinOp::Div
            } else if self.at_op(Op::DotMul) {
                abada_lang::ast::BinOp::Hadamard
            } else {
                break;
            };
            self.bump();
            let r = self.pow_expr()?;
            let sp = l.span;
            l = Expr { span: sp, kind: ExprKind::Bin { op, lhs: Box::new(l), rhs: Box::new(r) } };
        }
        Ok(l)
    }

    fn pow_expr(&mut self) -> Result<Expr, Diagnostic> {
        let base = self.unary_expr()?;
        if self.at_op(Op::Caret) {
            self.bump();
            let (n, _) = self.int_lit()?;
            let sp = base.span;
            let n = u32::try_from(n).map_err(|_| self.err("exponente fuera de u32"))?;
            return Ok(Expr { span: sp, kind: ExprKind::Pow { base: Box::new(base), exp: n } });
        }
        Ok(base)
    }

    fn unary_expr(&mut self) -> Result<Expr, Diagnostic> {
        if self.at_op(Op::Minus) {
            let sp = self.peek().span;
            self.bump();
            let inner = self.unary_expr()?;
            return Ok(Expr { span: sp, kind: ExprKind::Neg(Box::new(inner)) });
        }
        if self.at_kw(Kw::Not) {
            let sp = self.peek().span;
            self.bump();
            let inner = self.unary_expr()?;
            return Ok(Expr { span: sp, kind: ExprKind::Not(Box::new(inner)) });
        }
        self.postfix_expr()
    }

    fn postfix_expr(&mut self) -> Result<Expr, Diagnostic> {
        let mut e = self.primary()?;
        loop {
            if self.at_op(Op::LParen) {
                // llamada sobre un identificador (f(x)); sobre otro primario → error
                let (func, func_span) = match &e.kind {
                    ExprKind::Ident(s) => (s.clone(), e.span),
                    _ => return Err(self.err("llamada `(...)` sobre una expresión que no es función")),
                };
                self.bump();
                let args = self.args_until_rparen()?;
                let _ = func_span;
                e = Expr { span: e.span, kind: ExprKind::Call { func, generics: vec![], args } };
            } else if self.at_op(Op::LBracket) {
                // índice base 1: recv[fila, col]
                self.bump();
                let mut args = self.args_until_rbracket()?;
                if args.len() != 2 {
                    return Err(self.err("la indexación exige exactamente 2 índices: recv[fila, col]"));
                }
                let col = args.pop().expect("len 2");
                let row = args.pop().expect("len 2");
                e = Expr {
                    span: e.span,
                    kind: ExprKind::Index { recv: Box::new(e), row: Box::new(row), col: Box::new(col) },
                };
            } else if self.at_op(Op::Lt) && self.is_generic_call() {
                // f<8>(…): genéricos explícitos
                self.bump();
                let mut generics = Vec::new();
                loop {
                    let (v, _) = self.int_lit()?;
                    generics.push(v);
                    if self.at_op(Op::Comma) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                self.expect_op(Op::Gt)?;
                self.expect_op(Op::LParen)?;
                let args = self.args_until_rparen()?;
                let (func, _) = match &e.kind {
                    ExprKind::Ident(s) => (s.clone(), e.span),
                    _ => return Err(self.err("genéricos `<>` solo sobre identificadores de función")),
                };
                e = Expr { span: e.span, kind: ExprKind::Call { func, generics, args } };
            } else if self.at_op(Op::Tick) {
                // atributo Ada: x'round(2, half_even)
                self.bump();
                let (aname, _) = self.expect_ident()?;
                let name = match aname.as_str() {
                    "round" => AttrName::Round,
                    "div" => AttrName::Div,
                    "abs" => AttrName::Abs,
                    "transpose" => AttrName::Transpose,
                    "mod" => AttrName::Mod,
                    "sqrt" => AttrName::Sqrt,
                    "nroot" => AttrName::Nroot,
                    "lo" => AttrName::Lo,
                    "hi" => AttrName::Hi,
                    "width" => AttrName::Width,
                    "deriv" => AttrName::Deriv,
                    _ => return Err(self.err("atributo desconocido (round/div/abs/transpose/mod/sqrt/nroot/deriv)")),
                };
                let args = if self.at_op(Op::LParen) {
                    self.bump();
                    let a = self.args_until_rparen()?;
                    a
                } else {
                    Vec::new()
                };
                e = Expr { span: e.span, kind: ExprKind::Attr { recv: Box::new(e), name, args } };
            } else if self.at_op(Op::Dot) {
                // acceso a método: fx.valor() (errata RFC-0003: faltaba en la EBNF)
                self.bump();
                let (mname, _) = self.expect_ident()?;
                let args = if self.at_op(Op::LParen) {
                    self.bump();
                    self.args_until_rparen()?
                } else {
                    Vec::new()
                };
                e = Expr { span: e.span, kind: ExprKind::Method { recv: Box::new(e), name: mname, args } };
            } else {
                break;
            }
        }
        Ok(e)
    }

    /// Lookahead acotado: ¿`<int(,int)*>(` desde el `<` actual?
    fn is_generic_call(&self) -> bool {
        let mut i = self.pos + 1;
        let mut saw_int = false;
        loop {
            match self.toks.get(i).map(|t| &t.tok) {
                Some(Tok::Num(n)) if n.s == 0 && n.m >= 0 => {
                    saw_int = true;
                    i += 1;
                }
                Some(Tok::Op(Op::Comma)) if saw_int => i += 1,
                Some(Tok::Op(Op::Gt)) if saw_int => {
                    i += 1;
                    return matches!(self.toks.get(i).map(|t| &t.tok), Some(Tok::Op(Op::LParen)));
                }
                _ => return false,
            }
        }
    }

    fn args_until_rparen(&mut self) -> Result<Vec<Expr>, Diagnostic> {
        let mut out = Vec::new();
        if self.at_op(Op::RParen) {
            self.bump();
            return Ok(out);
        }
        loop {
            out.push(self.expr()?);
            if self.at_op(Op::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect_op(Op::RParen)?;
        Ok(out)
    }

    fn args_until_rbracket(&mut self) -> Result<Vec<Expr>, Diagnostic> {
        let mut out = Vec::new();
        if self.at_op(Op::RBracket) {
            self.bump();
            return Ok(out);
        }
        loop {
            out.push(self.expr()?);
            if self.at_op(Op::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect_op(Op::RBracket)?;
        Ok(out)
    }

    /// RFC-0006 fase A — la cota de un dominio: literal ENTERO (escala 0)
    /// o un binder anterior con desplazamiento (`k`, `p - 1`).
    fn quant_bound(&mut self) -> Result<Bound, Diagnostic> {
        if let Tok::Num(n) = &self.peek().tok {
            let lit = *n;
            self.bump();
            if lit.s != 0 {
                return Err(self.err(
                    "el dominio del cuantificador exige enteros (literales de escala 0)",
                ));
            }
            return Ok(Bound::Lit(lit.m));
        }
        if let Tok::Ident(s) = &self.peek().tok {
            let name = s.clone();
            self.bump();
            let mut off = 0i128;
            if self.at_op(Op::Minus) {
                self.bump();
                let (lit, _) = self.signed_num()?;
                if lit.s != 0 {
                    return Err(self.err(
                        "el desplazamiento del dominio exige enteros (literales de escala 0)",
                    ));
                }
                off = -lit.m;
            }
            return Ok(Bound::Var { name, off });
        }
        Err(self.err(
            "el dominio del cuantificador es un literal entero o un binder anterior (con desplazamiento `- n`)",
        ))
    }

    /// RFC-0006 fase A — el cuantificador acotado: `(all|exists) k in
    /// lo..hi, j in lo..hi : cuerpo` — el alcance del cuerpo es MAXIMAL
    /// (la convención estándar: el cuerpo se extiende hasta el fin de la
    /// expresión; los dominios son INCLUSIVOS, la convención del `for`).
    fn quant_expr(&mut self, is_all: bool, span: Span) -> Result<Expr, Diagnostic> {
        let mut binders = Vec::new();
        loop {
            let (name, _) = self.expect_ident()?;
            self.expect_kw(Kw::In)?;
            let lo = self.quant_bound()?;
            self.expect_op(Op::DotDot)?;
            let hi = self.quant_bound()?;
            binders.push(QuantBinder { name, lo, hi });
            if self.at_op(Op::Comma) {
                self.bump();
            } else {
                break;
            }
        }
        self.expect_op(Op::Colon)?;
        let body = self.expr()?;
        let kind = if is_all {
            ExprKind::All { binders, body: Box::new(body) }
        } else {
            ExprKind::Exists { binders, body: Box::new(body) }
        };
        Ok(Expr { span, kind })
    }

    fn primary(&mut self) -> Result<Expr, Diagnostic> {
        let span = self.peek().span;
        match &self.peek().tok {
            Tok::Kw(Kw::All) => {
                self.bump();
                return self.quant_expr(true, span);
            }
            Tok::Kw(Kw::Exists) => {
                self.bump();
                return self.quant_expr(false, span);
            }
            Tok::Num(n) => {
                let lit = *n;
                self.bump();
                // sufijo de unidad: n[unit_expr] — se consume AQUÍ, antes de
                // que postfix lo tome como índice.
                let unit = if self.at_op(Op::LBracket) {
                    self.bump();
                    let t = self.unit_expr()?;
                    self.expect_op(Op::RBracket)?;
                    Some(t)
                } else {
                    None
                };
                Ok(Expr { span, kind: ExprKind::Literal(lit, unit) })
            }
            Tok::FNum(v, w) => {
                let lit = (*v, *w);
                self.bump();
                let suffix = if self.at_op(Op::LBracket) {
                    self.bump();
                    let t = self.unit_expr()?;
                    self.expect_op(Op::RBracket)?;
                    Some(t)
                } else {
                    None
                };
                Ok(Expr { span, kind: ExprKind::FLit { v: lit.0, width: lit.1, suffix } })
            }
            Tok::Str(s) => {
                let text = s.clone();
                self.bump();
                Ok(Expr { span, kind: ExprKind::StrLit(text) })
            }
            Tok::Char(b) => {
                let byte = *b;
                self.bump();
                Ok(Expr { span, kind: ExprKind::CharLit(byte) })
            }
            Tok::Kw(Kw::True) => {
                self.bump();
                Ok(Expr { span, kind: ExprKind::True })
            }
            Tok::Kw(Kw::False) => {
                self.bump();
                Ok(Expr { span, kind: ExprKind::False })
            }
            Tok::Ident(s) => {
                let name = s.clone();
                self.bump();
                Ok(Expr { span, kind: ExprKind::Ident(name) })
            }
            Tok::Op(Op::LParen) => {
                self.bump();
                let e = self.expr()?;
                self.expect_op(Op::RParen)?;
                Ok(e)
            }
            Tok::Op(Op::LBracket) => {
                // literal de matriz: [ e, e ; e, e ]
                self.bump();
                let mut rows = Vec::new();
                loop {
                    let mut row = Vec::new();
                    loop {
                        row.push(self.expr()?);
                        if self.at_op(Op::Comma) {
                            self.bump();
                        } else {
                            break;
                        }
                    }
                    rows.push(row);
                    if self.at_op(Op::Semi) {
                        self.bump();
                    } else {
                        break;
                    }
                }
                self.expect_op(Op::RBracket)?;
                Ok(Expr { span, kind: ExprKind::MatrixLit(rows) })
            }
            _ => Err(self.err("se esperaba una expresión (literal/identificador/([matriz]/(paréntesis)")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parse_module;

    fn parse_ok(src: &str) -> Module {
        parse_module(src).unwrap_or_else(|d| panic!("debería parsear: {}", d.render()))
    }

    const MODULO_MIN: &str = "module m;\n";

    #[test]
    fn modulo_minimo() {
        let m = parse_ok(MODULO_MIN);
        assert_eq!(m.name, "m");
        assert!(m.units.is_empty());
    }

    #[test]
    fn unidades_y_tipos() {
        let m = parse_ok(
            "module m;\nunit kg;\nunit m;\nunit s;\nunit N = kg * m / s^2;\nunit J = N * m;\ntype Masa = Decimal<8, 3>[kg] where 0.001 .. 10000.000;\ntype X = Decimal<6, 2> where -100.000 .. 100.000;\n",
        );
        assert_eq!(m.units.len(), 5);
        let n = &m.units[3];
        assert_eq!(n.def.as_ref().unwrap().len(), 3);
        let t = &m.types[0];
        match &t.ty {
            TypeExpr::Decimal { digits, scale, unit: Some(u), range: Some((lo, hi)) } => {
                assert_eq!((*digits, *scale), (8, 3));
                assert_eq!(u.len(), 1);
                assert_eq!((lo.m, lo.s), (1, 3));
                assert_eq!((hi.m, hi.s), (10000000, 3));
            }
            other => panic!("tipo inesperado: {:?}", other),
        }
    }

    #[test]
    fn funcion_con_genericos_y_atributos() {
        let m = parse_ok(
            "module m;\nfunction f<N : Dim in 1..1024>(a : Matrix<N, 1, T>) -> Result<T> is\nbegin\n    return checked(acc'round(4, half_even));\nend f;\n",
        );
        let f = &m.functions[0];
        assert_eq!(f.generics.len(), 1);
        assert_eq!(f.generics[0].bound, Some((1, 1024)));
        assert_eq!(f.body.len(), 1);
    }

    #[test]
    fn if_elsif_else_se_anida() {
        let m = parse_ok(
            "module m;\nfunction f(a : T) -> T is\nbegin\n    if a >= 1.0 then\n        return a;\n    elsif a >= 0.5 then\n        return a;\n    else\n        return a;\n    end if;\nend f;\n",
        );
        let f = &m.functions[0];
        match &f.body[0].kind {
            StmtKind::If { else_body, .. } => match &else_body[0].kind {
                StmtKind::If { else_body: e2, .. } => assert_eq!(e2.len(), 1),
                other => panic!("elsif no anidado: {:?}", other),
            },
            other => panic!("no es if: {:?}", other),
        }
    }

    #[test]
    fn sufijo_unidad_vs_indexacion() {
        let m = parse_ok(
            "module m;\nfunction f(a : Matrix<8, 1, T>, b : Matrix<1, 3, T>) -> Matrix<8, 3, T> is\nbegin\n    let g = [ 0.000, 0.000, -9.807[m/s^2] ];\n    let x = a[1, 1] + b[1, 2];\n    return (a * b)'transpose;\nend f;\n",
        );
        let f = &m.functions[0];
        // `let g = [ ... ]` es literal de matriz con elemento con sufijo
        match &f.body[0].kind {
            StmtKind::Let { init, .. } => {
                assert!(matches!(init.kind, ExprKind::MatrixLit(_)));
            }
            other => panic!("no es let: {:?}", other),
        }
        // `a[1, 1]` es índice
        match &f.body[1].kind {
            StmtKind::Let { init, .. } => {
                assert!(matches!(init.kind, ExprKind::Bin { .. }));
            }
            other => panic!("no es let: {:?}", other),
        }
    }

    #[test]
    fn llamada_generica_vs_comparacion() {
        let m = parse_ok(
            "module m;\nfunction f(a : T) -> T is\nbegin\n    let x = g<8>(a);\n    let y = a >= 2.00;\n    return x;\nend f;\n",
        );
        let f = &m.functions[0];
        match &f.body[0].kind {
            StmtKind::Let { init, .. } => match &init.kind {
                ExprKind::Call { generics, .. } => assert_eq!(generics, &vec![8i64]),
                other => panic!("no es llamada genérica: {:?}", other),
            },
            _ => panic!(),
        }
        match &f.body[1].kind {
            StmtKind::Let { init, .. } => {
                assert!(matches!(init.kind, ExprKind::Cmp { .. }));
            }
            _ => panic!(),
        }
    }

    #[test]
    fn cierre_nominal_incorrecto_es_error() {
        let d = parse_module("module m;\nfunction f(a : T) -> T is\nbegin\n    return a;\nend g;\n").unwrap_err();
        assert_eq!(d.code, DiagCode::E0900);
        assert!(d.detail.contains("no coincide"));
    }

    #[test]
    fn comparacion_no_asociativa_es_error_de_sintaxis() {
        // a < b < c: el segundo < queda colgando → error E0900 en la sentencia
        let d = parse_module(
            "module m;\nfunction f(a : T, b : T, c : T) -> Boolean is\nbegin\n    return a < b < c;\nend f;\n",
        )
        .unwrap_err();
        assert_eq!(d.code, DiagCode::E0900);
    }

    #[test]
    fn while_y_case_se_parsean() {
        let m = parse_ok(
            "module m;\nfunction f(a : T) -> T is\nbegin\n    while a >= 1.0 loop\n        a := a;\n    end loop;\n    return a;\nend f;\n",
        );
        assert!(matches!(m.functions[0].body[0].kind, StmtKind::While { .. }));

        let m2 = parse_ok(
            "module m;\nfunction f(r : Result<T>) -> T is\nbegin\n    case r is\n        when Ok(v) => return v;\n        when Err(e) => return r;\n    end case;\nend f;\n",
        );
        assert!(matches!(m2.functions[0].body[0].kind, StmtKind::Case { .. }));
    }

    #[test]
    fn metodo_y_propagacion() {
        let m = parse_ok(
            "module m;\nfunction f(fx : Fuente<T>) -> Result<T> is\nbegin\n    let v = fx.valor();\n    return checked(v)?;\nend f;\n",
        );
        let f = &m.functions[0];
        match &f.body[1].kind {
            StmtKind::Return(Some(e)) => {
                assert!(matches!(e.kind, ExprKind::Propagate(_)));
            }
            other => panic!("return inesperado: {:?}", other),
        }
    }

    #[test]
    fn falta_punto_y_coma_es_error_con_span() {
        let d = parse_module("module m;\nfunction f(a : T) -> T is\nbegin\n    return a\nend f;\n").unwrap_err();
        assert_eq!(d.code, DiagCode::E0900);
        assert_eq!(d.span, Some(Span::new(5, 1))); // el `end` sin `;`
    }
}
