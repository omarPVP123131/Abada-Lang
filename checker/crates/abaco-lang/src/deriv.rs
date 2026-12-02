//! M45 (v0.6.3): DERIVACIÓN SIMBÓLICA PURA — ∂f/∂x por reglas algebraicas
//! sobre el ÁRBOL del modelo. El nombre de una función local es un VALOR:
//! `f'deriv(p, v1, …, vn)` construye en compile-time la expresión EXACTA de
//! la derivada parcial ∂f/∂p EVALUADA en los argumentos, por las reglas:
//!
//!   d(c)/dx              = 0 con unidad U(c)/U(x) — el cero HEREDA la unidad
//!   d(x)/dx              = 1 adimensional (U(x)/U(x))
//!   d(y)/dx              = 0 con unidad U(y)/U(x) — y parámetro ≠ x
//!   d(a±b)/dx            = da/dx ± db/dx
//!   d(a·b)/dx            = da/dx·b + a·db/dx
//!   d(a'div(b,F,modo))/dx = (da/dx·b − a·db/dx)'div(b·b, F, modo)
//!   d(−a)/dx             = −da/dx
//!   d(a^k)/dx            = k·a^(k−1)·da/dx
//!   d(checked(e))/dx     = d(e)/dx — la derivada del PAYLOAD
//!
//! La consistencia de unidades es TEOREMA de la construcción: cada término
//! de una suma tiene unidad U(subexpresión)/U(x) y las reglas del producto
//! y del cociente la preservan (por eso el cero y el uno HEREDAN unidades
//! por cociente de términos). La 'div del modelo presta F y modo: si el
//! cociente del modelo es EXACTO a F, la derivada también lo es. Después,
//! la expresión construida se INFIERE/BAJA con el machinery estándar vía
//! sustitución de parámetros por argumentos: no hay diferenciación
//! numérica — es álgebra EXACTA, la misma frontera en checker y C emitido.

use abaco_domain::diag::Span;
use crate::ast::{AttrName, BinOp, Expr, ExprKind, FunctionDecl, LitNum, StmtKind, UnitTerms};

/// El cuerpo modelo: la función debe ser EXACTAMENTE `return expr;` —
/// straight-line sin let/for/while/if (el sitio emisor lo rechaza con
/// E0806). Devuelve el CLON de la expresión del modelo.
pub fn modelo_de(f: &FunctionDecl) -> Option<Expr> {
    if f.body.len() != 1 {
        return None;
    }
    match &f.body[0].kind {
        StmtKind::Return(Some(e)) => Some(e.clone()),
        _ => None,
    }
}

/// Error de la derivación — el sitio emisor lo traduce al código canónico.
#[derive(Debug)]
pub enum DerivErr {
    /// E0807: 'deriv mal dirigida — parámetro ajeno o aridad de la llamada.
    Dirigida(String),
    /// E0808: operación no derivable simbólicamente en v1.
    Op(String),
}

/// Cociente de términos de unidad: exps de `a` MENOS exps de `b` — U(a)/U(b).
/// Merge por nombre, ceros fuera, orden canónico (BTreeMap).
pub fn terms_quotient(a: &UnitTerms, b: &UnitTerms) -> UnitTerms {
    let mut m: std::collections::BTreeMap<String, i32> = std::collections::BTreeMap::new();
    for (k, e) in a {
        *m.entry(k.clone()).or_insert(0) += *e;
    }
    for (k, e) in b {
        *m.entry(k.clone()).or_insert(0) -= *e;
    }
    m.retain(|_, e| *e != 0);
    m.into_iter().collect()
}

fn lit(m: i128, s: u8, unit: Option<UnitTerms>) -> Expr {
    Expr {
        span: Span::synthetic(),
        kind: ExprKind::Literal(LitNum::new(m, s), unit),
    }
}

fn bin(op: BinOp, a: Expr, b: Expr) -> Expr {
    Expr {
        span: Span::synthetic(),
        kind: ExprKind::Bin {
            op,
            lhs: Box::new(a),
            rhs: Box::new(b),
        },
    }
}

