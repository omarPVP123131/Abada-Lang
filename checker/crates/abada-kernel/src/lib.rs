//! EL KERNEL DE BRUIJN — el verificador INDEPENDIENTE del refutador
//! exacto (RFC-0006 §4, fase B).
//!
//! La demostración del refutador es un CERTIFICADO (JSON canónico) más
//! ESTE verificador, pequeño y auditable a mano. El criterio de de
//! Bruijn: el cuerpo de la propiedad se convierte a índices de de Bruijn
//! (los nombres desaparecen — una captura de variable es imposible por
//! construcción) y el kernel RE-ENUMERA el dominio con su propio
//! evaluador exacto, sin intervalos, sin octágonos, sin poda: la verdad
//! bruta punto a punto. Si el veredicto del kernel y el del certificado
//! coinciden, hay DOS lecturas independientes del mismo lenguaje.
//!
//! Independencia (el contrato del RFC): cero dependencias de `abada-app`
//! — el kernel comparte SOLO la definición del lenguaje (lexer/parser/
//! AST, «otra lectura del mismo código») y tiene su propia aritmética.
//! Lo que podría estar mal del checker (intervalos, octágonos, tri-estado,
//! podas) el kernel no lo ejecuta jamás.
//!
//! Los límites honestos del kernel: solo evalúa aritmética exacta de los
//! binders (+ − × negación, comparaciones, and/or/not y cuantificadores
//! anidados). Un cuerpo que refiera parámetros de la propiedad, divida,
//! llame funciones o use el universo Approx NO es verificable por el
//! kernel — lo dice en lugar de inventar.

use abada_lang::ast::{BinOp, Bound, CmpOp, Expr, ExprKind, Module, QuantBinder};

// ═══════════════════════════════════════════════════════════════════════
// FNV-1a 64 — el lazo certificado ↔ módulo (8 líneas, duplicadas a
// propósito: la independencia del kernel es el punto del RFC).
// ═══════════════════════════════════════════════════════════════════════

pub fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

// ═══════════════════════════════════════════════════════════════════════
// EL CERTIFICADO — lector JSON mínimo (esquema fijo del RFC-0006 §4).
// Solo enteros, cadenas, arreglos, objetos y null: el certificado es
// canónico y el lector rechaza lo que no entienda.
// ═══════════════════════════════════════════════════════════════════════

#[derive(Debug, Clone)]
enum Json {
    Null,
    Num(i128),
    Str(String),
    Arr(Vec<Json>),
    Obj(Vec<(String, Json)>),
}

struct P<'a> {
    b: &'a [u8],
    i: usize,
}

