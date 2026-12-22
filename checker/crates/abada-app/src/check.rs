//! Orquestación del checker (RFC-0001 §4, bloque 2): módulo → entorno →
//! funciones → sentencias. Acumula diagnósticos y el manifiesto de
//! conversiones exactas registradas (P2/R6).

use std::collections::BTreeMap;

use abada_domain::diag::Diagnostic;
use abada_domain::interval::Interval;
use abada_domain::octagon::Octagon;
use abada_lang::ast::{BinOp, Expr, ExprKind, ForBound, FunctionDecl, Module, Stmt, StmtKind};

use abada_domain::diag::Span;

use super::assign::{self, AssignOutcome};
use super::env::Env;
use super::infer::{declared_interval, sig_val, FnCtx, Local, Sig, ValSig};

/// Obligación de prueba registrada por `assume(...)` (R7, manifiesto M3).
#[derive(Clone, Debug)]
pub struct AssumeRec {
    pub func: String,
    pub detail: String,
    pub span: Span,
    /// "cond" (assume(cond) como sentencia) o "rango" (assume(valor)).
    pub kind: &'static str,
}

/// M34 — verdict of an `ensures` discharge by exact intervals.
pub enum EnsuresVeredicto {
    /// La comparación se cumple para TODO el intervalo enlazado.
    Proven,
    /// El solver no pudo demostrarla: en la firma queda como obligación
    /// visible del manifiesto; en un call site es E0209 con contraejemplo.
    NotProven,
}

/// M34 — de dónde salen los intervalos enlazados a los params de la
/// propiedad. Los args de la CLÁUSULA (`ensures p(base)`) son expresiones
/// del ESPACIO DEL CALLEE: solo tienen sentido en su firma. En un call
/// site la propiedad se instancia POSICIONALMENTE con los intervalos
/// reales de los argumentos de la llamada.
pub enum EnsuresModo {
    /// Los args de la cláusula se infieren en el ctx actual (firma del callee).
    Signature,
    /// Enlace posicional: (intervalo, escala) por cada param de la propiedad.
    /// M49: el 2º elemento es el intervalo REAL del RETORNO del callee —
    /// la ligadura de `resultado` en la descarga (postcondición).
    /// RFC-0005 fase 4: el 3º son las expresiones de la LLAMADA (espacio
    /// del llamador) — los formales se anotan contra el estado vivo del
    /// llamador y `prove_cmp` consulta SU DBM (el par cruza la frontera).
    CallSite(Vec<(Interval, u8)>, Option<(Interval, u8)>, Vec<Expr>),
}

/// Resultado de verificar un módulo.
pub struct CheckOutcome {
    pub ok: bool,
    pub diags: Vec<Diagnostic>,
    /// Manifiesto de compilación: 'round/'div registrados, widening exacto,
    /// checked auto-descargados, saturate advertidos (P2/R6/R7).
    pub notes: Vec<String>,
    /// Obligaciones de prueba `assume(...)` pendientes de descarga (M3).
    pub assumes: Vec<AssumeRec>,
    /// FIX rc.2 (grieta A): obligaciones `ensures` NO demostrables en la
    /// firma y que NINGÚN call site del módulo descargó — (fn_callee, prop).
    /// El veredicto del audit JAMÁS puede ser CONFIANZA COMPLETA con alguna:
    /// los call sites externos (el módulo es `export`) heredan la obligación
    /// sin nada que la respalde — el contrato puede ser falso y nadie lo
    /// habría visto (revisión externa 2026-12, repro fallo_A).
    pub undischarged_call_obligations: Vec<(String, String)>,
    /// RFC-0006 fase B — los certificados canónicos del modo `--refuta`
    /// (una línea JSON por propiedad cuantificada; el orden de los campos
    /// ES el contrato del RFC-0006 §4). El kernel de Bruijn los verifica.
    pub certs: Vec<String>,
}

// ═══ RFC-0005 fase 2 — EL DOMINIO OCTAGONAL EN EL CHECKER ═══════════════

/// Presupuesto de participación: una variable entra al octágono solo si
/// sus cotas escaladas caben holgadamente en i128 (el cierre suma cotas
/// a lo largo de cadenas — el margen evita el desborde en el punto fijo).
const OCT_CAP: i128 = 1 << 100;
/// El techo de variables por scope (matriz ≤ 64×64 — insignificante).
const OCT_MAX_VARS: usize = 32;
/// RFC-0006 fase A — el presupuesto de evaluaciones por función de los
/// cuantificadores acotados (la familia honesta del `while` de M15):
/// agotarlo es E0904 — la frontera declarada, jamás un silencio.
pub const QUANT_BUDGET: i64 = 100_000;

fn oct_p10(k: u8) -> i128 {
    10i128.pow(k as u32)
}

/// Convierte una cota cruda a escala `sv` a la unidad global `S` (con el
/// presupuesto: una cota que no cabe SACA a la variable del octágono).
fn oct_scaled(v: i128, sv: u8, s: u8) -> Option<i128> {
    if sv > s {
        return None;
    }
    v.checked_mul(oct_p10(s - sv)).filter(|x| x.abs() <= OCT_CAP)
}

/// Los nombres por índice (para re-indexar deterministamente).
fn oct_inv_names(m: &BTreeMap<String, (usize, u8, i128, i128)>, n: usize) -> Vec<String> {
    let mut v = vec![String::new(); n];
    for (name, &(idx, _, _, _)) in m {
        if idx < n {
            v[idx] = name.clone();
        }
    }
    v
}

/// El estado relacional de un replay del cuerpo: la matriz DBM + el
/// registro (nombre → índice, escala propia, cotas crudas) + la escala
/// global S (la unidad de la matriz es 10^−S) + la profundidad de bucle
/// (dentro de un bucle toda transferencia exacta se degrada a
/// proyección — la iteración multiplica el efecto de `x := x + c`).
#[derive(Clone)]
pub struct OctState {
    pub oct: Octagon,
    pub map: BTreeMap<String, (usize, u8, i128, i128)>,
    pub scale: u8,
    pub depth: u32,
}

/// El resultado del replay: el estado final del cuerpo + los locals con
/// sus intervalos finales. Los args de cláusula que refieren un LOCAL
/// del cuerpo (`ensures pos(y)` con `let y = x;` — hoy E9990) se
/// enlazan de aquí; las consultas del par salen de la DBM.
pub struct OctReplay {
    pub state: OctState,
    pub locals: BTreeMap<String, Local>,
}

/// Un lado de una comparación clasificado para el octágono (RFC-0005):
/// constante, una forma unitaria `±v + shift`, o la suma de dos formas
/// (`v − w = 0` — el par entra por UNA celda de la DBM, exacto).
#[derive(Clone, Copy, Debug)]
enum OctSide {
    Const(i128),
    One { idx: usize, neg: bool, shift: i128 },
    Two { a: (usize, bool), b: (usize, bool), shift: i128 },
}

/// El constante EXACTO `m · 10^−ls` llevado a la escala `s` — exige
/// división exacta si el literal es más fino (si no, no participa).
pub(crate) fn oct_const_scaled(m: i128, ls: u8, s: u8) -> Option<i128> {
    if ls <= s {
        m.checked_mul(oct_p10(s - ls))
    } else {
        let q = oct_p10(ls - s);
        if m.rem_euclid(q) == 0 {
            Some(m.div_euclid(q))
        } else {
            None
        }
    }
}

/// Los límites de UNA forma unitaria `(L, U)` — las celdas del par
/// consigo misma codifican `2x`, la proyección exacta es `/2` (euclídea).
pub(crate) fn oct_half(st: &OctState, f: usize) -> (Option<i128>, Option<i128>) {
    let i = f / 2;
    let (up_cell, lo_cell) = if f % 2 == 0 {
        (st.oct.form_upper(2 * i, 2 * i + 1), st.oct.form_upper(2 * i + 1, 2 * i))
    } else {
        (st.oct.form_upper(2 * i + 1, 2 * i), st.oct.form_upper(2 * i, 2 * i + 1))
    };
    (lo_cell.map(|v| -v.div_euclid(2)), up_cell.map(|v| v.div_euclid(2)))
}

/// Los límites `(L, U)` de un lado COMO expresión (con su desplazamiento).
fn oct_side_bound(st: &OctState, o: OctSide) -> (Option<i128>, Option<i128>) {
    let add = |v: Option<i128>, c: i128| v.and_then(|x| x.checked_add(c));
    match o {
        OctSide::Const(c) => (Some(c), Some(c)),
        OctSide::One { idx, neg, shift } => {
            let f = 2 * idx + (neg as usize);
            let (l, u) = oct_half(st, f);
            (add(l, shift), add(u, shift))
        }
        OctSide::Two { a, b, shift } => {
            // S = f_a + f_b: la cota superior es d[f_a][f̄_b] (f_a − f̄_b =
            // f_a + f_b) y la INFERIOR es −d[f̄_a][f_b] (−S = f̄_a − f_b).
            // La variante ingenua −d[f_b][f̄_a] equivale a −U (el espejo la
            // reduce a la MISMA celda de la suma) — una "cota inferior"
            // que con U < 0 falso-acepta `a − b > 0`: UNSOUND.
            let fa = 2 * a.0 + (a.1 as usize);
            let fb = 2 * b.0 + (b.1 as usize);
            let fbbar = 2 * b.0 + (!b.1 as usize);
            let fabbar = 2 * a.0 + (!a.1 as usize);
            let u = st.oct.form_upper(fa, fbbar).and_then(|v| v.checked_add(shift));
            let l = st
                .oct
                .form_upper(fabbar, fb)
                .and_then(|v| v.checked_mul(-1))
                .and_then(|v| v.checked_add(shift));
            (l, u)
        }
    }
}

impl OctState {
    pub fn new() -> Self {
        OctState { oct: Octagon::empty(), map: BTreeMap::new(), scale: 0, depth: 0 }
    }

    /// Registra `name` con cotas crudas `[lo, hi]` a escala `sv` y
    /// devuelve su índice (None = no participa: techo o presupuesto).
    /// Una escala mayor RECONSTRUYE el estado desde las cotas crudas
    /// (la unidad global cambia — las relaciones se sueltan: sound).
    pub fn ensure_var(&mut self, name: &str, lo: i128, hi: i128, sv: u8) -> Option<usize> {
        if sv > self.scale {
            let mut nuevo = OctState::new();
            nuevo.scale = sv;
            nuevo.depth = self.depth;
            let names = oct_inv_names(&self.map, self.oct.vars());
            for k in 0..self.oct.vars() {
                if let Some(&(_, osv, ol, oh)) = self.map.get(&names[k]) {
                    nuevo.add_scaled(&names[k], ol, oh, osv);
                }
            }
            self.oct = nuevo.oct;
            self.map = nuevo.map;
            self.scale = sv;
        }
        if let Some(&(idx, osv, _, _)) = self.map.get(name) {
            self.map.insert(name.to_string(), (idx, osv, lo, hi));
            let l = oct_scaled(lo, osv, self.scale)?;
            let h = oct_scaled(hi, osv, self.scale)?;
            self.oct.bound_var(idx, Some(l), Some(h));
            return Some(idx);
        }
        if self.map.len() >= OCT_MAX_VARS {
            return None;
        }
        self.add_scaled(name, lo, hi, sv)
    }

    fn add_scaled(&mut self, name: &str, lo: i128, hi: i128, sv: u8) -> Option<usize> {
        let l = oct_scaled(lo, sv, self.scale)?;
        let h = oct_scaled(hi, sv, self.scale)?;
        let idx = self.oct.vars();
        self.oct.add_var(Some(l), Some(h));
        self.map.insert(name.to_string(), (idx, sv, lo, hi));
        Some(idx)
    }

    /// El estado re-escalado a la unidad `s` (si ya está, clon).
    fn rescaled(&self, s: u8) -> OctState {
        if self.scale == s {
            return self.clone();
        }
        let mut out = OctState::new();
        out.scale = s;
        out.depth = self.depth;
        let names = oct_inv_names(&self.map, self.oct.vars());
        for k in 0..self.oct.vars() {
            if let Some(&(_, sv, lo, hi)) = self.map.get(&names[k]) {
                out.add_scaled(&names[k], lo, hi, sv);
            }
        }
        out
    }

    /// La unión de DOS estados (las ramas del `if` — la caminata lineal
    /// sería la INTERSECCIÓN de estados: unsound). Escala común (la
    /// mayor — re-escala quien quede corto), re-indexado al orden común
    /// y `join` componente a componente.
    pub fn join_states(a: &OctState, b: &OctState) -> OctState {
        let s = a.scale.max(b.scale);
        let ra = a.rescaled(s);
        let rb = b.rescaled(s);
        let mut order: Vec<String> = oct_inv_names(&ra.map, ra.oct.vars());
        for n in oct_inv_names(&rb.map, rb.oct.vars()) {
            if !order.contains(&n) {
                order.push(n);
            }
        }
        let n = order.len();
        let remap_of = |m: &BTreeMap<String, (usize, u8, i128, i128)>, vars: usize| -> Vec<Option<usize>> {
            let inv = oct_inv_names(m, vars);
            (0..vars).map(|k| order.iter().position(|nm| nm == &inv[k])).collect()
        };
        let oa = ra.oct.remap(&remap_of(&ra.map, ra.oct.vars()), n);
        let ob = rb.oct.remap(&remap_of(&rb.map, rb.oct.vars()), n);
        let joined = oa.join(&ob);
        let mut out =
            OctState { oct: joined, map: BTreeMap::new(), scale: s, depth: a.depth.max(b.depth) };
        for (k, name) in order.iter().enumerate() {
            if let Some(&(_, sv, lo, hi)) = ra.map.get(name).or_else(|| rb.map.get(name)) {
                out.map.insert(name.clone(), (k, sv, lo, hi));
            }
        }
        out
    }
}