/// Construye la expresión ∂f/∂target EVALUADA en `args` (sustitución de
/// parámetros por argumentos). `params` son los pares (nombre, términos de
/// unidad) del modelo — SOLO escalares Decimal.
pub fn derivar(
    params: &[(String, UnitTerms)],
    body: &Expr,
    args: &[Expr],
    target: &str,
) -> Result<Expr, DerivErr> {
    let pnames: Vec<&str> = params.iter().map(|(n, _)| n.as_str()).collect();
    if !pnames.contains(&target) {
        return Err(DerivErr::Dirigida(format!(
            "`{}` no es parámetro del modelo (parámetros: {})",
            target,
            if pnames.is_empty() {
                "ninguno".to_string()
            } else {
                pnames.join(", ")
            }
        )));
    }
    if args.len() != params.len() {
        return Err(DerivErr::Dirigida(format!(
            "aridad: el modelo tiene {} parámetro(s) y la derivada se evaluó con {} valor(es) — f'deriv(p, v1, …, vn)",
            params.len(),
            args.len()
        )));
    }
    let de = d(body, target, params)?;
    // Los argumentos sustituidos HEREDAN la unidad del parámetro: el
    // teorema de construcción produce ceros/unos con U(var)/U(x), y esos
    // cocientes solo se cancelan si el valor sustituido habla con la
    // unidad del parámetro (200.0000[g], no 200.0000 desnudo).
    let subs: Vec<(String, Expr)> = params
        .iter()
        .zip(args.iter())
        .map(|((n, un), a)| {
            let e = match (&a.kind, un.is_empty()) {
                (ExprKind::Literal(l, None), false) => Expr {
                    span: a.span.clone(),
                    kind: ExprKind::Literal(l.clone(), Some(un.clone())),
                },
                _ => a.clone(),
            };
            (n.clone(), e)
        })
        .collect();
    Ok(sustituir(&de, &subs))
}

fn ux_of(params: &[(String, UnitTerms)], target: &str) -> UnitTerms {
    params
        .iter()
        .find(|(n, _)| n == target)
        .map(|(_, t)| t.clone())
        .unwrap_or_default()
}

/// El motor de reglas — construye d(e)/dx como expresión sintética.
fn d(e: &Expr, target: &str, params: &[(String, UnitTerms)]) -> Result<Expr, DerivErr> {
    let ux = ux_of(params, target);
    match &e.kind {
        // d(c)/dx = 0 con unidad U(c)/U(x) — el cero hereda la unidad.
        ExprKind::Literal(_, ua) => {
            let empty = Vec::new();
            let ua = ua.as_ref().unwrap_or(&empty);
            Ok(lit(0, 0, Some(terms_quotient(ua, &ux))))
        }
        ExprKind::Ident(n) => {
            if n == target {
                // d(x)/dx = 1 — adimensional (U(x)/U(x)).
                Ok(lit(1, 0, None))
            } else if let Some((_, un)) = params.iter().find(|(p, _)| p == n) {
                // d(y)/dx = 0 con unidad U(y)/U(x).
                Ok(lit(0, 0, Some(terms_quotient(un, &ux))))
            } else {
                Err(DerivErr::Op(format!(
                    "el modelo referencia `{}`, que no es parámetro — los modelos v1 solo usan sus parámetros",
                    n
                )))
            }
        }
        ExprKind::Bin { op, lhs, rhs } => match op {
            BinOp::Add => Ok(bin(
                BinOp::Add,
                d(lhs, target, params)?,
                d(rhs, target, params)?,
            )),
            BinOp::Sub => Ok(bin(
                BinOp::Sub,
                d(lhs, target, params)?,
                d(rhs, target, params)?,
            )),
            BinOp::Mul => {
                // d(a·b)/dx = da/dx·b + a·db/dx
                let da = d(lhs, target, params)?;
                let db = d(rhs, target, params)?;
                Ok(bin(
                    BinOp::Add,
                    bin(BinOp::Mul, da, (**rhs).clone()),
                    bin(BinOp::Mul, (**lhs).clone(), db),
                ))
            }
            BinOp::Div => Err(DerivErr::Op(
                "`/` no existe en el universo Exact: el modelo debe dividir con 'div(b, F, modo) para ser derivable".to_string(),
            )),
            BinOp::Hadamard => Err(DerivErr::Op(
                "el modelo es escalar: Hadamard es de matrices".to_string(),
            )),
        },
        ExprKind::Neg(x) => Ok(Expr {
            span: Span::synthetic(),
            kind: ExprKind::Neg(Box::new(d(x, target, params)?)),
        }),
        ExprKind::Pow { base, exp } => {
            if *exp == 0 {
                // d(a^0)/dx = 0 con unidad U(1)/U(x) = 1/U(x).
                Ok(lit(0, 0, Some(terms_quotient(&Vec::new(), &ux))))
            } else if *exp == 1 {
                d(base, target, params)
            } else {
                // d(a^k)/dx = k·a^(k−1)·da/dx
                let da = d(base, target, params)?;
                Ok(bin(
                    BinOp::Mul,
                    bin(
                        BinOp::Mul,
                        lit(*exp as i128, 0, None),
                        Expr {
                            span: Span::synthetic(),
                            kind: ExprKind::Pow {
                                base: Box::new((**base).clone()),
                                exp: exp - 1,
                            },
                        },
                    ),
                    da,
                ))
            }
        }
        // d(a'div(b, F, modo))/dx = (da/dx·b − a·db/dx)'div(b·b, F, modo)
        // — la 'div del modelo PRESTA F y modo al cociente de la regla.
        ExprKind::Attr { recv, name: AttrName::Div, args } if args.len() == 3 => {
            let b = &args[0];
            let da = d(recv, target, params)?;
            let db = d(b, target, params)?;
            let numer = bin(
                BinOp::Sub,
                bin(BinOp::Mul, da, (*b).clone()),
                bin(BinOp::Mul, (**recv).clone(), db),
            );
            let bb = bin(BinOp::Mul, (*b).clone(), (*b).clone());
            Ok(Expr {
                span: Span::synthetic(),
                kind: ExprKind::Attr {
                    recv: Box::new(numer),
                    name: AttrName::Div,
                    args: vec![bb, args[1].clone(), args[2].clone()],
                },
            })
        }
        // d(checked(e))/dx = d(e)/dx — la derivada del PAYLOAD (el canal
        // Result es contabilidad, no matemática). El divisor simbólico de
        // la regla del cociente se DEMUESTRA tras la sustitución: con
        // argumentos literales no nulos, b·b ≠ 0 por forma (R3). El parser
        // baja `checked(x)` como LLAMADA especial (ExprKind::Call con func
        // "checked"); el brazo Checked cubre la construcción directa M0.
        ExprKind::Checked(x) => d(x, target, params),
        ExprKind::Call { func, args, generics: _ } if func == "checked" && args.len() == 1 => {
            d(&args[0], target, params)
        }
        ExprKind::Attr { name, .. } => Err(DerivErr::Op(format!(
            "'{} no es derivable simbólicamente en v1",
            attr_show(*name)
        ))),
        other => Err(DerivErr::Op(format!(
            "operación no derivable simbólicamente en v1: modelos = literales, parámetros, + − ·, 'div(F, modo), −x, ^entero, checked (vino {:?})",
            std::mem::discriminant(other)
        ))),
    }
}