impl<'a> P<'a> {
    fn ws(&mut self) {
        while self.i < self.b.len() && matches!(self.b[self.i], b' ' | b'\n' | b'\t' | b'\r') {
            self.i += 1;
        }
    }
    fn eat(&mut self, c: u8) -> Result<(), String> {
        self.ws();
        if self.i < self.b.len() && self.b[self.i] == c {
            self.i += 1;
            Ok(())
        } else {
            Err(format!("se esperaba '{}' en el byte {}", c as char, self.i))
        }
    }
    fn val(&mut self) -> Result<Json, String> {
        self.ws();
        match self.b.get(self.i) {
            None => Err("JSON truncado".to_string()),
            Some(b'n') => {
                self.i += 1;
                for c in b"ull" {
                    if self.b.get(self.i) == Some(c) {
                        self.i += 1;
                    } else {
                        return Err("literal malformado".to_string());
                    }
                }
                Ok(Json::Null)
            }
            Some(b'"') => self.str_json(),
            Some(b'[') => self.arr(),
            Some(b'{') => self.obj(),
            Some(c) if c.is_ascii_digit() || *c == b'-' => self.num(),
            Some(c) => Err(format!("byte inesperado '{}' en {}", *c as char, self.i)),
        }
    }
    fn num(&mut self) -> Result<Json, String> {
        let st = self.i;
        if self.b.get(self.i) == Some(&b'-') {
            self.i += 1;
        }
        while self.i < self.b.len() && self.b[self.i].is_ascii_digit() {
            self.i += 1;
        }
        // el esquema solo lleva enteros: fracción o exponente = rechazo
        if self.i < self.b.len()
            && (self.b[self.i] == b'.' || self.b[self.i] == b'e' || self.b[self.i] == b'E')
        {
            return Err("el certificado canónico solo lleva enteros".to_string());
        }
        let txt = std::str::from_utf8(&self.b[st..self.i])
            .map_err(|_| "UTF-8 malformado".to_string())?;
        txt.parse::<i128>()
            .map(Json::Num)
            .map_err(|_| "entero fuera de rango".to_string())
    }
    fn str_json(&mut self) -> Result<Json, String> {
        self.eat(b'"')?;
        let mut s = String::new();
        loop {
            match self.b.get(self.i) {
                None => return Err("cadena sin cerrar".to_string()),
                Some(b'"') => {
                    self.i += 1;
                    return Ok(Json::Str(s));
                }
                Some(b'\\') => {
                    self.i += 1;
                    match self.b.get(self.i) {
                        Some(b'"') => s.push('"'),
                        Some(b'\\') => s.push('\\'),
                        Some(b'/') => s.push('/'),
                        Some(b'n') => s.push('\n'),
                        Some(b't') => s.push('\t'),
                        _ => return Err("escape desconocido".to_string()),
                    }
                    self.i += 1;
                }
                Some(_) => {
                    let st = self.i;
                    while self.i < self.b.len() && self.b[self.i] != b'"' && self.b[self.i] != b'\\'
                    {
                        self.i += 1;
                    }
                    let chunk = std::str::from_utf8(&self.b[st..self.i])
                        .map_err(|_| "UTF-8 malformado".to_string())?;
                    s.push_str(chunk);
                }
            }
        }
    }
    fn arr(&mut self) -> Result<Json, String> {
        self.eat(b'[')?;
        let mut v = Vec::new();
        self.ws();
        if self.b.get(self.i) == Some(&b']') {
            self.i += 1;
            return Ok(Json::Arr(v));
        }
        loop {
            v.push(self.val()?);
            self.ws();
            match self.b.get(self.i) {
                Some(b',') => {
                    self.i += 1;
                }
                Some(b']') => {
                    self.i += 1;
                    return Ok(Json::Arr(v));
                }
                _ => return Err("arreglo sin cerrar".to_string()),
            }
        }
    }
    fn obj(&mut self) -> Result<Json, String> {
        self.eat(b'{')?;
        let mut v: Vec<(String, Json)> = Vec::new();
        self.ws();
        if self.b.get(self.i) == Some(&b'}') {
            self.i += 1;
            return Ok(Json::Obj(v));
        }
        loop {
            let k = match self.str_json()? {
                Json::Str(s) => s,
                _ => unreachable!("str_json devuelve Str"),
            };
            self.eat(b':')?;
            let x = self.val()?;
            v.push((k, x));
            self.ws();
            match self.b.get(self.i) {
                Some(b',') => {
                    self.i += 1;
                }
                Some(b'}') => {
                    self.i += 1;
                    return Ok(Json::Obj(v));
                }
                _ => return Err("objeto sin cerrar".to_string()),
            }
        }
    }
}

/// El certificado canónico del RFC-0006 §4 — los NUEVE campos exactos.
#[derive(Debug, Clone)]
pub struct Cert {
    pub modulo: u64,
    pub propiedad: String,
    pub clase: String,
    /// Por binder: Some((lo, hi)) si ambas cotas son literales; None si la
    /// cota depende de otro binder (el kernel la deriva del MÓDULO).
    pub dominio: Vec<Option<(i128, i128)>>,
    pub veredicto: String,
    pub testigo: Option<Vec<(String, i128)>>,
    pub podados_octagono: u64,
    pub evaluados: u64,
    pub presupuesto: u64,
}