/// RFC-0006 fase B — el modo `--refuta`: presupuesto del barrido y
/// emisión de certificados canónicos por propiedad cuantificada.
pub struct Refuta {
    pub presupuesto: u64,
}

/// Punto de entrada: verifica un módulo completo (sin `--prove`).
pub fn check_module(m: &Module) -> CheckOutcome {
    check_module_prove(m, false)
}

/// Verifica con el flag `--prove`: descarga por intervalos las obligaciones
/// `assume` demostrables (RFC-0002 §4.4, M4).
pub fn check_module_prove(m: &Module, prove: bool) -> CheckOutcome {
    let env = match Env::build(m) {
        Ok(e) => e,
        Err(d) => return CheckOutcome { ok: false, diags: vec![d], notes: Vec::new(), assumes: Vec::new(), undischarged_call_obligations: Vec::new(), certs: Vec::new() },
    };
    check_with_env(m, env, prove, None)
}

/// M6 — verifica el módulo principal con las firmas EXPORTADAS de los
/// módulos importados inyectadas en su entorno (comparación estructural).
pub fn check_project(main: &Module, deps: &[&Module], prove: bool) -> CheckOutcome {
    check_project_opts(main, deps, prove, None)
}

/// RFC-0006 fase B — el proyecto con el modo `--refuta`: cada propiedad
/// cuantificada del módulo emite su certificado canónico (la refutación
/// es una RESPUESTA del barrido, no un error del módulo).
pub fn check_project_opts(
    main: &Module,
    deps: &[&Module],
    prove: bool,
    refuta: Option<Refuta>,
) -> CheckOutcome {
    let mut env = match Env::build(main) {
        Ok(e) => e,
        Err(d) => return CheckOutcome { ok: false, diags: vec![d], notes: Vec::new(), assumes: Vec::new(), undischarged_call_obligations: Vec::new(), certs: Vec::new() },
    };
    for dep in deps {
        match Env::build(dep) {
            Ok(e) => crate::env::inject_external(&mut env, &e),
            Err(d) => return CheckOutcome { ok: false, diags: vec![d], notes: Vec::new(), assumes: Vec::new(), undischarged_call_obligations: Vec::new(), certs: Vec::new() },
        }
    }
    check_with_env(main, env, prove, refuta.as_ref())
}

/// M6 — entorno del proyecto para la BAJADA del módulo principal: firmas
/// exportadas de las dependencias inyectadas (el lower de `Call` resuelve
/// contra este env).
pub fn project_env(main: &Module, deps: &[&Module]) -> Result<Env, Diagnostic> {
    let mut env = Env::build(main)?;
    for dep in deps {
        let e = Env::build(dep)?;
        crate::env::inject_external(&mut env, &e);
    }
    Ok(env)
}

fn check_with_env(m: &Module, env: Env, prove: bool, refuta: Option<&Refuta>) -> CheckOutcome {
    let mut diags = Vec::new();
    let mut notes = Vec::new();
    let mut assumes = Vec::new();
    // FIX rc.2 (grieta A): quién DEBE descargar (obligación no demostrable
    // en la firma) y quién DESCARGÓ (call site real que la probó con los
    // intervalos actuales) — la reconciliación decide la honestidad del
    // veredicto del audit: obligación sin NINGÚN descargador = contrato
    // en el aire.
    let mut signature_obligations: Vec<(String, String)> = Vec::new();
    let mut call_site_discharges: Vec<(String, String)> = Vec::new();
    for f in &m.functions {
        if let Err(d) = check_function(&env, f, &mut notes, &mut assumes, &mut signature_obligations, &mut call_site_discharges, prove) {
            diags.push(d);
        }
    }
    let mut undischarged_call_obligations: Vec<(String, String)> = Vec::new();
    for (f, p) in &signature_obligations {
        if !call_site_discharges.contains(&(f.clone(), p.clone())) {
            undischarged_call_obligations.push((f.clone(), p.clone()));
        }
    }
    // RFC-0006 fase B — el barrido del conjeturador: cada propiedad
    // cuantificada emite su certificado (DESPUÉS del check normal — el
    // módulo ya está tipado y el barrido es aditivo).
    let mut certs = Vec::new();
    if let Some(r) = refuta {
        certs = refuta_props(m, &env, prove, r.presupuesto, &mut notes);
    }
    CheckOutcome { ok: diags.is_empty(), diags, notes, assumes, undischarged_call_obligations, certs }
}

// ═══ RFC-0006 fase B — el modo --refuta: el barrido del conjeturador ═══

/// El FNV-1a 64 del lazo certificado ↔ módulo (duplicado en el kernel a
/// propósito: la independencia del verificador es el punto del RFC — el
/// kernel NO puede depender de este crate para verificarlo).
fn fnv1a64(bytes: &[u8]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in bytes {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0000_0100_0000_01b3);
    }
    h
}

fn json_escape(s: &str) -> String {
    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            _ => out.push(c),
        }
    }
    out
}

/// ¿Hay un cuantificador por DEBAJO de la raíz? (el testigo del certificado
/// solo cubre los binders de la raíz — anidado → testigo null.)
fn contiene_quant_body(e: &Expr) -> bool {
    match &e.kind {
        ExprKind::All { .. } | ExprKind::Exists { .. } => true,
        ExprKind::Neg(a) => contiene_quant_body(a),
        ExprKind::And(a, b) | ExprKind::Or(a, b) => contiene_quant_body(a) || contiene_quant_body(b),
        ExprKind::Not(a) => contiene_quant_body(a),
        _ => false,
    }
}

/// El barrido `--refuta`: cada propiedad cuantificada del módulo se
/// evalúa DIRECTAMENTE (sin `ensures` que la instancien) y emite su
/// certificado canónico (RFC-0006 §4). La refutación aquí es una
/// RESPUESTA del barrido, no un error del módulo — el certificado la
/// lleva, y el kernel de Bruijn la verifica con SU propio evaluador.
fn refuta_props(
    m: &Module,
    env: &Env,
    prove: bool,
    presupuesto: u64,
    notas: &mut Vec<String>,
) -> Vec<String> {
    let mut certs = Vec::new();
    let hash = fnv1a64(abada_lang::fmt::fmt_module(m).as_bytes());
    for p in env.properties.values() {
        let (is_all, binders, anidado) = match &p.body.kind {
            ExprKind::All { binders, body } => (true, binders, contiene_quant_body(body)),
            ExprKind::Exists { binders, body } => (false, binders, contiene_quant_body(body)),
            _ => continue, // sin cuantificador acotado: la descarga normal la decide
        };
        // El FnCtx del barrido: los formales de la propiedad enlazados a
        // sus intervalos declarados; sin octágono (el refutador es bruto).
        let mut dummy_assumes = Vec::new();
        let mut dummy_discharges = Vec::new();
        let mut ctx = FnCtx {
            env,
            fn_name: format!("refuta:{}", p.name),
            ret: crate::env::ResolvedType::Dec(crate::env::DecimalInfo {
                ty: abada_domain::decimal::DecimalType { digits: 38, scale: 0, unit: Default::default() },
                range: None,
            }),
            locals: BTreeMap::new(),
            dim_bounds: BTreeMap::new(),
            loop_counts: Vec::new(),
            in_checked: false,
            local_buf: BTreeMap::new(),
            notes: notas,
            assumes: &mut dummy_assumes,
            call_site_discharges: &mut dummy_discharges,
            prove,
            oct: None,
            oct_replay: None,
            oct_formals: BTreeMap::new(),
            quant_budget: presupuesto as i64,
            quant_pts: None,
        };
        for (pn, pt) in &p.params {
            ctx.locals.insert(pn.clone(), Local::Typed(pt.clone(), false, initial_interval(pt)));
        }
        let antes = ctx.quant_budget;
        let veredicto;
        let mut testigo: Option<Vec<(String, i128)>> = None;
        let mut detalle = String::new();
        match ctx.prove_bool(&p.body) {
            Ok(Some(true)) => {
                veredicto = "demostrado".to_string();
                if !is_all && !anidado {
                    testigo = ctx.quant_pts.clone();
                }
            }
            Ok(Some(false)) => {
                veredicto = "refutado".to_string();
                if is_all && !anidado {
                    testigo = ctx.quant_pts.clone();
                }
            }
            Ok(None) => {
                veredicto = "agotado".to_string();
                detalle = " — hoja no decidida, el barrido no alcanza veredicto".to_string();
            }
            Err(d) => {
                veredicto = "agotado".to_string();
                detalle = format!(" — {}", d.detail);
            }
        }
        let evaluados = (antes - ctx.quant_budget).max(0) as u64;
        // La PODA (cotas literales, dominio completo decidido en bloque)
        // se reconoce por CERO evaluaciones con veredicto decidido: el
        // octágono/intervalos decidieron TODO el dominio sin hojas.
        let mut podados: u64 = 0;
        if evaluados == 0 && veredicto != "agotado" {
            let mut prod: u64 = 1;
            let mut todo_lit = !binders.is_empty();
            for b in binders {
                match (&b.lo, &b.hi) {
                    (abada_lang::ast::Bound::Lit(lo), abada_lang::ast::Bound::Lit(hi)) if lo <= hi => {
                        prod = prod.saturating_mul((*hi - *lo + 1).max(0) as u64);
                    }
                    (abada_lang::ast::Bound::Lit(_), abada_lang::ast::Bound::Lit(_)) => {
                        // dominio vacío de un binder: producto 0
                        prod = 0;
                    }
                    _ => todo_lit = false,
                }
            }
            if todo_lit {
                podados = prod;
            }
        }
        // El JSON canónico — el ORDEN de los campos ES el contrato (§4).
        let mut dom_txt: Vec<String> = Vec::new();
        for b in binders {
            match (&b.lo, &b.hi) {
                (abada_lang::ast::Bound::Lit(lo), abada_lang::ast::Bound::Lit(hi)) => {
                    dom_txt.push(format!("[{},{}]", lo, hi));
                }
                _ => dom_txt.push("null".to_string()),
            }
        }
        // El sombreado legítimo de binders (all n in 1..3, n in 4..6) deja
        // la asignación con el nombre REPETIDO — el testigo del certificado
        // es el punto de los binders VISIBLES: la última ocurrencia gana.
        let testigo: Option<Vec<(String, i128)>> = testigo.map(|pts| {
            let mut v: Vec<(String, i128)> = Vec::new();
            for (n, val) in pts {
                if let Some(slot) = v.iter_mut().find(|(m, _)| *m == n) {
                    slot.1 = val;
                } else {
                    v.push((n, val));
                }
            }
            v
        });
        let testigo_txt = match &testigo {
            Some(pts) => {
                let parts: Vec<String> =
                    pts.iter().map(|(n, v)| format!("\"{}\":{}", json_escape(n), v)).collect();
                format!("{{{}}}", parts.join(","))
            }
            None => "null".to_string(),
        };
        let clase = if is_all { "all" } else { "exists" };
        let cert = format!(
            "{{ \"modulo\": {}, \"propiedad\": \"{}\", \"clase\": \"{}\", \"dominio\": [{}], \"veredicto\": \"{}\", \"testigo\": {}, \"podados_octagono\": {}, \"evaluados\": {}, \"presupuesto\": {} }}",
            hash,
            json_escape(&p.name),
            clase,
            dom_txt.join(","),
            veredicto,
            testigo_txt,
            podados,
            evaluados,
            presupuesto
        );
        notas.push(format!(
            "--refuta property {} ({}): {}{}",
            p.name,
            clase,
            veredicto.to_uppercase(),
            detalle
        ));
        certs.push(cert);
    }
    certs
}