fn attr_show(a: AttrName) -> &'static str {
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

/// Sustituye Ident(param) por el argumento en TODA la expresión (post-
/// derivar solo quedan literales, idents, + − ·, ^, 'div y checked).
/// El argumento conserva SU span — los errores de la expresión expandida
/// apuntan al sitio de la llamada.
pub fn sustituir(e: &Expr, subs: &[(String, Expr)]) -> Expr {
    let kind = match &e.kind {
        ExprKind::Literal(l, u) => ExprKind::Literal(l.clone(), u.clone()),
        ExprKind::Ident(n) => match subs.iter().find(|(s, _)| s == n) {
            Some((_, a)) => return a.clone(),
            None => ExprKind::Ident(n.clone()),
        },
        ExprKind::Bin { op, lhs, rhs } => ExprKind::Bin {
            op: *op,
            lhs: Box::new(sustituir(lhs, subs)),
            rhs: Box::new(sustituir(rhs, subs)),
        },
        ExprKind::Neg(x) => ExprKind::Neg(Box::new(sustituir(x, subs))),
        ExprKind::Pow { base, exp } => ExprKind::Pow {
            base: Box::new(sustituir(base, subs)),
            exp: *exp,
        },
        ExprKind::Attr { recv, name, args } => ExprKind::Attr {
            recv: Box::new(sustituir(recv, subs)),
            name: *name,
            args: args.iter().map(|a| sustituir(a, subs)).collect(),
        },
        ExprKind::Checked(x) => ExprKind::Checked(Box::new(sustituir(x, subs))),
        // M45: el parser baja `checked(x)` como LLAMADA especial — la
        // derivada reenvuelta vuelve a ser una llamada y sus argumentos
        // TAMBIÉN se sustituyen (si no, los idents del modelo sobreviven).
        ExprKind::Call { func, args, generics } => ExprKind::Call {
            func: func.clone(),
            args: args.iter().map(|a| sustituir(a, subs)).collect(),
            generics: generics.clone(),
        },
        other => other.clone(),
    };
    Expr {
        span: e.span.clone(),
        kind,
    }
}