pub fn parse_cert(txt: &str) -> Result<Cert, String> {
    let mut p = P { b: txt.as_bytes(), i: 0 };
    let j = p.val()?;
    let obj = match j {
        Json::Obj(o) => o,
        _ => return Err("el certificado no es un objeto JSON".to_string()),
    };
    let toma = |k: &str| -> Result<Json, String> {
        obj.iter()
            .find(|(key, _)| key == k)
            .map(|(_, v)| v.clone())
            .ok_or_else(|| format!("falta el campo `{}`", k))
    };
    let num = |k: &str| -> Result<i128, String> {
        match toma(k)? {
            Json::Num(n) => Ok(n),
            _ => Err(format!("`{}` no es un entero", k)),
        }
    };
    let str_ = |k: &str| -> Result<String, String> {
        match toma(k)? {
            Json::Str(s) => Ok(s),
            _ => Err(format!("`{}` no es una cadena", k)),
        }
    };
    let modulo = num("modulo")?;
    if modulo < 0 {
        return Err("`modulo` es un hash FNV-1a 64 — no negativo".to_string());
    }
    // el dominio: [[lo, hi] | null, …]
    let dom = match toma("dominio")? {
        Json::Arr(xs) => {
            let mut v = Vec::new();
            for x in xs {
                match x {
                    Json::Null => v.push(None),
                    Json::Arr(par) if par.len() == 2 => {
                        let a = match &par[0] {
                            Json::Num(n) => *n,
                            _ => return Err("dominio con cota no entera".to_string()),
                        };
                        let b = match &par[1] {
                            Json::Num(n) => *n,
                            _ => return Err("dominio con cota no entera".to_string()),
                        };
                        v.push(Some((a, b)));
                    }
                    _ => {
                        return Err("dominio malformado (se esperaba [lo,hi] o null)".to_string())
                    }
                }
            }
            v
        }
        _ => return Err("`dominio` no es un arreglo".to_string()),
    };
    let testigo = match toma("testigo")? {
        Json::Null => None,
        Json::Obj(o) => {
            let mut v = Vec::new();
            for (k, x) in o {
                match x {
                    Json::Num(n) => v.push((k, n)),
                    _ => return Err("testigo con valor no entero".to_string()),
                }
            }
            Some(v)
        }
        _ => return Err("`testigo` no es null ni objeto".to_string()),
    };
    Ok(Cert {
        modulo: modulo as u64,
        propiedad: str_("propiedad")?,
        clase: str_("clase")?,
        dominio: dom,
        veredicto: str_("veredicto")?,
        testigo,
        podados_octagono: num("podados_octagono")?.max(0) as u64,
        evaluados: num("evaluados")?.max(0) as u64,
        presupuesto: num("presupuesto")?.max(0) as u64,
    })
}

// ═══════════════════════════════════════════════════════════════════════
// DE BRUIJN — el árbol sin nombres. Una captura de variable es imposible:
// `Var(i)` es la distancia al binder MÁS CERCANO que la introduce.
// ═══════════════════════════════════════════════════════════════════════

/// Valor exacto: mantissa + escala (el par exacto, cero coma flotante).
#[derive(Clone, Copy, Debug)]
struct EV {
    m: i128,
    s: u8,
}

#[derive(Clone, Copy)]
enum Tri {
    V(bool),
    U, // no decidido (presupuesto agotado u overflow honesto)
}

/// Cota de un dominio en de Bruijn: literal, o binder (índice) + desplazamiento.
#[derive(Clone, Copy, Debug)]
enum DBnd {
    Lit(i128),
    Var(usize, i128),
}

/// La pareja de cotas de un binder.
#[derive(Clone, Copy, Debug)]
struct Par {
    lo: DBnd,
    hi: DBnd,
}

#[derive(Debug)]
enum DT {
    Lit(EV),
    Var(usize),
    Neg(Box<DT>),
    Add(Box<DT>, Box<DT>),
    Sub(Box<DT>, Box<DT>),
    Mul(Box<DT>, Box<DT>),
    /// 0 Eq · 1 Ne · 2 Lt · 3 Le · 4 Gt · 5 Ge
    Cmp(u8, Box<DT>, Box<DT>),
    And(Box<DT>, Box<DT>),
    Or(Box<DT>, Box<DT>),
    Not(Box<DT>),
    All(Vec<Par>, Box<DT>),
    Exists(Vec<Par>, Box<DT>),
}