fn check_function(
    env: &Env,
    f: &FunctionDecl,
    notes: &mut Vec<String>,
    assumes: &mut Vec<AssumeRec>,
    signature_obligations: &mut Vec<(String, String)>,
    call_site_discharges: &mut Vec<(String, String)>,
    prove: bool,
) -> Result<(), Diagnostic> {
    let info = env
        .fns
        .get(&f.name)
        .ok_or_else(|| Diagnostic::new(abada_domain::diag::DiagCode::E9990, "firma ausente"))?;
    // RFC-0005 fase 2: el replay relacional del cuerpo — la descarga en
    // FIRMA consulta las relaciones (y = x, i = n − 1) sin cambiar el
    // orden de la descarga ni la vista del llamador.
    let oct_replay =
        if info.ensures.is_empty() { None } else { build_oct_replay(env, f, info) };
    let mut ctx = FnCtx {
        env,
        fn_name: f.name.clone(),
        ret: info.ret.clone(),
        locals: BTreeMap::new(),
        dim_bounds: f
            .generics
            .iter()
            .filter_map(|g| g.bound.map(|b| (g.name.clone(), b)))
            .collect(),
        loop_counts: Vec::new(),
        in_checked: false,
        local_buf: std::collections::BTreeMap::new(),
        notes,
        assumes,
        call_site_discharges,
        prove,
        oct: None,
        oct_replay,
        oct_formals: BTreeMap::new(),
        quant_budget: QUANT_BUDGET,
        quant_pts: None,
    };
    for (pn, pt) in &info.params {
        let iv = initial_interval(pt);
        ctx.locals.insert(pn.clone(), Local::Typed(pt.clone(), false, iv));
    }
    // M34 — descarga en la FIRMA: los intervalos DECLARADOS (`where`) son
    // los enlazados; lo que aquí no se demuestra queda como obligación
    // visible en el manifiesto y se descarga en cada call site (E0209).
    for item in &info.ensures {
        let mut contra = String::new();
        match ctx.discharge_ensures(item, EnsuresModo::Signature, &mut contra)? {
            EnsuresVeredicto::Proven => ctx.notes.push(format!(
                "{} > property {} DEMOSTRADA en la firma (intervalos exactos)",
                ctx.ctx("ensures"),
                item.prop
            )),
            EnsuresVeredicto::NotProven => {
                // FIX rc.2 (grieta A): la obligación queda REGISTRADA — al
                // final se contrasta contra las descargas de call site.
                signature_obligations.push((f.name.clone(), item.prop.clone()));
                ctx.notes.push(format!(
                    "{} > property {} NO demostrable en la firma: obligación que se descarga en cada call site",
                    ctx.ctx("ensures"),
                    item.prop
                ))
            }
        }
    }
    // RFC-0005: el cuerpo camina SIN consultas de propiedad (el replay
    // ya hizo su trabajo) — pero CON el estado vivo: fase 3, el TIPADO
    // (infer_bin) refina los pares shallow desde la DBM.
    ctx.oct_replay = None;
    let mut oct_live = OctState::new();
    for (pn, pt) in &info.params {
        if let crate::env::ResolvedType::Dec(di) = pt {
            let iv = declared_interval(pt);
            oct_live.ensure_var(pn, iv.lo, iv.hi, di.ty.scale);
        }
    }
    ctx.oct = Some(oct_live);
    for stmt in &f.body {
        ctx.exec_stmt(stmt)?;
    }
    Ok(())
}

/// RFC-0005 fase 2 — el replay relacional: camina el cuerpo sobre un
/// contexto desechable (notas/obligaciones al scratch — el manifiesto
/// real queda intacto) manteniendo el octágono. Un cuerpo que ERRA
/// detiene el replay con el prefijo conservador (el módulo fallará
/// igual en la caminata real).
fn build_oct_replay(env: &Env, f: &FunctionDecl, info: &crate::env::FnInfo) -> Option<OctReplay> {
    let mut scratch_notes = Vec::new();
    let mut scratch_assumes = Vec::new();
    let mut scratch_discharges = Vec::new();
    let mut locals = BTreeMap::new();
    let mut st = OctState::new();
    for (pn, pt) in &info.params {
        let iv = declared_interval(pt);
        locals.insert(pn.clone(), Local::Typed(pt.clone(), false, iv));
        if let crate::env::ResolvedType::Dec(di) = pt {
            st.ensure_var(pn, iv.lo, iv.hi, di.ty.scale);
        }
    }
    let mut ctx = FnCtx {
        env,
        fn_name: f.name.clone(),
        ret: info.ret.clone(),
        locals,
        dim_bounds: f
            .generics
            .iter()
            .filter_map(|g| g.bound.map(|b| (g.name.clone(), b)))
            .collect(),
        loop_counts: Vec::new(),
        in_checked: false,
        local_buf: std::collections::BTreeMap::new(),
        notes: &mut scratch_notes,
        assumes: &mut scratch_assumes,
        call_site_discharges: &mut scratch_discharges,
        prove: false,
        oct: Some(st),
        oct_replay: None,
        oct_formals: BTreeMap::new(),
        quant_budget: QUANT_BUDGET,
        quant_pts: None,
    };
    for stmt in &f.body {
        if ctx.exec_stmt(stmt).is_err() {
            break;
        }
    }
    Some(OctReplay { state: ctx.oct.take()?, locals: ctx.locals })
}

fn initial_interval(t: &crate::env::ResolvedType) -> Interval {
    declared_interval(t)
}

impl<'a> FnCtx<'a> {
    /// Ejecuta una sentencia adjuntando su span a todo diagnóstico que no
    /// tenga ya uno del parser (M1).
    fn exec_stmt(&mut self, s: &Stmt) -> Result<(), Diagnostic> {
        self.exec_stmt_kind(&s.kind).map_err(|d| d.with_span_if_none(s.span))
    }