/// La conversión de las cotas ANTES de push cada nombre (el binder no se
/// ve a sí mismo en sus cotas — la semántica de alcance del parser).
/// DEJA los nombres en la pila: quien convierte el cuerpo hace el pop.
fn conv_binders(binders: &[QuantBinder], st: &mut Vec<String>) -> Result<Vec<Par>, String> {
    let mut out = Vec::new();
    for b in binders {
        let conv_bnd = |x: &Bound, st: &Vec<String>| -> Result<DBnd, String> {
            match x {
                Bound::Lit(m) => Ok(DBnd::Lit(*m)),
                Bound::Var { name, off } => {
                    let pos = st.iter().rev().position(|y| y == name);
                    match pos {
                        Some(i) => Ok(DBnd::Var(i, *off)),
                        None => Err(format!(
                            "la cota refiere `{}` fuera de los binders — el kernel solo verifica barridos auto-contenidos",
                            name
                        )),
                    }
                }
            }
        };
        let lo = conv_bnd(&b.lo, st)?;
        let hi = conv_bnd(&b.hi, st)?;
        out.push(Par { lo, hi });
        st.push(b.name.clone());
    }
    Ok(out)
}

/// La conversión AST con nombres → árbol de de Bruijn. `st` es la pila de
/// nombres en scope; `Var` busca desde el FINAL (el binder más cercano —
/// el sombreado cae de la construcción).
fn conv(e: &Expr, st: &mut Vec<String>) -> Result<DT, String> {
    match &e.kind {
        ExprKind::Literal(l, _) => Ok(DT::Lit(EV { m: l.m, s: l.s })),
        ExprKind::Ident(n) => {
            let pos = st.iter().rev().position(|x| x == n);
            match pos {
                Some(i) => Ok(DT::Var(i)),
                None => Err(format!(
                    "el cuerpo refiere `{}` fuera de los binders — el kernel solo verifica barridos auto-contenidos",
                    n
                )),
            }
        }
        ExprKind::Neg(a) => Ok(DT::Neg(Box::new(conv(a, st)?))),
        ExprKind::Bin { op, lhs, rhs } => match op {
            BinOp::Add => Ok(DT::Add(Box::new(conv(lhs, st)?), Box::new(conv(rhs, st)?))),
            BinOp::Sub => Ok(DT::Sub(Box::new(conv(lhs, st)?), Box::new(conv(rhs, st)?))),
            BinOp::Mul => Ok(DT::Mul(Box::new(conv(lhs, st)?), Box::new(conv(rhs, st)?))),
            _ => Err("el kernel no evalúa división ni Hadamard en el barrido".to_string()),
        },
        ExprKind::Cmp { op, lhs, rhs } => {
            let c = match op {
                CmpOp::Eq => 0u8,
                CmpOp::Ne => 1,
                CmpOp::Lt => 2,
                CmpOp::Le => 3,
                CmpOp::Gt => 4,
                CmpOp::Ge => 5,
                CmpOp::In => return Err("`in` no es parte del barrido del kernel".to_string()),
            };
            Ok(DT::Cmp(c, Box::new(conv(lhs, st)?), Box::new(conv(rhs, st)?)))
        }
        ExprKind::And(a, b) => Ok(DT::And(Box::new(conv(a, st)?), Box::new(conv(b, st)?))),
        ExprKind::Or(a, b) => Ok(DT::Or(Box::new(conv(a, st)?), Box::new(conv(b, st)?))),
        ExprKind::Not(a) => Ok(DT::Not(Box::new(conv(a, st)?))),
        ExprKind::All { binders, body } => {
            let bs = conv_binders(binders, st)?;
            let b = conv(body, st)?;
            for _ in binders {
                st.pop();
            }
            Ok(DT::All(bs, Box::new(b)))
        }
        ExprKind::Exists { binders, body } => {
            let bs = conv_binders(binders, st)?;
            let b = conv(body, st)?;
            for _ in binders {
                st.pop();
            }
            Ok(DT::Exists(bs, Box::new(b)))
        }
        _ => Err(
            "el kernel solo evalúa la aritmética exacta de los binders (+ − × negación, comparaciones, and/or/not y cuantificadores anidados)"
                .to_string(),
        ),
    }
}