    fn exec_stmt_kind(&mut self, s: &StmtKind) -> Result<(), Diagnostic> {
        match s {
            StmtKind::Let { name, ann, init } => {
                let sig = self.infer(init).map_err(|d| d.with_context(self.ctx(name)))?;
                match ann {
                    None => {
                        // RFC-0005: el estado relacional observa la
                        // asignación (la forma afín entra EXACTA; el
                        // resto, por proyección del intervalo vigente)
                        // — ANTES de mover el sig al local.
                        if let crate::infer::Sig::Val(v) = &sig {
                            if v.dims.is_none() {
                                let iv = v.num.interval;
                                let sc = v.num.scale;
                                self.oct_observe(name, init, iv, sc);
                            }
                        }
                        self.locals.insert(name.clone(), Local::Inferred(sig));
                    }
                    Some(te) => {
                        let rt = self
                            .env
                            .resolve_type(te)
                            .map_err(|d| d.with_context(self.ctx(name)))?;
                        if let crate::infer::Sig::FVal(fx) = &sig {
                            assign::assignable_fval(fx, &rt, &mut BTreeMap::new())
                                .map_err(|d| d.with_context(self.ctx(name)))?;
                        } else if matches!(sig, crate::infer::Sig::Str(_)) {
                            // M12 (O-5): `let x : CStr = "…";` — solo literal.
                            assign::assignable_str(&rt).map_err(|d| d.with_context(self.ctx(name)))?;
                        } else if matches!(sig, crate::infer::Sig::Char) {
                            // M50: `let c : Char = …;` — el byte solo asigna a Char.
                            if !matches!(&rt, crate::env::ResolvedType::Char) {
                                return Err(Diagnostic::new(
                                    abada_domain::diag::DiagCode::E0301,
                                    "el byte (Char) solo asigna a Char (codigo() es el puente numérico)",
                                )
                                .with_context(self.ctx(name)));
                            }
                        } else if let crate::infer::Sig::Iv(ia) = &sig {
                            // M47: `let r : intervalo[u] = …;` — la unidad es
                            // CONTRATO (con adopción flex del literal desnudo).
                            match &rt {
                                crate::env::ResolvedType::Iv { unit } => {
                                    let want = unit.clone().unwrap_or_else(
                                        abada_domain::units::UnitVector::dimensionless,
                                    );
                                    if !ia.flex && ia.unit != want {
                                        return Err(Diagnostic::new(
                                            abada_domain::diag::DiagCode::E0301,
                                            format!(
                                                "la unidad del intervalo {} no satisface el contrato {}",
                                                ia.unit,
                                                match unit {
                                                    None => "adimensional".to_string(),
                                                    Some(u) => format!("[{}]", u),
                                                }
                                            ),
                                        )
                                        .with_context(self.ctx(name)));
                                    }
                                }
                                _ => {
                                    return Err(Diagnostic::new(
                                        abada_domain::diag::DiagCode::E9990,
                                        "el valor es un intervalo pero la anotación no es `intervalo`",
                                    )
                                    .with_context(self.ctx(name)));
                                }
                            }
                        } else {
                            let v = sig_val(&sig);
                            assign::assert_annotation(&v, &rt)
                                .map_err(|d| d.with_context(self.ctx(name)))?;
                        }
                        let iv = declared_interval(&rt);
                        let sc = match &rt {
                            crate::env::ResolvedType::Dec(di) => Some(di.ty.scale),
                            _ => None,
                        };
                        self.locals.insert(name.clone(), Local::Typed(rt, false, iv));
                        if let Some(sc) = sc {
                            self.oct_observe(name, init, iv, sc);
                        }
                    }
                }
                Ok(())
            }

            StmtKind::Var { name, ty, init } => {
                let rt = self.env.resolve_type(ty).map_err(|d| d.with_context(self.ctx(name)))?;
                let sig = self.infer(init).map_err(|d| d.with_context(self.ctx(name)))?;
                if let crate::infer::Sig::FVal(fx) = &sig {
                    assign::assignable_fval(fx, &rt, &mut BTreeMap::new())
                        .map_err(|d| d.with_context(self.ctx(name)))?;
                    self.locals.insert(name.clone(), Local::Typed(rt, true, Interval::zero()));
                    return Ok(());
                }
                if matches!(sig, crate::infer::Sig::Str(_)) {
                    assign::assignable_str(&rt).map_err(|d| d.with_context(self.ctx(name)))?;
                    self.locals.insert(name.clone(), Local::Typed(rt, true, Interval::zero()));
                    return Ok(());
                }
                if matches!(sig, crate::infer::Sig::Char) {
                    // M50: `var c : Char = …;` — el byte solo asigna a Char.
                    if !matches!(&rt, crate::env::ResolvedType::Char) {
                        return Err(Diagnostic::new(
                            abada_domain::diag::DiagCode::E0301,
                            "el byte (Char) solo asigna a Char (codigo() es el puente numérico)",
                        )
                        .with_context(self.ctx(name)));
                    }
                    self.locals.insert(name.clone(), Local::Typed(rt, true, Interval::zero()));
                    return Ok(());
                }
                let v = sig_val(&sig);
                match assign::assignable_val(&v, &rt, wrap_of(init)).map_err(|d| d.with_context(self.ctx(name)))? {
                    AssignOutcome::AutoDescargada => {
                        self.notes.push(format!("{} > {} auto-descargado: el intervalo ya cabía", self.ctx(name), wrap_name(wrap_of(init))));
                    }
                    AssignOutcome::Direct if wrap_of(init) == assign::Wrap::Assume => {
                        self.assumes.push(AssumeRec {
                            func: self.fn_name.clone(),
                            detail: init.show(),
                            span: init.span,
                            kind: "rango",
                        });
                        self.notes.push(format!(
                            "{} > assume registrado como obligación de prueba en el manifiesto (R7)",
                            self.ctx(name)
                        ));
                    }
                    _ => {}
                }
                // Intervalo propagado: intersección( init, rango declarado ).
                // M16: semántica de VALOR — la bajada COPIA las matrices
                // Exact completas (Ins::CopyMat), así que todo `var` matriz
                // Exact es buffer LOCAL sin importar el init. Las flotantes
                // conservan la regla M15 (solo literal de matriz).
                let elem_exact = match &rt {
                    crate::env::ResolvedType::Mat { elem, .. } => {
                        matches!(**elem, crate::env::ResolvedType::Dec(_))
                    }
                    _ => false,
                };
                self.local_buf.insert(
                    name.clone(),
                    elem_exact || matches!(&init.kind, abada_lang::ast::ExprKind::MatrixLit(_)),
                );
                let propagated = v.num.interval.intersect(declared_interval(&rt));
                let sc = match &rt {
                    crate::env::ResolvedType::Dec(di) => Some(di.ty.scale),
                    _ => None,
                };
                self.locals.insert(name.clone(), Local::Typed(rt, true, propagated));
                if let Some(sc) = sc {
                    self.oct_observe(name, init, propagated, sc);
                }
                Ok(())
            }

            StmtKind::Assign { name, expr } => {
                let (mutable, rt, old_prop) = match self.locals.get(name) {
                    Some(Local::Typed(t, m, p)) => (*m, t.clone(), *p),
                    Some(Local::Inferred(_)) => {
                        return Err(Diagnostic::new(
                            abada_domain::diag::DiagCode::E9990,
                            "asignación sobre `let`: solo `var` es asignable (P6)",
                        )
                        .with_context(self.ctx(name)))
                    }
                    Some(Local::LoopVar { .. }) => {
                        return Err(Diagnostic::new(
                            abada_domain::diag::DiagCode::E9990,
                            "la variable de bucle no es asignable",
                        )
                        .with_context(self.ctx(name)))
                    }
                    None => {
                        return Err(Diagnostic::new(
                            abada_domain::diag::DiagCode::E9990,
                            format!("asignación a identificador desconocido: {}", name),
                        )
                        .with_context(self.ctx(name)))
                    }
                };
                if !mutable {
                    return Err(Diagnostic::new(
                        abada_domain::diag::DiagCode::E9990,
                        format!("{} no es `var`: la única asignación es sobre acumuladores (P6)", name),
                    )
                    .with_context(self.ctx(name)));
                }
                let sig = self.infer(expr).map_err(|d| d.with_context(self.ctx(name)))?;
                if let crate::infer::Sig::FVal(fx) = &sig {
                    assign::assignable_fval(fx, &rt, &mut BTreeMap::new())
                        .map_err(|d| d.with_context(self.ctx(name)))?;
                    return Ok(());
                }
                if matches!(sig, crate::infer::Sig::Str(_)) {
                    assign::assignable_str(&rt).map_err(|d| d.with_context(self.ctx(name)))?;
                    return Ok(());
                }
                if matches!(sig, crate::infer::Sig::Char) {
                    // M50: `c := …;` — el byte solo asigna a Char.
                    if !matches!(&rt, crate::env::ResolvedType::Char) {
                        return Err(Diagnostic::new(
                            abada_domain::diag::DiagCode::E0301,
                            "el byte (Char) solo asigna a Char (codigo() es el puente numérico)",
                        )
                        .with_context(self.ctx(name)));
                    }
                    return Ok(());
                }
                let v = sig_val(&sig);
                assign::assignable_val(&v, &rt, wrap_of(&expr)).map_err(|d| d.with_context(self.ctx(name)))?;

                // §4.3: en bucle, `acc := acc + delta` escala por el conteo demostrado.
                let decl_iv = declared_interval(&rt);
                let new_iv = match (self.loop_counts.last().copied(), &expr.kind) {
                    (Some(count), ExprKind::Bin { op: BinOp::Add, lhs, rhs })
                        if matches!(&lhs.kind, ExprKind::Ident(n) if **n == *name) =>
                    {
                        let _ = rhs; // el intervalo de rhs ya está en v
                        let delta = v.num.interval.sub(old_prop).unwrap_or(v.num.interval);
                        let scaled = delta.scale_by(count as i128).unwrap_or(decl_iv);
                        old_prop.add(scaled).unwrap_or(decl_iv)
                    }
                    _ => v.num.interval.intersect(decl_iv),
                };
                let elem_freal = match &rt {
                    crate::env::ResolvedType::Mat { elem, .. } => {
                        matches!(**elem, crate::env::ResolvedType::FReal { .. })
                    }
                    _ => false,
                };
                if elem_freal {
                    // M15 (flotantes): la asignación completa COMPARTE memoria
                    // (C: puntero) — la escritura a elemento deja de ser
                    // buffer-local. En Exact la bajada COPIA (M16).
                    self.local_buf.insert(name.clone(), false);
                }
                let final_iv = new_iv.intersect(decl_iv);
                let sc = match &rt {
                    crate::env::ResolvedType::Dec(di) => Some(di.ty.scale),
                    _ => None,
                };
                self.locals.insert(name.clone(), Local::Typed(rt, true, final_iv));
                if let Some(sc) = sc {
                    self.oct_observe(name, expr, final_iv, sc);
                }
                Ok(())
            }

            StmtKind::For { var, from, to, body } => {
                let hi = match to {
                    ForBound::Num(n) => *n,
                    ForBound::Param(p) => self
                        .dim_bounds
                        .get(p)
                        .map(|b| b.1)
                        .ok_or_else(|| {
                            Diagnostic::new(
                                abada_domain::diag::DiagCode::E0402,
                                format!("el bucle necesita la cota del genérico `{}` (declara `Dim in lo..hi`)", p),
                            )
                            .with_context(self.ctx(var))
                        })?,
                };
                if *from < 1 || hi < *from {
                    return Err(Diagnostic::new(
                        abada_domain::diag::DiagCode::E0403,
                        format!("rango de bucle {}..{} inválido para indexación base 1", from, hi),
                    )
                    .with_context(self.ctx(var)));
                }
                let count = hi.checked_sub(*from).and_then(|d| d.checked_add(1)).ok_or_else(|| {
                    Diagnostic::new(abada_domain::diag::DiagCode::E0102, "conteo de bucle excede i64")
                        .with_context(self.ctx(var))
                })?;
                self.locals.insert(var.clone(), Local::LoopVar { lo: *from, hi: abada_domain::dims::DimExpr::konst(hi) });
                self.loop_counts.push(count);
                // RFC-0005: dentro del bucle las transferencias exactas
                // se degradan (la iteración multiplica el efecto).
                if let Some(st) = self.oct.as_mut() {
                    st.depth += 1;
                }
                for inner in body {
                    self.exec_stmt(inner)?;
                }
                if let Some(st) = self.oct.as_mut() {
                    st.depth -= 1;
                }
                self.loop_counts.pop();
                self.locals.remove(var);
                Ok(())
            }

            StmtKind::Return(Some(e)) => {
                let sig = self.infer(e).map_err(|d| d.with_context(self.ctx("return")))?;
                match (&sig, &self.ret) {
                    // M43/M47: retorno de intervalo de primera clase — la
                    // escala es propiedad del valor, pero la UNIDAD es
                    // contrato (el cuerpo pudo mover unidades; los statics
                    // de M43 son kind-only y aquí no participan).
                    (Sig::Iv(iv), crate::env::ResolvedType::Iv { unit }) => {
                        let want = unit.clone().unwrap_or_else(abada_domain::units::UnitVector::dimensionless);
                        if !iv.flex && iv.unit != want {
                            return Err(Diagnostic::new(
                                abada_domain::diag::DiagCode::E0301,
                                format!(
                                    "la unidad del intervalo {} no satisface el contrato {}",
                                    iv.unit,
                                    match unit {
                                        None => "adimensional".to_string(),
                                        Some(u) => format!("[{}]", u),
                                    }
                                ),
                            ));
                        }
                        Ok(())
                    }
                    (Sig::Res(inner), crate::env::ResolvedType::Res(t)) => {
                        let v = sig_val(inner);
                        let wrap = wrap_of(e);
                        match assign::assignable_val(&v, t, wrap).map_err(|d| d.with_context(self.ctx("return")))? {
                            AssignOutcome::Direct if wrap == assign::Wrap::Assume => {
                                self.assumes.push(AssumeRec {
                                    func: self.fn_name.clone(),
                                    detail: e.show(),
                                    span: e.span,
                                    kind: "rango",
                                });
                                self.notes.push(format!(
                                    "{} > assume registrado como obligación de prueba en el manifiesto (R7)",
                                    self.ctx("return")
                                ));
                            }
                            AssignOutcome::NarrowedChecked => {
                                self.notes.push(format!(
                                    "{} > checked registrado en manifiesto: estrechamiento de rango aceptado como Result",
                                    self.ctx("return")
                                ));
                            }
                            AssignOutcome::AutoDescargada => {
                                self.notes.push(format!(
                                    "{} > {} auto-descargado: el intervalo ya cabía en el rango",
                                    self.ctx("return"),
                                    wrap_name(wrap)
                                ));
                            }
                            AssignOutcome::Saturated => {
                                self.notes.push(format!(
                                    "{} > saturate: el runtime recorta al rango del destino (no usar en dinero)",
                                    self.ctx("return")
                                ));
                            }
                            AssignOutcome::Direct => {}
                        }
                        Ok(())
                    }
                    (Sig::Val(v), crate::env::ResolvedType::Res(t)) => {
                        let wrap = wrap_of(e);
                        match assign::assignable_val(v, t, wrap).map_err(|d| d.with_context(self.ctx("return")))? {
                            AssignOutcome::Direct if wrap == assign::Wrap::Assume => {
                                self.assumes.push(AssumeRec {
                                    func: self.fn_name.clone(),
                                    detail: e.show(),
                                    span: e.span,
                                    kind: "rango",
                                });
                                self.notes.push(format!(
                                    "{} > assume registrado como obligación de prueba en el manifiesto (R7)",
                                    self.ctx("return")
                                ));
                            }
                            AssignOutcome::AutoDescargada if wrap != assign::Wrap::None => {
                                self.notes.push(format!(
                                    "{} > {} auto-descargado: el intervalo ya cabía en el rango",
                                    self.ctx("return"),
                                    wrap_name(wrap)
                                ));
                            }
                            _ => {}
                        }
                        Ok(())
                    }
                    (Sig::Val(v), other) => {
                        assign::assignable_val(v, other, wrap_of(e)).map_err(|d| d.with_context(self.ctx("return")))?;
                        Ok(())
                    }
                    (Sig::Res(_), _) => Err(Diagnostic::new(
                        abada_domain::diag::DiagCode::E9990,
                        "return de Result hacia tipo no-Result: desempaqueta con case o ?",
                    )
                    .with_context(self.ctx("return"))),
                    (Sig::Bool, crate::env::ResolvedType::Boolean) => Ok(()),
                    (Sig::Str(_), crate::env::ResolvedType::CStr) => Ok(()), // M12 (O-5)
                    (Sig::Char, crate::env::ResolvedType::Char) => Ok(()), // M50
                    (Sig::Str(_), _) => Err(Diagnostic::new(
                        abada_domain::diag::DiagCode::E0301,
                        "el literal de cadena solo retorna a CStr (M12)",
                    )
                    .with_context(self.ctx("return"))),
                    (Sig::FVal(fx), _) => {
                        assign::assignable_fval(fx, &self.ret, &mut BTreeMap::new())
                            .map_err(|d| d.with_context(self.ctx("return")))?;
                        Ok(())
                    }
                    _ => Err(Diagnostic::new(
                        abada_domain::diag::DiagCode::E9990,
                        "retorno incompatible con la firma declarada",
                    )
                    .with_context(self.ctx("return"))),
                }
            }

            StmtKind::Return(None) => Ok(()),

            StmtKind::If { cond, then_body, else_body } => {
                match self.infer(cond).map_err(|d| d.with_context(self.ctx("if")))? {
                    Sig::Bool => {}
                    _ => {
                        return Err(Diagnostic::new(
                            abada_domain::diag::DiagCode::E9990,
                            "la condición de `if` debe ser Boolean (comparación), nunca un número",
                        )
                        .with_context(self.ctx("if")))
                    }
                }
                // RFC-0005: el estado relacional se UNE por rama (la
                // caminata lineal sería la INTERSECCIÓN de estados —
                // unsound). El intervalo env sigue su curso (su semántica
                // de ramas es la vigente).
                let snap = self.oct.clone();
                for s in then_body {
                    self.exec_stmt(s)?;
                }
                let after_then = self.oct.clone();
                self.oct = snap;
                for s in else_body {
                    self.exec_stmt(s)?;
                }
                self.oct = match (after_then.as_ref(), self.oct.as_ref()) {
                    (Some(a), Some(b)) => Some(OctState::join_states(a, b)),
                    _ => None,
                };
                Ok(())
            }

            StmtKind::Assume { cond } => {
                self.exec_assume(cond)?;
                Ok(())
            }
            StmtKind::Print { args } => {
                // M44: print(e1, e2, …) — salida de texto. Cada argumento
                // se verifica COMPLETO (el texto no relaja el checker: un
                // 5..2 dentro del print sigue siendo E0803 estático). Los
                // flotantes Approx NO tienen render canónico EXACTO →
                // E9990, la misma familia honesta que while/case.
                for a in args {
                    let sig = self.infer(a)?;
                    if matches!(sig, crate::infer::Sig::FVal(_)) {
                        return Err(Diagnostic::new(
                            abada_domain::diag::DiagCode::E9990,
                            "`print` no acepta flotantes Approx: no tienen render canónico EXACTO (usa exact_checked para traerlos al universo Exact)",
                        )
                        .with_span(a.span.clone()));
                    }
                }
                Ok(())
            }

            StmtKind::While { cond, body } => {
                // M15 — iteración honesta: `while` con presupuesto de
                // terminación (obligación R7 en el manifiesto; E0710 si el
                // runtime la incumple). La cabecera se verifica desde el
                // PEOR CASO (rango declarado): sin conteo demostrable no
                // hay estrechamiento de intervalos post-bucle.
                match self.infer(cond).map_err(|d| d.with_context(self.ctx("while")))? {
                    Sig::Bool => {}
                    _ => {
                        return Err(Diagnostic::new(
                            abada_domain::diag::DiagCode::E9990,
                            "la condición de `while` debe ser Boolean (comparación), nunca un número",
                        )
                        .with_context(self.ctx("while")))
                    }
                }
                self.assumes.push(AssumeRec {
                    func: self.fn_name.clone(),
                    detail: "terminación de `while` dentro del presupuesto de 1_000_000 iteraciones (M15)".to_string(),
                    span: cond.span,
                    kind: "terminación",
                });
                self.notes.push(format!(
                    "{} > `while` registrado como obligación de terminación (presupuesto 1M iteraciones, R7)",
                    self.ctx("while")
                ));
                // Peor caso en la cabecera: los `var` mutables a su rango declarado.
                let snap: Vec<(String, crate::env::ResolvedType)> = self
                    .locals
                    .iter()
                    .filter_map(|(n, l)| match l {
                        Local::Typed(t, true, _) => Some((n.clone(), t.clone())),
                        _ => None,
                    })
                    .collect();
                for (n, t) in &snap {
                    self.locals.insert(n.clone(), Local::Typed(t.clone(), true, declared_interval(t)));
                    self.oct_reset_var(n, t);
                }
                // RFC-0005: dentro del bucle, solo transferencias conservadoras.
                if let Some(st) = self.oct.as_mut() {
                    st.depth += 1;
                }
                for inner in body {
                    self.exec_stmt(inner)?;
                }
                if let Some(st) = self.oct.as_mut() {
                    st.depth -= 1;
                }
                // Post-bucle: los mutados conservan SOLO el rango declarado
                // (sin conteo demostrable, el estrechamiento no es sound).
                for (n, t) in &snap {
                    self.locals.insert(n.clone(), Local::Typed(t.clone(), true, declared_interval(t)));
                    self.oct_reset_var(n, t);
                }
                Ok(())
            }
            StmtKind::SetIndex { name, row, col, expr } => {
                // M15: escritura a elemento — la matriz debe ser `var` y el
                // valor asignable al ELEMENTO (mismas reglas de asignación).
                let t = match self.locals.get(name) {
                    Some(Local::Typed(t, true, _)) => t.clone(),
                    Some(Local::Typed(_, false, _)) => {
                        return Err(Diagnostic::new(
                            abada_domain::diag::DiagCode::E9990,
                            format!("{} no es `var`: la única asignación es sobre acumuladores (P6)", name),
                        )
                        .with_context(self.ctx(name)))
                    }
                    Some(Local::Inferred(_)) => {
                        return Err(Diagnostic::new(
                            abada_domain::diag::DiagCode::E9990,
                            "asignación a elemento sobre `let`: solo `var` es asignable (P6)",
                        )
                        .with_context(self.ctx(name)))
                    }
                    Some(Local::LoopVar { .. }) => {
                        return Err(Diagnostic::new(
                            abada_domain::diag::DiagCode::E9990,
                            "la variable de bucle no es asignable",
                        )
                        .with_context(self.ctx(name)))
                    }
                    None => {
                        return Err(Diagnostic::new(
                            abada_domain::diag::DiagCode::E9990,
                            format!("asignación a elemento de desconocido: {}", name),
                        )
                        .with_context(self.ctx(name)))
                    }
                };
                let (rows, cols, elem) = match &t {
                    crate::env::ResolvedType::Mat { rows, cols, elem } => (rows, cols, elem),
                    _ => {
                        return Err(Diagnostic::new(
                            abada_domain::diag::DiagCode::E9990,
                            format!("la asignación a elementos exige una matriz; {} no lo es", name),
                        )
                        .with_context(self.ctx(name)))
                    }
                };
                // M16: los `var` matriz Exact son buffers LOCALES (la bajada
                // copia con Ins::CopyMat); solo el PARÁMETRO (const en el ABI
                // C) sigue prohibido como destino de escritura.
                if !self.local_buf.get(name).copied().unwrap_or(false) {
                    return Err(Diagnostic::new(
                        abada_domain::diag::DiagCode::E9990,
                        "la escritura a elemento sobre un PARÁMETRO no está permitida (es const en el ABI C): copia a una `var` local primero — `var copia : Matrix<…> = <parámetro>;` (semántica de valor, M16)",
                    )
                    .with_context(self.ctx(name)));
                }
                // Índices: mismas reglas que la LECTURA (literal acotado o
                // variable de bucle con cota — E0403/E0402 si no).
                self.check_index(row, rows, "fila").map_err(|d| d.with_context(self.ctx(name)))?;
                self.check_index(col, cols, "columna").map_err(|d| d.with_context(self.ctx(name)))?;
                // M15: solo universo Exact en la escritura.
                if matches!(&**elem, crate::env::ResolvedType::FReal { .. }) {
                    return Err(Diagnostic::new(
                        abada_domain::diag::DiagCode::E9990,
                        "escritura a elemento flotante no soportada en M15 (solo Exact)",
                    )
                    .with_context(self.ctx(name)));
                }
                let sig = self.infer(expr).map_err(|d| d.with_context(self.ctx(name)))?;
                if let crate::infer::Sig::FVal(_) = &sig {
                    return Err(Diagnostic::new(
                        abada_domain::diag::DiagCode::E9990,
                        "escritura flotante a elemento no soportada en M15 (solo Exact)",
                    )
                    .with_context(self.ctx(name)));
                }
                if matches!(sig, crate::infer::Sig::Str(_)) {
                    assign::assignable_str(elem).map_err(|d| d.with_context(self.ctx(name)))?;
                    return Ok(());
                }
                let v = sig_val(&sig);
                match assign::assignable_val(&v, elem, wrap_of(expr)).map_err(|d| d.with_context(self.ctx(name)))? {
                    AssignOutcome::NarrowedChecked => {
                        self.notes.push(format!(
                            "{} > checked registrado en manifiesto: estrechamiento de rango del elemento aceptado como Result",
                            self.ctx(name)
                        ));
                    }
                    _ => {}
                }
                Ok(())
            }
            StmtKind::Case { .. } => Err(Diagnostic::new(
                abada_domain::diag::DiagCode::E9990,
                "`case` parseado pero no verificado en M0/M1: usa checked(x)? para propagar",
            )),
        }
    }
}