/// La forma booleana del cuerpo — el espejo del `exige_bool_shape` del
/// checker (comparación, combinación and/or/not, o cuantificador anidado).
fn bool_shape(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::Cmp { .. } => true,
        ExprKind::And(a, b) | ExprKind::Or(a, b) => bool_shape(a) && bool_shape(b),
        ExprKind::Not(a) => bool_shape(a),
        ExprKind::All { body, .. } | ExprKind::Exists { body, .. } => bool_shape(body),
        _ => false,
    }
}

// ═══════════════════════════════════════════════════════════════════════
// EL EVALUADOR EXACTO — aritmética de mantissa+escala, overflow honesto
// (None → Unknown: el kernel se rinde, jamás inventa un bit).
// ═══════════════════════════════════════════════════════════════════════

fn alinea(a: EV, b: EV) -> Option<(EV, EV)> {
    if a.s == b.s {
        return Some((a, b));
    }
    if a.s < b.s {
        let f = 10i128.checked_pow((b.s - a.s) as u32)?;
        Some((EV { m: a.m.checked_mul(f)?, s: b.s }, b))
    } else {
        let f = 10i128.checked_pow((a.s - b.s) as u32)?;
        Some((a, EV { m: b.m.checked_mul(f)?, s: a.s }))
    }
}

struct Kernel {
    usados: u64,
    presupuesto: u64,
}

impl Kernel {
    /// Una hoja de enumeración: false = presupuesto agotado (honesto).
    fn hoja(&mut self) -> bool {
        if self.usados >= self.presupuesto {
            return false;
        }
        self.usados += 1;
        true
    }

    fn ev(&mut self, e: &DT, env: &mut Vec<i128>) -> Option<EV> {
        match e {
            DT::Lit(v) => Some(*v),
            DT::Var(i) => {
                if *i >= env.len() {
                    None
                } else {
                    Some(EV { m: env[env.len() - 1 - *i], s: 0 })
                }
            }
            DT::Neg(a) => {
                let v = self.ev(a, env)?;
                Some(EV { m: -v.m, s: v.s })
            }
            DT::Add(a, b) => {
                let (x, y) = alinea(self.ev(a, env)?, self.ev(b, env)?)?;
                Some(EV { m: x.m.checked_add(y.m)?, s: x.s })
            }
            DT::Sub(a, b) => {
                let (x, y) = alinea(self.ev(a, env)?, self.ev(b, env)?)?;
                Some(EV { m: x.m.checked_sub(y.m)?, s: x.s })
            }
            DT::Mul(a, b) => {
                let x = self.ev(a, env)?;
                let y = self.ev(b, env)?;
                Some(EV { m: x.m.checked_mul(y.m)?, s: x.s.saturating_add(y.s) })
            }
            _ => None, // un booleano no es un valor aritmético
        }
    }

    fn evb(&mut self, e: &DT, env: &mut Vec<i128>) -> Tri {
        match e {
            DT::Cmp(c, a, b) => {
                let x = match (self.ev(a, env), self.ev(b, env)) {
                    (Some(x), Some(y)) => (x, y),
                    _ => return Tri::U,
                };
                let (x, y) = match alinea(x.0, x.1) {
                    Some(p) => p,
                    None => return Tri::U,
                };
                Tri::V(match c {
                    0 => x.m == y.m,
                    1 => x.m != y.m,
                    2 => x.m < y.m,
                    3 => x.m <= y.m,
                    4 => x.m > y.m,
                    _ => x.m >= y.m,
                })
            }
            DT::And(a, b) => {
                // UNA evaluación por lado (el presupuesto se quema una vez
                // por hoja — la misma contabilidad del checker)
                let ra = self.evb(a, env);
                if let Tri::V(false) = ra {
                    return Tri::V(false);
                }
                let rb = self.evb(b, env);
                match (ra, rb) {
                    (Tri::V(true), Tri::V(true)) => Tri::V(true),
                    (Tri::V(false), _) | (_, Tri::V(false)) => Tri::V(false),
                    _ => Tri::U,
                }
            }
            DT::Or(a, b) => {
                let ra = self.evb(a, env);
                if let Tri::V(true) = ra {
                    return Tri::V(true);
                }
                let rb = self.evb(b, env);
                match (ra, rb) {
                    (Tri::V(true), _) | (_, Tri::V(true)) => Tri::V(true),
                    (Tri::V(false), Tri::V(false)) => Tri::V(false),
                    _ => Tri::U,
                }
            }
            DT::Not(a) => match self.evb(a, env) {
                Tri::V(x) => Tri::V(!x),
                Tri::U => Tri::U,
            },
            DT::All(bs, body) => self.sweep(bs, 0, body, env, true, &mut None, &[]),
            DT::Exists(bs, body) => self.sweep(bs, 0, body, env, false, &mut None, &[]),
            _ => Tri::U,
        }
    }

    /// La caminata de los binders — la MISMA semántica de cuant_walk del
    /// checker (dominios inclusivos, cotas que leen binders anteriores con
    /// desplazamiento, dominio vacío = convención matemática) pero sin
    /// PODA ni octágonos: la verdad bruta. El punto se graba solo en la
    /// RAÍZ (el primer binder que ve la decisión graba el punto ÍNTEGRO).
    #[allow(clippy::too_many_arguments)]
    fn sweep(
        &mut self,
        binders: &[Par],
        idx: usize,
        body: &DT,
        env: &mut Vec<i128>,
        is_all: bool,
        punto: &mut Option<Vec<(String, i128)>>,
        nombres: &[String],
    ) -> Tri {
        if idx == binders.len() {
            if !self.hoja() {
                return Tri::U;
            }
            return self.evb(body, env);
        }
        let bnd = |b: &DBnd, env: &Vec<i128>| -> Option<i128> {
            match b {
                DBnd::Lit(m) => Some(*m),
                DBnd::Var(i, off) => {
                    if *i >= env.len() {
                        None
                    } else {
                        env[env.len() - 1 - *i].checked_add(*off)
                    }
                }
            }
        };
        let lo = match bnd(&binders[idx].lo, env) {
            Some(v) => v,
            None => return Tri::U,
        };
        let hi = match bnd(&binders[idx].hi, env) {
            Some(v) => v,
            None => return Tri::U,
        };
        if lo > hi {
            // el dominio vacío: la convención matemática (sin evaluaciones)
            return Tri::V(is_all);
        }
        let mut hay_u = false;
        for v in lo..=hi {
            env.push(v);
            let r = self.sweep(binders, idx + 1, body, env, is_all, punto, nombres);
            env.pop();
            match r {
                Tri::V(x) => {
                    // all: el primer false refuta · exists: el primer true es testigo
                    if (!x && is_all) || (x && !is_all) {
                        if let Some(p) = punto.as_mut() {
                            if p.is_empty() {
                                // el marco MÁS PROFUNDO graba primero: env ya
                                // hizo pop del binder corriente — env[i] para
                                // los anteriores, v para el corriente (idx).
                                // El SOMBREADO legítimo (dos binders `n`) deja
                                // solo el VISIBLE: un nombre sombreado más
                                // adelante no entra en el punto.
                                for (i, n) in nombres.iter().enumerate() {
                                    if nombres[i + 1..].iter().any(|m| m == n) {
                                        continue;
                                    }
                                    let val = if i < idx { env[i] } else { v };
                                    p.push((n.clone(), val));
                                }
                            }
                        }
                        return Tri::V(x);
                    }
                }
                Tri::U => hay_u = true,
            }
        }
        if hay_u {
            Tri::U
        } else {
            // sin punto decisivo: `all` satisfecho es VERDADERO y `exists`
            // sin testigo es FALSO — el valor del cuantificador es V(is_all)
            Tri::V(is_all)
        }
    }
}

// ═══════════════════════════════════════════════════════════════════════
// LA VERIFICACIÓN — cert + módulo → dos lecturas independientes.
// ═══════════════════════════════════════════════════════════════════════