impl<'a> FnCtx<'a> {
    /// `assume(cond);` — obligación condicional (M4): si `--prove` y la
    /// condición es demostrable por aritmética de intervalos exacta, se
    /// descarga (no va al manifiesto); si no, queda como obligación.
    fn exec_assume(&mut self, cond: &Expr) -> Result<(), Diagnostic> {
        match self.infer(cond).map_err(|d| d.with_context(self.ctx("assume")))? {
            Sig::Bool => {}
            _ => {
                return Err(Diagnostic::new(
                    abada_domain::diag::DiagCode::E9990,
                    "assume(cond) exige una condición Boolean (comparación lineal)",
                )
                .with_context(self.ctx("assume")))
            }
        }
        let detail = cond.show();
        let mut proved = false;
        if self.prove {
            if let ExprKind::Cmp { op, lhs, rhs } = &cond.kind {
                proved = self.prove_cmp(*op, lhs, rhs).unwrap_or(false);
            }
        }
        if proved {
            self.notes.push(format!(
                "{} > assume DESCARGADO por --prove (intervalos exactos): {}",
                self.ctx("assume"),
                detail
            ));
        } else {
            self.assumes.push(AssumeRec {
                func: self.fn_name.clone(),
                detail,
                span: cond.span,
                kind: "cond",
            });
            self.notes.push(format!(
                "{} > assume registrado como obligación de prueba en el manifiesto (R7)",
                self.ctx("assume")
            ));
        }
        Ok(())
    }

    /// M34 — descarga una cláusula `ensures` con aritmética de intervalos
    /// exacta: enlaza cada parámetro de la propiedad al intervalo REAL del
    /// argumento (en la firma: el `where` declarado; en el call site: el
    /// inferido de los argumentos) y decide el cuerpo con `prove_cmp`.
    /// El cuerpo ya fue validado como comparación en Env::build (E0208);
    /// aquí se re-infiere para cazar unidades contra los args reales.
    pub(crate) fn discharge_ensures(
        &mut self,
        item: &crate::env::EnsuresItem,
        mode: EnsuresModo,
        counterexample: &mut String,
    ) -> Result<EnsuresVeredicto, Diagnostic> {
        // 1. Enlazar params → intervalos: en FIRMA se infieren los args de
        //    la cláusula (ctx del callee); en CALL SITE llegan posicionales.
        let mut saved_bindings = Vec::new();
        let mut bound_params = Vec::new();
        let at_signature = matches!(mode, EnsuresModo::Signature);
        // RFC-0005: los formales de ESTA propiedad parten sin anotación —
        // una descarga anterior no contamina el par de ésta.
        for (pn, _) in &item.params {
            self.oct_formals.remove(pn);
        }
        let mut call_intervals: std::vec::IntoIter<(Interval, u8)> = match &mode {
            EnsuresModo::Signature => Vec::new().into_iter(),
            EnsuresModo::CallSite(bindings_ivs, _, _) => bindings_ivs.clone().into_iter(),
        };
        // RFC-0005 fase 4: las expresiones de la llamada (caller scope).
        let caller_args: Vec<Expr> = match &mode {
            EnsuresModo::CallSite(_, _, es) => es.clone(),
            _ => Vec::new(),
        };
        // M49 — la postcondición: `resultado` liga al VALOR DE RETORNO dentro
        // de la descarga. En FIRMA es el intervalo DECLARADO del retorno; en
        // CALL SITE, el intervalo REAL calculado para la llamada. Si la
        // cláusula (o el cuerpo) refiere `resultado` y el retorno no es un
        // escalar Exact descargable → NoDemostrable con contraejemplo honesto
        // (el E0211 estático vive en Env::build).
        let return_binding: Option<(Interval, u8)> = if at_signature {
            // El ret del CALLEE es el ret del FnCtx que descarga la firma.
            let rt = &self.ret;
            match rt {
                crate::env::ResolvedType::Dec(i) => {
                    Some((declared_interval(rt), i.ty.scale))
                }
                _ => None,
            }
        } else if let EnsuresModo::CallSite(_, r, _) = &mode {
            *r
        } else {
            None
        };
        if item.usa_resultado() {
            match return_binding {
                Some((iv, sc)) => {
                    saved_bindings.push(("resultado".to_string(), self.locals.insert(
                        "resultado".to_string(),
                        Local::Typed(
                            crate::env::ResolvedType::Dec(crate::env::DecimalInfo {
                                ty: abada_domain::decimal::DecimalType { digits: 38, scale: sc, unit: Default::default() },
                                range: None,
                            }),
                            false,
                            iv,
                        ),
                    )));
                }
                None => {
                    *counterexample = format!(
                        "la cláusula refiere `resultado` pero el retorno no es un escalar Exact descargable · cuerpo: {}",
                        item.body.show()
                    );
                    return Ok(EnsuresVeredicto::NotProven);
                }
            }
        }
        for (pi, (pn, pt)) in item.params.iter().enumerate() {
            // M49: si el arg de la cláusula es `resultado`, el intervalo es
            // el del RETORNO del callee (no el posicional de la llamada).
            let is_resultado = !at_signature
                && item.args.get(pi).map(|a| matches!(&a.kind, ExprKind::Ident(n) if n == "resultado")).unwrap_or(false);
            let (iv, sc) = if is_resultado {
                match return_binding {
                    Some(p) => p,
                    None => {
                        *counterexample = format!("la cláusula refiere `resultado` sin retorno descargable · cuerpo: {}", item.body.show());
                        return Ok(EnsuresVeredicto::NotProven);
                    }
                }
            } else if at_signature {
                let ae = &item.args[pi];
                let sig = self.infer(ae);
                match sig {
                    Ok(Sig::Val(v)) => (v.num.interval, v.num.scale),
                    // El universo Approx no se descarga por intervalos exactos (M34).
                    Ok(_) => {
                        *counterexample = format!("universo Approx no descargable · cuerpo: {}", item.body.show());
                        return Ok(EnsuresVeredicto::NotProven);
                    }
                    Err(orig) => match self.oct_arg_from_replay(ae) {
                        // RFC-0005 fase 2: el arg refiere un LOCAL del cuerpo
                        // (`ensures pos(y)` con `let y = x;`) — el replay
                        // relacional lo enlaza con su intervalo final exacto
                        // (hoy: E9990). El formal queda anotado para el par.
                        Some(par) => par,
                        None => {
                            return Err(orig.with_context(
                                self.ctx(&format!("ensures {}", item.prop)),
                            ))
                        }
                    },
                }
            } else {
                match call_intervals.next() {
                    Some(p) => {
                        // RFC-0005 fase 4: si el arg del llamador es una
                        // variable CONOCIDA por su octágono vivo, el formal
                        // se anota — la consulta del par sale de SU DBM
                        // (la correlación del llamador decide la cláusula).
                        if let Some(ExprKind::Ident(n)) = caller_args.get(pi).map(|a| &a.kind) {
                            if let Some(st) = self.oct.as_ref() {
                                if let Some(&(idx, ..)) = st.map.get(n) {
                                    self.oct_formals.insert(pn.clone(), idx);
                                }
                            }
                        }
                        p
                    }
                    None => {
                        *counterexample = format!("sin enlace completo de argumentos · cuerpo: {}", item.body.show());
                        return Ok(EnsuresVeredicto::NotProven);
                    }
                }
            };
            bound_params.push((pn.clone(), iv, sc));
            if at_signature {
                // RFC-0005: el formal se anota SIEMPRE (el arg puede ser
                // un param o un local del callee — el índice viene del
                // replay; sin él la consulta del par no clasifica).
                self.oct_note_formal(pn, &item.args[pi]);
            }
            saved_bindings.push((pn.clone(), self.locals.insert(pn.clone(), Local::Typed(pt.clone(), false, iv))));
        }
        // 2. Decidir el cuerpo (comparación o combinación booleana — M49).
        //    AND: ambos lados demostrables; OR: al menos uno (SOUND: si P
        //    vale en todos los estados, P∨Q también); NOT: el opuesto. La
        //    inferencia del cuerpo valida que TODO es Boolean.
        // RFC-0006 fase A: el punto terminal del cuantificador parte
        // limpio — una descarga anterior no contamina el contraejemplo.
        self.quant_pts = None;
        let verdict = match self.prove_bool(&item.body)? {
            Some(true) => EnsuresVeredicto::Proven,
            Some(false) => {
                // RFC-0006 fase A — REFUTADO: la negación se demostró en
                // TODO el dominio (el punto exacto del cuantificador o el
                // intervalo de los argumentos basta para verlo). El
                // contraejemplo se construye ANTES de decidir el veredicto:
                // en CALL SITE fluye al E0209 existente; en FIRMA la
                // propiedad es falsa en su propia definición — ninguna
                // llamada puede descargarla (reportar "obligación" sería
                // mentir) → E0209 inmediato.
                if counterexample.is_empty() {
                    if let Some(pts) = &self.quant_pts {
                        let parts: Vec<String> =
                            pts.iter().map(|(n, v)| format!("{} = {}", n, v)).collect();
                        *counterexample = format!(
                            "cuantificador violado en {} · cuerpo: {}",
                            parts.join(", "),
                            item.body.show()
                        );
                    }
                }
                if counterexample.is_empty() {
                    let parts: Vec<String> = bound_params
                        .iter()
                        .map(|(n, iv, s)| format!("{} ∈ [{} .. {}]", n, crate::infer::fmt_val(iv.lo, *s), crate::infer::fmt_val(iv.hi, *s)))
                        .collect();
                    *counterexample = format!("argumentos: {} · cuerpo: {}", parts.join(", "), item.body.show());
                }
                if at_signature {
                    return Err(Diagnostic::new(
                        abada_domain::diag::DiagCode::E0209,
                        format!(
                            "la propiedad `{}` está refutada en la firma: `{}` NO se cumple (contraejemplo: {})",
                            item.prop,
                            item.body.show(),
                            counterexample
                        ),
                    )
                    .with_span(item.body.span.clone())
                    .with_context(self.ctx(&format!("ensures {}", item.prop))));
                }
                EnsuresVeredicto::NotProven
            }
            None => EnsuresVeredicto::NotProven,
        };
        // 3. Restaurar el contexto del llamador (el cuerpo puede referir
        //    nombres que chocan con locales — el enlace es temporal).
        for (pn, old) in saved_bindings {
            match old {
                Some(l) => {
                    self.locals.insert(pn, l);
                }
                None => {
                    self.locals.remove(&pn);
                }
            }
        }
        if matches!(verdict, EnsuresVeredicto::NotProven) && counterexample.is_empty() {
            if let Some(pts) = &self.quant_pts {
                // RFC-0006 fase A: el CONTRAEJEMPLO EXACTO del cuantificador
                // (el punto que viola el `all` — decimales exactos, no coma
                // flotante). La refutación con testigo re-ejecutable.
                let parts: Vec<String> =
                    pts.iter().map(|(n, v)| format!("{} = {}", n, v)).collect();
                *counterexample =
                    format!("cuantificador violado en {} · cuerpo: {}", parts.join(", "), item.body.show());
            }
        }
        if matches!(verdict, EnsuresVeredicto::NotProven) && counterexample.is_empty() {
            let parts: Vec<String> = bound_params
                .iter()
                .map(|(n, iv, s)| format!("{} ∈ [{} .. {}]", n, crate::infer::fmt_val(iv.lo, *s), crate::infer::fmt_val(iv.hi, *s)))
                .collect();
            *counterexample = format!("argumentos: {} · cuerpo: {}", parts.join(", "), item.body.show());
        }
        Ok(verdict)
    }