/// El resultado: `valido` = el certificado y el kernel COINCIDEN.
#[derive(Debug)]
pub struct Validacion {
    pub valido: bool,
    pub razon: String,
    pub veredicto_kernel: String,
    pub punto: Option<Vec<(String, i128)>>,
}

/// ¿Hay un cuantificador por DEBAJO de la raíz? (el testigo del certificado
/// solo cubre los binders de la raíz — anidado → comparación de punto OFF).
fn hay_anidado(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::All { body, .. } | ExprKind::Exists { body, .. } => contiene_quant(body),
        _ => false,
    }
}

fn contiene_quant(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::All { .. } | ExprKind::Exists { .. } => true,
        ExprKind::Neg(a) => contiene_quant(a),
        ExprKind::And(a, b) | ExprKind::Or(a, b) => contiene_quant(a) || contiene_quant(b),
        ExprKind::Not(a) => contiene_quant(a),
        _ => false,
    }
}

/// El pipeline completo: certificado + fuente del módulo → Validacion.
/// Err solo para fallas de infraestructura (JSON malformado, módulo que no
/// parsea); la discrepancia cert↔kernel es `Validacion { valido: false }`.
pub fn verifica(cert_txt: &str, modulo_src: &str) -> Result<Validacion, String> {
    let cert = parse_cert(cert_txt)?;
    let src = modulo_src.to_string();
    let m: Module = abada_syntax::parse_module(&src)
        .map_err(|d| format!("el módulo no parsea: {}", d.render()))?;

    let inval = |razon: String| -> Validacion {
        Validacion {
            valido: false,
            razon,
            veredicto_kernel: "(no emitido)".to_string(),
            punto: None,
        }
    };

    // 1. EL LAZO: el hash FNV del render canónico del módulo re-parseado.
    let h = fnv1a64(abada_lang::fmt::fmt_module(&m).as_bytes());
    if h != cert.modulo {
        return Ok(inval(format!(
            "el hash del módulo no coincide (certificado {} vs módulo {}): el certificado no corresponde a este archivo",
            cert.modulo, h
        )));
    }

    // 2. LA PROPIEDAD en el módulo re-parseado.
    let p = m
        .properties
        .iter()
        .find(|p| p.name == cert.propiedad)
        .ok_or_else(|| format!("el módulo no declara la propiedad `{}`", cert.propiedad))?;
    let (is_all, binders, body) = match &p.body.kind {
        ExprKind::All { binders, body } => (true, binders, body),
        ExprKind::Exists { binders, body } => (false, binders, body),
        _ => {
            return Ok(inval(
                "la propiedad no es un cuantificador acotado — el kernel no la verifica".to_string(),
            ))
        }
    };
    let clase_mod = if is_all { "all" } else { "exists" };
    if cert.clase != clase_mod {
        return Ok(inval(format!(
            "la clase del certificado (`{}`) no coincide con el módulo (`{}`)",
            cert.clase, clase_mod
        )));
    }
    if !bool_shape(body) {
        return Ok(inval(
            "el cuerpo no es una comparación (o combinación and/or/not/cuantificadores) — el kernel no lo verifica"
                .to_string(),
        ));
    }

    // 3. EL DOMINIO: las cotas del MÓDULO mandan — el certificado solo
    //    debe CONCORDAR (literal ↔ [lo,hi]; dependiente ↔ null).
    if cert.dominio.len() != binders.len() {
        return Ok(inval(format!(
            "el certificado lista {} binder(es) y el módulo {}",
            cert.dominio.len(),
            binders.len()
        )));
    }
    for (i, b) in binders.iter().enumerate() {
        let es_lit = matches!(b.lo, Bound::Lit(_)) && matches!(b.hi, Bound::Lit(_));
        match (&cert.dominio[i], es_lit) {
            (None, false) => {}
            (Some((lo, hi)), true) => {
                let (mlo, mhi) = match (&b.lo, &b.hi) {
                    (Bound::Lit(a), Bound::Lit(c)) => (*a, *c),
                    _ => unreachable!("es_lit verificado"),
                };
                if *lo != mlo || *hi != mhi {
                    return Ok(inval(format!(
                        "el dominio del certificado para el binder {} es [{}, {}] y el módulo dice [{}, {}]",
                        b.name, lo, hi, mlo, mhi
                    )));
                }
            }
            (None, true) => {
                return Ok(inval(format!(
                    "el certificado oculta el dominio del binder {} (el módulo tiene cotas literales)",
                    b.name
                )))
            }
            (Some(_), false) => {
                return Ok(inval(format!(
                    "el certificado declara el dominio del binder {} como literal (el módulo tiene cotas dependientes)",
                    b.name
                )))
            }
        }
    }

    // 4. LA CONVERSIÓN de Bruijn (falla honesta si el cuerpo se sale del
    //    alcance del kernel).
    let anidado = hay_anidado(&p.body);
    let mut st: Vec<String> = Vec::new();
    let pares = conv_binders(binders, &mut st)?;
    let cuerpo = conv(body, &mut st)?;

    // 5. LA RE-ENUMERACIÓN del kernel — presupuesto del CERTIFICADO
    //    (recortarlo cambia el veredicto del kernel → tamper visible).
    let mut k = Kernel { usados: 0, presupuesto: cert.presupuesto };
    let mut env: Vec<i128> = Vec::new();
    let mut punto_slot = if anidado { None } else { Some(Vec::new()) };
    let nombres: Vec<String> = binders.iter().map(|b| b.name.clone()).collect();
    let tri = k.sweep(&pares, 0, &cuerpo, &mut env, is_all, &mut punto_slot, &nombres);
    // sin punto decisivo (demostrado-all, agotado, exists-refutado) el
    // slot queda VACÍO — el punto ES la ausencia: None, no un vec vacío.
    let punto = match punto_slot {
        Some(p) if p.is_empty() => None,
        p => p,
    };
    // El valor del cuantificador ES el veredicto: verdadero → demostrado
    // (el `all` satisfecho o el testigo del `exists`); falso → refutado
    // (el contraejemplo del `all` o el `exists` sin testigo).
    let veredicto = match tri {
        Tri::V(x) => {
            if x {
                "demostrado"
            } else {
                "refutado"
            }
        }
        Tri::U => "agotado",
    }
    .to_string();

    // 6. LA COMPARACIÓN — dos lecturas independientes deben coincidir.
    let fmt_punto = |p: &Option<Vec<(String, i128)>>| -> String {
        match p {
            Some(pts) => {
                let parts: Vec<String> =
                    pts.iter().map(|(n, v)| format!("{} = {}", n, v)).collect();
                format!(" (punto: {})", parts.join(", "))
            }
            None => String::new(),
        }
    };
    let igual_punto = |a: &Option<Vec<(String, i128)>>, b: &Option<Vec<(String, i128)>>| -> bool {
        match (a, b) {
            (None, None) => true,
            (Some(x), Some(y)) => {
                x.len() == y.len()
                    && x.iter().zip(y.iter()).all(|((na, va), (nb, vb))| na == nb && va == vb)
            }
            _ => false,
        }
    };
    if veredicto != cert.veredicto {
        return Ok(Validacion {
            valido: false,
            razon: format!(
                "el kernel dice `{}`{} y el certificado dice `{}`",
                veredicto,
                fmt_punto(&punto),
                cert.veredicto
            ),
            veredicto_kernel: veredicto,
            punto,
        });
    }
    // La PODA del checker decide por DOMINIOS sin evaluar hojas — no
    // nombra testigo (un intervalo no elige puntos): el punto se compara
    // solo cuando el certificado vino de la ENUMERACIÓN.
    if !anidado && cert.podados_octagono == 0 && !igual_punto(&cert.testigo, &punto) {
        return Ok(Validacion {
            valido: false,
            razon: format!(
                "el punto del certificado no coincide con el del kernel{} (cert testigo: {:?})",
                fmt_punto(&punto),
                cert.testigo
            ),
            veredicto_kernel: veredicto,
            punto,
        });
    }
    Ok(Validacion {
        valido: true,
        razon: format!(
            "certificado y kernel coinciden{} — dos lecturas independientes del mismo lenguaje",
            fmt_punto(&punto)
        ),
        veredicto_kernel: veredicto,
        punto,
    })
}