    // ═══ RFC-0005 fase 2 — el dominio octagonal (la correlación) ════════

    /// El constante EXACTO de `e` convertido a la escala `sv` — el
    /// literal `Literal` trae mantissa/escala propios (el FLit es el
    /// universo Approx: NO participa en transferencias exactas; un
    /// literal con unidad tampoco — la fase 2 es adimensional).
    fn oct_const_of(&self, e: &Expr, sv: u8) -> Option<i128> {
        let (m, ls) = match &e.kind {
            ExprKind::Literal(l, None) => (l.m, l.s),
            ExprKind::Neg(inner) => match &inner.kind {
                ExprKind::Literal(l, None) => (-l.m, l.s),
                _ => return None,
            },
            _ => return None,
        };
        if ls <= sv {
            m.checked_mul(oct_p10(sv - ls))
        } else {
            // el literal es más fino que la escala: exige división exacta
            let q = oct_p10(ls - sv);
            if m.rem_euclid(q) == 0 {
                Some(m.div_euclid(q))
            } else {
                None
            }
        }
    }

    /// El índice octagonal del formal de propiedad si `e` es un `Ident`
    /// anotado (o su negación — la forma).
    fn oct_formal_of(&self, e: &Expr) -> Option<(usize, bool)> {
        match &e.kind {
            ExprKind::Ident(n) => {
                self.oct_formals.get(n).copied().map(|i| (i, false))
            }
            ExprKind::Neg(inner) => match &inner.kind {
                ExprKind::Ident(n) => {
                    self.oct_formals.get(n).copied().map(|i| (i, true))
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// La observación de una asignación `name := expr` por el octágono:
    /// la forma afín unitaria (`y := x`, `y := x ± c`, `y := c − x`) entra
    /// EXACTA (la correlación se conserva); todo lo demás se degrada a
    /// proyección del intervalo vigente. Dentro de un bucle toda
    /// transferencia se degrada (la iteración multiplica el efecto).
    fn oct_observe(&mut self, name: &str, expr: &Expr, iv: Interval, sv: u8) {
        let afin = self.oct_classify_assign(expr, sv);
        let Some(st) = self.oct.as_mut() else { return };
        let Some(idx) = st.ensure_var(name, iv.lo, iv.hi, sv) else { return };
        let lo_s = oct_scaled(iv.lo, sv, st.scale);
        let hi_s = oct_scaled(iv.hi, sv, st.scale);
        if st.depth == 0 {
            if let Some((src, neg, shift)) = afin {
                if src != name {
                    if let Some(&(sidx, ssv, _, _)) = st.map.get(&src) {
                        if ssv == sv {
                            let c = if shift == 0 {
                                Some(0i128)
                            } else {
                                oct_scaled(shift, sv, st.scale)
                            };
                            if let Some(c) = c {
                                if neg {
                                    if c == 0 {
                                        st.oct.assign_neg(sidx, idx);
                                    } else {
                                        st.oct.assign_neg_const(sidx, idx, c);
                                    }
                                } else if c == 0 {
                                    st.oct.assign(sidx, idx);
                                } else {
                                    st.oct.assign_add_const(sidx, idx, c);
                                }
                                return;
                            }
                        }
                    }
                }
            }
        }
        // el fallback conservador: libera y re-acota por el intervalo vigente
        st.oct.clear_var(idx);
        if let (Some(l), Some(h)) = (lo_s, hi_s) {
            st.oct.bound_var(idx, Some(l), Some(h));
        }
    }

    /// La forma afín unitaria de la RHS: `y := ±src ± c` con el
    /// desplazamiento en la escala `sv` del destino. `None` = no afín.
    fn oct_classify_assign(&mut self, expr: &Expr, sv: u8) -> Option<(String, bool, i128)> {
        use abada_lang::ast::{BinOp, ExprKind};
        match &expr.kind {
            ExprKind::Ident(n) => Some((n.clone(), false, 0)),
            ExprKind::Neg(inner) => match &inner.kind {
                ExprKind::Ident(n) => Some((n.clone(), true, 0)),
                _ => None,
            },
            ExprKind::Bin { op, lhs, rhs } => match (&lhs.kind, &rhs.kind) {
                (ExprKind::Ident(n), ExprKind::Literal(..)) => {
                    let c = self.oct_const_of(rhs, sv)?;
                    Some((n.clone(), false, if matches!(op, BinOp::Add) { c } else { -c }))
                }
                (ExprKind::Literal(..), ExprKind::Ident(n)) => {
                    let c = self.oct_const_of(lhs, sv)?;
                    match op {
                        BinOp::Add => Some((n.clone(), false, c)),
                        BinOp::Sub => Some((n.clone(), true, c)), // y := c − x
                        _ => None,
                    }
                }
                (ExprKind::Neg(inner), ExprKind::Literal(..)) => {
                    let n = match &inner.kind {
                        ExprKind::Ident(n) => n.clone(),
                        _ => return None,
                    };
                    let c = self.oct_const_of(rhs, sv)?;
                    match op {
                        BinOp::Add => Some((n, true, c)), // y := −x + c
                        BinOp::Sub => Some((n, true, -c)), // y := −x − c
                        _ => None,
                    }
                }
                (ExprKind::Literal(..), ExprKind::Neg(inner)) => {
                    let n = match &inner.kind {
                        ExprKind::Ident(n) => n.clone(),
                        _ => return None,
                    };
                    let c = self.oct_const_of(lhs, sv)?;
                    match op {
                        BinOp::Add => Some((n, true, c)), // y := c − x
                        _ => None,
                    }
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// El reset octagonal de un `var` mutable (los snaps del `while`): el
    /// estado vuelve al rango declarado, en sintonía con el intervalo env.
    fn oct_reset_var(&mut self, name: &str, t: &crate::env::ResolvedType) {
        let crate::env::ResolvedType::Dec(di) = t else { return };
        let iv = declared_interval(t);
        let Some(st) = self.oct.as_mut() else { return };
        let Some(&mut (idx, _, _, _)) = st.map.get_mut(name) else { return };
        st.oct.clear_var(idx);
        if let (Some(l), Some(h)) = (
            oct_scaled(iv.lo, di.ty.scale, st.scale),
            oct_scaled(iv.hi, di.ty.scale, st.scale),
        ) {
            st.oct.bound_var(idx, Some(l), Some(h));
        }
    }

    /// RFC-0005: el intervalo final de un LOCAL del cuerpo desde el replay
    /// (`(Interval, escala)` para enlazar el formal de la propiedad).
    fn oct_arg_from_replay(&self, ae: &Expr) -> Option<(Interval, u8)> {
        let n = match &ae.kind {
            ExprKind::Ident(n) => n,
            _ => return None,
        };
        let rp = self.oct_replay.as_ref()?;
        let loc = rp.locals.get(n)?;
        match loc {
            Local::Typed(rt, _, iv) => {
                let sc = match rt {
                    crate::env::ResolvedType::Dec(di) => di.ty.scale,
                    _ => return None,
                };
                Some((*iv, sc))
            }
            Local::Inferred(Sig::Val(v)) => Some((v.num.interval, v.num.scale)),
            _ => None,
        }
    }

    /// RFC-0005: anota el formal de la propiedad → índice del octágono
    /// cuando el arg de la cláusula es un `Ident` del cuerpo del callee.
    fn oct_note_formal(&mut self, formal: &str, ae: &Expr) {
        let n = match &ae.kind {
            ExprKind::Ident(n) => n.clone(),
            _ => return,
        };
        let idx = match self
            .oct_replay
            .as_ref()
            .and_then(|rp| rp.state.map.get(&n))
            .map(|&(i, ..)| i)
        {
            Some(i) => i,
            None => return,
        };
        self.oct_formals.insert(formal.to_string(), idx);
    }

    /// Un lado de una comparación clasificado para el octágono (en la
    /// unidad 10^−s). `None` = el lado no es consultable.
    fn oct_classify_side(&mut self, e: &Expr, s: u8) -> Option<OctSide> {
        use abada_lang::ast::{BinOp, ExprKind};
        match &e.kind {
            ExprKind::Literal(..) => self.oct_const_of(e, s).map(OctSide::Const),
            ExprKind::Neg(inner) => match &inner.kind {
                ExprKind::Ident(_) => {
                    let (i, neg) = self.oct_formal_of(e)?;
                    Some(OctSide::One { idx: i, neg, shift: 0 })
                }
                ExprKind::Literal(..) => self.oct_const_of(e, s).map(OctSide::Const),
                _ => None,
            },
            ExprKind::Ident(_) => {
                let (i, neg) = self.oct_formal_of(e)?;
                Some(OctSide::One { idx: i, neg, shift: 0 })
            }
            ExprKind::Bin { op, lhs, rhs } => match (&lhs.kind, &rhs.kind) {
                (ExprKind::Ident(_), ExprKind::Ident(_)) => {
                    let a = self.oct_formal_of(lhs)?;
                    let b = self.oct_formal_of(rhs)?;
                    Some(match op {
                        BinOp::Sub => OctSide::Two { a, b: (b.0, true), shift: 0 },
                        BinOp::Add => OctSide::Two { a, b, shift: 0 },
                        _ => return None,
                    })
                }
                (ExprKind::Ident(_), ExprKind::Literal(..)) => {
                    let (i, neg) = self.oct_formal_of(lhs)?;
                    let c = self.oct_const_of(rhs, s)?;
                    Some(match op {
                        BinOp::Add => OctSide::One { idx: i, neg, shift: c },
                        BinOp::Sub => OctSide::One { idx: i, neg, shift: -c },
                        _ => return None,
                    })
                }
                (ExprKind::Literal(..), ExprKind::Ident(_)) => {
                    let (i, neg) = self.oct_formal_of(rhs)?;
                    let c = self.oct_const_of(lhs, s)?;
                    Some(match op {
                        BinOp::Add => OctSide::One { idx: i, neg, shift: c },
                        BinOp::Sub => OctSide::One { idx: i, neg: !neg, shift: c },
                        _ => return None,
                    })
                }
                (ExprKind::Neg(inner), ExprKind::Literal(..)) => {
                    let (i, neg) = self.oct_formal_of(inner)?;
                    let c = self.oct_const_of(rhs, s)?;
                    Some(match op {
                        BinOp::Add => OctSide::One { idx: i, neg, shift: c },
                        BinOp::Sub => OctSide::One { idx: i, neg, shift: -c },
                        _ => return None,
                    })
                }
                (ExprKind::Literal(..), ExprKind::Neg(inner)) => {
                    let (i, neg) = self.oct_formal_of(inner)?;
                    let c = self.oct_const_of(lhs, s)?;
                    Some(match op {
                        BinOp::Add => OctSide::One { idx: i, neg, shift: c },
                        _ => return None,
                    })
                }
                _ => None,
            },
            _ => None,
        }
    }

    /// RFC-0005 fase 3 — el TIPADO consulta la DBM: el intervalo `(L, U)`
    /// de `lhs − rhs` (o `lhs + rhs`) con lados SHALLOW (ident, −ident,
    /// literal exacto, ident ± literal) desde el estado VIVO del scope.
    /// Un lado `None` = sin cota en esa dirección (el caller conserva la
    /// frontera del producto). Sound: el poliedro sobre-aproxima los
    /// estados del programa — la intersección con la frontera solo
    /// estrecha. Aquí vive el retiro del parche M25: `x − x = 0` es la
    /// DIAGONAL de la matriz, no un caso especial de `infer_bin`.
    pub(crate) fn oct_par_interval(
        &self,
        op: &BinOp,
        lhs: &Expr,
        rhs: &Expr,
        s: u8,
    ) -> Option<(Option<i128>, Option<i128>)> {
        use abada_lang::ast::{BinOp as B, ExprKind};
        if !matches!(op, B::Add | B::Sub) {
            return None;
        }
        let st = self.oct.as_ref()?;
        if st.scale != s || st.oct.is_empty() {
            return None;
        }
        enum Opnd {
            Const(i128),
            Form { f: usize, shift: i128 },
        }
        // el operando como forma shallow sobre el ESTADO VIVO (no los
        // formales de propiedad — esto es el tipado del cuerpo)
        let opnd = |e: &Expr| -> Option<Opnd> {
            match &e.kind {
                ExprKind::Literal(l, None) => {
                    Some(Opnd::Const(oct_const_scaled(l.m, l.s, s)?))
                }
                ExprKind::Ident(n) => {
                    let &(idx, _, _, _) = st.map.get(n)?;
                    Some(Opnd::Form { f: 2 * idx, shift: 0 })
                }
                ExprKind::Neg(inner) => match &inner.kind {
                    ExprKind::Ident(n) => {
                        let &(idx, _, _, _) = st.map.get(n)?;
                        Some(Opnd::Form { f: 2 * idx + 1, shift: 0 })
                    }
                    ExprKind::Literal(l, None) => {
                        Some(Opnd::Const(oct_const_scaled(-l.m, l.s, s)?))
                    }
                    _ => None,
                },
                ExprKind::Bin { op: b2, lhs: l2, rhs: r2 } => {
                    if !matches!(b2, B::Add | B::Sub) {
                        return None;
                    }
                    let (ident, lit, orden) = match (&l2.kind, &r2.kind) {
                        (ExprKind::Ident(n), ExprKind::Literal(l, None)) => (n, l, 0u8),
                        (ExprKind::Literal(l, None), ExprKind::Ident(n)) => (n, l, 1u8),
                        (ExprKind::Neg(inner), ExprKind::Literal(l, None)) => match &inner.kind {
                            ExprKind::Ident(n) => (n, l, 2u8),
                            _ => return None,
                        },
                        (ExprKind::Literal(l, None), ExprKind::Neg(inner)) => match &inner.kind {
                            ExprKind::Ident(n) => (n, l, 3u8),
                            _ => return None,
                        },
                        _ => return None,
                    };
                    let &(idx, _, _, _) = st.map.get(ident)?;
                    let c = oct_const_scaled(lit.m, lit.s, s)?;
                    let add = matches!(b2, B::Add);
                    // (orden, es-suma) → (forma, desplazamiento):
                    // 0: x ± c · 1: c ± x · 2: −x ± c · 3: c ± (−x)
                    let (f, shift) = match (orden, add) {
                        (0, true) => (2 * idx, c),
                        (0, false) => (2 * idx, -c),
                        (1, true) => (2 * idx, c),
                        (1, false) => (2 * idx + 1, c), // c − x = −x + c
                        (2, true) => (2 * idx + 1, c),
                        (2, false) => (2 * idx + 1, -c),
                        (3, true) => (2 * idx + 1, c),
                        (3, false) => (2 * idx, c), // c − (−x) = x + c
                        _ => unreachable!(),
                    };
                    Some(Opnd::Form { f, shift })
                }
                _ => None,
            }
        };
        let a = opnd(lhs)?;
        let b = opnd(rhs)?;
        let add = matches!(op, B::Add);
        let (lo, hi) = match (&a, &b) {
            // la frontera ya es exacta para puros literales
            (Opnd::Const(_), Opnd::Const(_)) => return None,
            (Opnd::Form { f, shift }, Opnd::Const(c)) => {
                let sh = if add { shift.checked_add(*c)? } else { shift.checked_sub(*c)? };
                let (l, u) = oct_half(st, *f);
                (l.and_then(|v| v.checked_add(sh)), u.and_then(|v| v.checked_add(sh)))
            }
            (Opnd::Const(c), Opnd::Form { f, shift }) => {
                // Add: c + forma; Sub: c − forma = la forma NEGADA + c
                let (ff, sh) = if add {
                    (*f, c.checked_add(*shift)?)
                } else {
                    (*f ^ 1, c.checked_sub(*shift)?)
                };
                let (l, u) = oct_half(st, ff);
                (l.and_then(|v| v.checked_add(sh)), u.and_then(|v| v.checked_add(sh)))
            }
            (Opnd::Form { f: f1, shift: s1 }, Opnd::Form { f: f2, shift: s2 }) => {
                // expr = u(f1) − u(f2') + dd — UNA celda (y su espejo)
                let (f2p, dd) = if add {
                    (f2 ^ 1, s1.checked_add(*s2)?)
                } else {
                    (*f2, s1.checked_sub(*s2)?)
                };
                let u = st.oct.form_upper(*f1, f2p).and_then(|v| v.checked_add(dd));
                let l = st
                    .oct
                    .form_upper(f2p, *f1)
                    .and_then(|v| v.checked_mul(-1))
                    .and_then(|v| v.checked_add(dd));
                (l, u)
            }
        };
        Some((lo, hi))
    }

    /// La consulta del par: `(L, U)` de `lhs − rhs` en unidades 10^−s
    /// desde la DBM del replay. EXACTO para las combinaciones de una o
    /// dos celdas; triángulo (sound, tal vez flojo) para las de tres o
    /// cuatro formas. SOLO decide `true` (sound: el poliedro
    /// sobre-aproxima los estados del programa).
    fn oct_prove(&mut self, op: abada_lang::ast::CmpOp, lhs: &Expr, rhs: &Expr, s: u8) -> Option<bool> {
        use abada_lang::ast::CmpOp as C;
        if self.oct_formals.is_empty() {
            return None;
        }
        // RFC-0005 fase 4: la fuente del estado es el replay en la descarga
        // en FIRMA y el octágono VIVO del llamador en el CALL SITE — el par
        // cruza la frontera de la función (sound: la DBM del llamador
        // sobre-aproxima los valores pasados en ESTE punto).
        let hay_estado = self.oct_replay.is_some() || self.oct.is_some();
        if !hay_estado {
            return None;
        }
        let l = self.oct_classify_side(lhs, s)?;
        let r = self.oct_classify_side(rhs, s)?;
        let st = if let Some(rp) = self.oct_replay.as_ref() {
            &rp.state
        } else if let Some(o) = self.oct.as_ref() {
            o
        } else {
            return None;
        };
        if st.scale != s || st.oct.is_empty() {
            return None;
        }
        let (ll, uu) = match (l, r) {
            (OctSide::Const(_), OctSide::Const(_)) => return None,
            (a, OctSide::Const(c)) => {
                // expr = a − c
                let (la, ua) = oct_side_bound(st, a);
                (
                    la.and_then(|v| v.checked_sub(c)),
                    ua.and_then(|v| v.checked_sub(c)),
                )
            }
            (OctSide::Const(c), b) => {
                // expr = c − b: L = c − U_b, U = c − L_b
                let (lb, ub) = oct_side_bound(st, b);
                (
                    ub.and_then(|v| c.checked_sub(v)),
                    lb.and_then(|v| c.checked_sub(v)),
                )
            }
            (
                OctSide::One { idx: i, neg: nl, shift: sl },
                OctSide::One { idx: j, neg: nr, shift: sr },
            ) => {
                // f_i − f_j: UNA celda (exacto)
                let fi = 2 * i + (nl as usize);
                let fj = 2 * j + (nr as usize);
                let d = sl.checked_sub(sr)?;
                (
                    st.oct.form_upper(fj, fi).and_then(|v| v.checked_mul(-1)).and_then(|v| v.checked_add(d)),
                    st.oct.form_upper(fi, fj).and_then(|v| v.checked_add(d)),
                )
            }
            (a, b) => {
                // triángulo: L_a − U_b .. U_a − L_b (sound, tal vez flojo)
                let (la, ua) = oct_side_bound(st, a);
                let (lb, ub) = oct_side_bound(st, b);
                (
                    la.and_then(|x| ub.and_then(|y| x.checked_sub(y))),
                    ua.and_then(|x| lb.and_then(|y| x.checked_sub(y))),
                )
            }
        };
        let true_if = |cond: bool| if cond { Some(true) } else { None };
        match op {
            C::Ge => true_if(ll.map_or(false, |v| v >= 0)),
            C::Gt => true_if(ll.map_or(false, |v| v > 0)),
            C::Le => true_if(uu.map_or(false, |v| v <= 0)),
            C::Lt => true_if(uu.map_or(false, |v| v < 0)),
            C::Eq => true_if(ll == Some(0) && uu == Some(0)),
            C::Ne => {
                true_if(ll.map_or(false, |v| v > 0) || uu.map_or(false, |v| v < 0))
            }
            C::In => None,
        }
    }

    /// Demuestra `lhs op rhs` con intervalos exactos: calcula el intervalo de
    /// `lhs − rhs` alineado a la escala máxima y contrasta contra 0.
    /// M49: decisión booleana recursiva para cuerpos de propiedad con
    /// and/or/not — AND exige ambos, OR basta con uno (sound con intervalos
    /// conservadores), NOT niega. Cmp cae al solver de intervalos (M34).
    /// RFC-0006 fase A — el veredicto TRI-ESTADO: `Some(true)` = demostrado,
    /// `Some(false)` = REFUTADO (la negación vale en todo el intervalo),
    /// `None` = no decidido. El `false` de antes confundía refutado con
    /// no-decidido y el `Not` lo propagaba: `not (a = b)` con a, b
    /// solapados se "demostraba" — la grieta que la fase A destapó y
    /// cerró (el mapa de incompletud RFC-0004 §5 gana la tercera fila).
    fn prove_bool(&mut self, e: &Expr) -> Result<Option<bool>, Diagnostic> {
        use abada_lang::ast::ExprKind as E;
        match &e.kind {
            E::Cmp { op, lhs, rhs } => {
                if !matches!(self.infer(e), Ok(Sig::Bool)) {
                    return Ok(None);
                }
                Ok(self.prove_cmp(*op, lhs, rhs))
            }
            E::And(a, b) => {
                let pa = self.prove_bool(a)?;
                if pa == Some(false) {
                    return Ok(Some(false)); // refutado ⟹ la conjunción refutada
                }
                let pb = self.prove_bool(b)?;
                Ok(match (pa, pb) {
                    (Some(true), Some(true)) => Some(true),
                    (Some(false), _) | (_, Some(false)) => Some(false),
                    _ => None,
                })
            }
            E::Or(a, b) => {
                let pa = self.prove_bool(a)?;
                if pa == Some(true) {
                    return Ok(Some(true)); // demostrado ⟹ la disyunción demostrada
                }
                let pb = self.prove_bool(b)?;
                Ok(match (pa, pb) {
                    (Some(true), _) | (_, Some(true)) => Some(true),
                    (Some(false), Some(false)) => Some(false),
                    _ => None,
                })
            }
            E::Not(a) => Ok(self.prove_bool(a)?.map(|b| !b)),
            E::True => Ok(Some(true)),
            E::False => Ok(Some(false)),
            E::All { .. } => self.prove_quant(e, true),
            E::Exists { .. } => self.prove_quant(e, false),
            _ => Ok(None),
        }
    }

    // ═══ RFC-0006 fase A — LOS CUANTIFICADORES ACOTADOS ═══════════════

    /// La forma del cuerpo booleano de un cuantificador (comparación o
    /// and/or/not/cuantificadores de comparaciones) — E0905 si no.
    fn exige_bool_shape(&self, e: &Expr) -> Result<(), Diagnostic> {
        let ok = match &e.kind {
            ExprKind::Cmp { .. } | ExprKind::True | ExprKind::False => true,
            ExprKind::And(a, b) | ExprKind::Or(a, b) => {
                self.exige_bool_shape(a)?;
                self.exige_bool_shape(b)?;
                true
            }
            ExprKind::Not(a) => {
                self.exige_bool_shape(a)?;
                true
            }
            ExprKind::All { body, .. } | ExprKind::Exists { body, .. } => {
                self.exige_bool_shape(body)?;
                true
            }
            _ => false,
        };
        if ok {
            Ok(())
        } else {
            Err(Diagnostic::new(
                abada_domain::diag::DiagCode::E0905,
                "el cuerpo del cuantificador debe ser una comparación (o and/or/not/cuantificadores de comparaciones)",
            )
            .with_span(e.span.clone()))
        }
    }

    /// El `Local` de un binder: Decimal exacto escala 0 con el intervalo
    /// dado (punto en la enumeración; el dominio en la poda).
    fn quant_local(&self, lo: i128, hi: i128) -> Local {
        // El tipo del binder es el MÍNIMO que cubre su dominio: declarar
        // 38 dígitos haría que `n * n` pida 76 > presupuesto i128 (E0102)
        // y la enumeración exacta jamás evaluaría una hoja. Con el ancho
        // del dominio, el producto cabe y la hoja decide exacta.
        let w = std::cmp::max(
            lo.to_string().trim_start_matches('-').len(),
            hi.to_string().trim_start_matches('-').len(),
        )
        .max(1);
        Local::Typed(
            crate::env::ResolvedType::Dec(crate::env::DecimalInfo {
                ty: abada_domain::decimal::DecimalType {
                    digits: w.min(38) as u8,
                    scale: 0,
                    unit: Default::default(),
                },
                range: None,
            }),
            false,
            Interval { lo, hi },
        )
    }

    /// La cota evaluada: literal, binder ANTERIOR (con desplazamiento), o
    /// un binder EXTERNO de un cuantificador anidado (su local es un
    /// PUNTO en la enumeración) — E0905 si no se puede evaluar.
    fn bound_val(&self, b: &abada_lang::ast::Bound, asig: &[(String, i128)]) -> Result<i128, Diagnostic> {
        match b {
            abada_lang::ast::Bound::Lit(m) => Ok(*m),
            abada_lang::ast::Bound::Var { name, off } => {
                if let Some((_, v)) = asig.iter().find(|(n, _)| n == name) {
                    return Ok(v + off);
                }
                // binder externo: el local del scope debe ser un PUNTO
                // (la enumeración lo ligó) — un intervalo ancho no basta
                // (la poda del cuantificador EXTERNO intentó decidir el
                // cuerpo sobre el dominio completo: ahí el anidado se
                // rinde y la poda lo captura como intento fallido).
                if let Some(Local::Typed(_, _, iv)) = self.locals.get(name) {
                    if iv.lo == iv.hi {
                        return Ok(iv.lo + off);
                    }
                }
                Err(Diagnostic::new(
                    abada_domain::diag::DiagCode::E0905,
                    format!(
                        "el dominio refiere `{}`, que no es un cuantificador anterior (solo literales enteros o binders previos)",
                        name
                    ),
                ))
            }
        }
    }

    /// La descarga del cuantificador: PODA por dominio (si el cuerpo se
    /// demuestra sobre el dominio COMPLETO con intervalos, cero
    /// evaluaciones) + ENUMERACIÓN EXACTA punto a punto con presupuesto.
    /// Sound: cada punto se evalúa con aritmética exacta; el vacío
    /// (lo > hi) vale true para `all` y false para `exists` (la
    /// convención matemática — cero evaluaciones).
    fn prove_quant(&mut self, e: &Expr, is_all: bool) -> Result<Option<bool>, Diagnostic> {
        let (binders, body) = match &e.kind {
            ExprKind::All { binders, body } => (binders.clone(), body.clone()),
            ExprKind::Exists { binders, body } => (binders.clone(), body.clone()),
            _ => unreachable!("prove_quant sobre un no-cuantificador"),
        };
        self.exige_bool_shape(&body)?;
        // LA PODA: cotas todas literales y no vacías → el cuerpo sobre el
        // dominio COMPLETO; Some(true) decide el cuantificador entero.
        let todas_lit = !binders.is_empty()
            && binders.iter().all(|b| {
                matches!(b.lo, abada_lang::ast::Bound::Lit(_))
                    && matches!(b.hi, abada_lang::ast::Bound::Lit(_))
            });
        if todas_lit {
            let mut saved = Vec::new();
            for b in &binders {
                let (lo, hi) = match (&b.lo, &b.hi) {
                    (
                        abada_lang::ast::Bound::Lit(lo),
                        abada_lang::ast::Bound::Lit(hi),
                    ) => (*lo, *hi),
                    _ => unreachable!("todas_lit verificado"),
                };
                if lo <= hi {
                    saved.push((b.name.clone(), self.locals.insert(b.name.clone(), self.quant_local(lo, hi))));
                }
            }
            let r = match self.prove_bool(&body) {
                Ok(r) => r,
                // el intento de poda puede chocar con un anidado que
                // refiere binders EXTERNOS (aquí son intervalos, no
                // puntos) — la poda se rinde y la ENUMERACIÓN decide
                // (ahí los externos sí son puntos). E0905 real volverá
                // a salir de la caminata.
                Err(d) if matches!(d.code, abada_domain::diag::DiagCode::E0905) => {
                    for (n, old) in saved {
                        match old {
                            Some(l) => {
                                self.locals.insert(n, l);
                            }
                            None => {
                                self.locals.remove(&n);
                            }
                        }
                    }
                    let mut asig: Vec<(String, i128)> = Vec::new();
                    return self.quant_walk(&binders, 0, &body, is_all, &mut asig);
                }
                Err(d) => return Err(d),
            };
            for (n, old) in saved {
                match old {
                    Some(l) => {
                        self.locals.insert(n, l);
                    }
                    None => {
                        self.locals.remove(&n);
                    }
                }
            }
            if r == Some(true) {
                return Ok(Some(true));
            }
        }
        let mut asig: Vec<(String, i128)> = Vec::new();
        self.quant_walk(&binders, 0, &body, is_all, &mut asig)
    }

    /// La caminata recursiva de los binders: el punto COMPLETO se evalúa
    /// con aritmética exacta (intervalos punto → comparaciones exactas).
    /// `all`: el primer refutado es el CONTRAEJEMPLO; `exists`: el primer
    /// demostrado es el TESTIGO; un punto no decidido es honesto (None).
    fn quant_walk(
        &mut self,
        binders: &[abada_lang::ast::QuantBinder],
        idx: usize,
        body: &Expr,
        is_all: bool,
        asig: &mut Vec<(String, i128)>,
    ) -> Result<Option<bool>, Diagnostic> {
        if idx == binders.len() {
            if self.quant_budget <= 0 {
                let regione: Vec<String> =
                    asig.iter().map(|(n, v)| format!("{} = {}", n, v)).collect();
                let regione_txt = if regione.is_empty() {
                    "(dominio completo)".to_string()
                } else {
                    regione.join(", ")
                };
                return Err(Diagnostic::new(
                    abada_domain::diag::DiagCode::E0904,
                    format!(
                        "el cuantificador agotó el presupuesto de {} evaluaciones (región alcanzada: {})",
                        QUANT_BUDGET, regione_txt
                    ),
                )
                .with_span(body.span.clone()));
            }
            self.quant_budget -= 1;
            let mut saved = Vec::new();
            for (n, v) in asig.iter() {
                saved.push((n.clone(), self.locals.insert(n.clone(), self.quant_local(*v, *v))));
            }
            let r = self.prove_bool(body)?;
            for (n, old) in saved {
                match old {
                    Some(l) => {
                        self.locals.insert(n, l);
                    }
                    None => {
                        self.locals.remove(&n);
                    }
                }
            }
            return Ok(r);
        }
        let b = &binders[idx];
        let lo = self.bound_val(&b.lo, asig)?;
        let hi = self.bound_val(&b.hi, asig)?;
        if lo > hi {
            // el dominio vacío: la convención matemática (sin evaluaciones)
            return Ok(if is_all { Some(true) } else { Some(false) });
        }
        for v in lo..=hi {
            asig.push((b.name.clone(), v));
            let r = self.quant_walk(binders, idx + 1, body, is_all, asig)?;
            let fracaso = r == Some(false) && is_all;
            let testigo = r == Some(true) && !is_all;
            if (fracaso || testigo) && self.quant_pts.is_none() {
                // El marco MÁS PROFUNDO asigna primero (el punto ÍNTEGRO
                // a·b·c); el des-enrollo no lo acorta con sus prefijos.
                self.quant_pts = Some(asig.clone());
            }
            asig.pop();
            if fracaso {
                return Ok(Some(false));
            }
            if testigo {
                return Ok(Some(true));
            }
            if r.is_none() {
                return Ok(None);
            }
        }
        Ok(if is_all { Some(true) } else { Some(false) })
    }

    fn prove_cmp(&mut self, op: abada_lang::ast::CmpOp, lhs: &Expr, rhs: &Expr) -> Option<bool> {
        use abada_lang::ast::CmpOp as C;
        // Comparación entre literales flotantes (M4): sus valores son
        // exactamente conocidos, se demuestran sin solver externo.
        let fl = |e: &Expr| -> Option<f64> {
            match &e.kind {
                ExprKind::FLit { v, .. } => Some(*v),
                ExprKind::Neg(inner) => match &inner.kind {
                    ExprKind::FLit { v, .. } => Some(-v),
                    _ => None,
                },
                _ => None,
            }
        };
        if matches!(op, C::In) {
            return None; // M43: `in` no es una comparación lineal decidible aquí
        }
        if let (Some(x), Some(y)) = (fl(lhs), fl(rhs)) {
            return Some(match op {
                C::Ge => x >= y,
                C::Gt => x > y,
                C::Le => x <= y,
                C::Lt => x < y,
                C::Eq => x == y,
                C::Ne => x != y,
                C::In => unreachable!("`in` descartado por el guard M43"),
            });
        }
        let a = match self.infer(lhs) {
            Ok(Sig::Val(v)) => v.num,
            _ => return None,
        };
        let b = match self.infer(rhs) {
            Ok(Sig::Val(v)) => v.num,
            _ => return None,
        };
        let s = a.scale.max(b.scale);
        // RFC-0005 fase 2 — el OCTÁGONO decide lo que los intervalos no
        // ven (las relaciones del cuerpo): solo MEJORA a Some(true) —
        // sound: el poliedro sobre-aproxima los estados del programa y
        // si TODO el poliedro cumple, todo estado del programa cumple.
        if let Some(true) = self.oct_prove(op, lhs, rhs, s) {
            return Some(true);
        }
        let ia = a.interval.align(a.scale, s)?;
        let ib = b.interval.align(b.scale, s)?;
        let diff = ia.sub(ib)?;
        if matches!(op, C::In) {
            return None; // M43: idem — fuera del solver de propiedades
        }
        // RFC-0006 fase A — el TRI-ESTADO: true = demostrado en TODO el
        // intervalo; false = REFUTADO (la negación vale en todo el
        // intervalo — 0 fuera de la frontera ⟹ a ≠ b para todo estado);
        // None = no decidido. El falso de antes mezclaba ambas cosas y
        // el `Not` lo propagaba como refutación (la grieta del Not).
        match op {
            C::Ge => Some(if diff.lo >= 0 {
                true
            } else if diff.hi < 0 {
                false
            } else {
                return None;
            }),
            C::Gt => Some(if diff.lo > 0 {
                true
            } else if diff.hi <= 0 {
                false
            } else {
                return None;
            }),
            C::Le => Some(if diff.hi <= 0 {
                true
            } else if diff.lo > 0 {
                false
            } else {
                return None;
            }),
            C::Lt => Some(if diff.hi < 0 {
                true
            } else if diff.lo >= 0 {
                false
            } else {
                return None;
            }),
            C::Eq => {
                if diff.lo == 0 && diff.hi == 0 {
                    Some(true)
                } else if diff.lo > 0 || diff.hi < 0 {
                    Some(false)
                } else {
                    None
                }
            }
            C::Ne => {
                if diff.lo > 0 || diff.hi < 0 {
                    Some(true)
                } else if diff.lo == 0 && diff.hi == 0 {
                    Some(false)
                } else {
                    None
                }
            }
            C::In => unreachable!("`in` descartado por el guard M43"),
        }
    }
}

/// Helper de prueba: firma de un valor simple (expuesto para tests).
pub fn val_sig_for_test(num: abada_domain::decimal::Num) -> ValSig {
    ValSig { dims: None, num, flex_unit: false }
}

/// Detecta la estrategia que envuelve a la expresión (top-level, RFC §3.7).
fn wrap_of(e: &Expr) -> assign::Wrap {
    match &e.kind {
        // M16: el `?` es transparente para la estrategia — `checked(e)?`
        // sigue siendo un estrechamiento Checked (el Err se propaga).
        ExprKind::Propagate(inner) => wrap_of(inner),
        ExprKind::Checked(_) => assign::Wrap::Checked,
        ExprKind::Saturate(_) => assign::Wrap::Saturate,
        ExprKind::Assume(_) => assign::Wrap::Assume,
        ExprKind::Call { func, .. } => match func.as_str() {
            "checked" => assign::Wrap::Checked,
            "saturate" => assign::Wrap::Saturate,
            "assume" => assign::Wrap::Assume,
            _ => assign::Wrap::None,
        },
        _ => assign::Wrap::None,
    }
}

fn wrap_name(w: assign::Wrap) -> &'static str {
    match w {
        assign::Wrap::Checked => "checked",
        assign::Wrap::Saturate => "saturate",
        assign::Wrap::Assume => "assume",
        assign::Wrap::None => "(sin estrategia)",
    }
}
