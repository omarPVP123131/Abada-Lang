//! Bajada del AST tipado (post-checker) al IR SSA de M2.
//!
//! Reglas de la bajada (RFC-0002 §9):
//! * Cada binding crea un temporal nuevo (SSA); `var` + `:=` dentro de `for`
//!   se convierte en φ de cabecera con aristas entrada/salida del bucle.
//! * `checked`/`saturate` llevan el rango del tipo DESTINO horneado (regla
//!   M2: el destino es el interior del `Result<T>` de retorno de la función
//!   envolvente — coincide con la verificación del checker en `return`).
//! * Las unidades se borran; escalas y kinds se registran por temporal para
//!   el backend C99.
//! * Los genéricos de dimensión se resuelven contra las dims REALES de los
//!   argumentos matriciales (`DimSource`, one check at the border) o contra
//!   los genéricos explícitos de la llamada.

use std::collections::BTreeMap;

use abada_app::env::{Env, ResolvedType};
use abada_lang::ast::{BinOp, CmpOp, Expr, ExprKind, ForBound, FunctionDecl, LitNum, Module, Stmt, StmtKind};

use super::{Block, BlockId, DimSource, Ins, IvOp, IrFn, IrModule, Kind, Phi, RetKind, Shape, Side, Term, Tmp};

struct Slot {
    tmp: Tmp,
    mutable: bool,
    /// Escala del tipo declarado de la variable (params y `var`); los `let`
    /// sin anotación usan la de la inferencia (no requieren widen).
    decl_scale: Option<u8>,
    /// M16: rango declarado del destino para `checked` en asignaciones
    /// (escalar: el propio; matriz: el del ELEMENTO). None = sin destino.
    rng: Option<(i128, i128, u8)>,
}

pub struct LowerErr(pub String);

struct Lower<'a> {
    env: &'a Env,
    consts: Vec<(String, super::DVal)>,
    out: Vec<IrFn>,
    // ---- estado de la función en curso ----
    kinds: Vec<Kind>,
    scales: Vec<u8>,
    blocks: Vec<Block>,
    cur: BlockId,
    ntmp: u32,
    vars: BTreeMap<String, Slot>,
    mat_dims: BTreeMap<Tmp, (abada_domain::dims::DimExpr, abada_domain::dims::DimExpr)>,
    /// M16: destino de `checked` en la asignación/enlace actual (rango del
    /// tipo declarado). None → el retorno de la función (semántica M3).
    checked_override: Option<(i128, i128, u8)>,
    /// M16: kind del PAYLOAD de cada registro `Result` (Checked sobre
    /// matriz / llamada ResMat) — el `?` lo necesita para el dst.
    res_payload: std::collections::BTreeMap<u32, Kind>,
    ret_rt: ResolvedType,
    ret_kind: RetKind,
    ret_scale: u8,
}

/// Presupuesto de iteraciones por bucle `while` (M15): la terminación es
/// una OBLIGACIÓN registrada en el manifiesto (R7); el runtime emite
/// E0710 si el contador la incumple. Nada itera "para siempre".
pub const MAX_ITER: i64 = 1_000_000;


pub fn lower_module(m: &Module, env: &Env) -> Result<IrModule, String> {
    let mut consts = Vec::new();
    for c in &m.consts {
        let declared = match env.consts.get(&c.name) {
            Some(ResolvedType::Dec(info)) => info.ty.scale,
            _ => c.value.s,
        };
        let v = align_lit(&c.value, declared)?;
        consts.push((c.name.clone(), v));
    }
    let mut lx = Lower {
        env,
        consts,
        out: Vec::new(),
        kinds: Vec::new(),
        scales: Vec::new(),
        blocks: Vec::new(),
        cur: 0,
        ntmp: 0,
        vars: BTreeMap::new(),
        res_payload: std::collections::BTreeMap::new(),
        checked_override: None,
        mat_dims: BTreeMap::new(),
        ret_rt: ResolvedType::Boolean,
        ret_kind: RetKind::ScalarDec,
        ret_scale: 0,
    };
    for f in &m.functions {
        lx.fn_lower(f)?;
    }
    let module = IrModule { module: m.name.clone(), consts: lx.consts, fns: lx.out };
    super::validate(&module)?;
    Ok(module)
}

fn align_lit(l: &LitNum, scale: u8) -> Result<super::DVal, String> {
    let v = super::DVal { m: l.m, s: l.s };
    if scale >= l.s {
        super::kernel::align(v, scale).map_err(|e| e.to_string())
    } else {
        Err(format!("constante con escala {} > escala del tipo {}", l.s, scale))
    }
}

/// (kind, escala) de retorno desde la firma resuelta.
fn ret_info(rt: &ResolvedType) -> Result<(RetKind, u8), String> {
    match rt {
        ResolvedType::Dec(i) => Ok((RetKind::ScalarDec, i.ty.scale)),
        ResolvedType::Iv { .. } => Ok((RetKind::ScalarIv, 0)),
        ResolvedType::FReal { width, .. } => Ok((
            if *width == 32 { RetKind::ScalarF32 } else { RetKind::ScalarF64 },
            0,
        )),
        ResolvedType::Boolean => Ok((RetKind::ScalarBool, 0)),
        ResolvedType::Mat { elem, .. } => match &**elem {
            ResolvedType::Dec(i) => Ok((RetKind::Mat, i.ty.scale)),
            _ => Err("matriz de elementos no decimales no soportada en el IR M2".into()),
        },
        ResolvedType::Res(inner) => match &**inner {
            ResolvedType::Dec(i) => Ok((RetKind::ResScalar, i.ty.scale)),
            ResolvedType::Mat { elem, .. } => match &**elem {
                ResolvedType::Dec(i) => Ok((RetKind::ResMat, i.ty.scale)), // M16: Result<Mat> — canal Err en el ABI (aba_res + out)
                _ => Err("Result de tipo no soportado en el IR M2".into()),
            },
            _ => Err("Result de Boolean/Mat anidado no soportado en el IR M2".into()),
        },
        ResolvedType::Fuente(_) => Err("Fuente no puede ser retorno en M2".into()),
        ResolvedType::CStr => Ok((RetKind::ScalarStr, 0)),
        ResolvedType::Char => Ok((RetKind::ScalarChar, 0)),
    }
}

fn param_info(rt: &ResolvedType) -> Result<(Shape, Kind, u8), String> {
    match rt {
        ResolvedType::Char => Ok((Shape::Char, Kind::Char, 0)),
        ResolvedType::Dec(i) => Ok((Shape::Scalar, Kind::Dec, i.ty.scale)),
        ResolvedType::FReal { width, .. } => {
            if *width == 32 {
                Ok((Shape::F32, Kind::F32, 0))
            } else {
                Ok((Shape::F64, Kind::F64, 0))
            }
        }
        ResolvedType::Boolean => Ok((Shape::Scalar, Kind::Bool, 0)),
        ResolvedType::Mat { elem, .. } => match &**elem {
            ResolvedType::Dec(i) => Ok((Shape::Mat, Kind::Mat, i.ty.scale)),
            ResolvedType::FReal { width, .. } if *width == 64 => Ok((Shape::MatF64, Kind::MatF64, 0)),
            _ => Err("matriz de elementos no decimales no soportada en el IR M2".into()),
        },
        ResolvedType::Fuente(inner) => match &**inner {
            ResolvedType::Dec(i) => Ok((Shape::Fuente, Kind::Dec, i.ty.scale)),
            _ => Err("Fuente de tipo no decimal no soportada en el IR M2".into()),
        },
        ResolvedType::Res(_) => Err("parámetro Result no soportado en el IR M2".into()),
        // M49: la cadena de frontera ENTRA como parámetro — passthrough
        // exacto (one check at the border: el ABI porta `const char *` y el
        // checker NO ve el contenido; sin operaciones de contenido).
        ResolvedType::CStr => Ok((Shape::Str, Kind::Str, 0)),
        // M47: el intervalo es un parámetro de primera clase — el ABI viaja
        // como dos aba_i128 (lo/hi) y la escala es propiedad del valor.
        ResolvedType::Iv { .. } => Ok((Shape::Iv, Kind::Iv, 0)),
    }
}

impl<'a> Lower<'a> {
    // ---------- infraestructura ----------

    fn fresh(&mut self) -> Tmp {
        let t = self.ntmp;
        self.ntmp += 1;
        self.kinds.push(Kind::Dec);
        self.scales.push(0);
        t
    }

    fn set(&mut self, t: Tmp, k: Kind, s: u8) {
        self.kinds[t as usize] = k;
        self.scales[t as usize] = s;
    }

    fn new_block(&mut self) -> BlockId {
        self.blocks.push(Block::default());
        (self.blocks.len() - 1) as BlockId
    }

    fn term_cur(&mut self, t: Term) {
        self.blocks[self.cur as usize].term = Some(t);
    }

    fn push_ins(&mut self, i: Ins, k: Kind, s: u8) -> Tmp {
        let d = i.dst().expect("instrucción sin destino");
        self.blocks[self.cur as usize].ins.push(i);
        self.set(d, k, s);
        d
    }

    fn const_tmp(&mut self, m: i128, s: u8) -> Tmp {
        let d = self.fresh();
        self.push_ins(Ins::Const { dst: d, m, s }, Kind::Dec, s)
    }

    fn int_tmp(&mut self, v: i64) -> Tmp {
        let d = self.fresh();
        self.push_ins(Ins::IntConst { dst: d, v }, Kind::Int, 0)
    }

    // ---------- funciones ----------

    fn fn_lower(&mut self, f: &FunctionDecl) -> Result<(), String> {
        let info = self
            .env
            .fns
            .get(&f.name)
            .ok_or_else(|| format!("firma ausente para {}", f.name))?;

        let mut params = Vec::new();
        let mut dim_sources = Vec::new();
        self.kinds.clear();
        self.scales.clear();
        self.ntmp = 0;
        self.vars.clear();
        self.mat_dims.clear();
        self.blocks = vec![Block::default()];
        self.cur = 0;

        for (i, (pn, pt)) in info.params.iter().enumerate() {
            let (shape, kind, scale) = param_info(pt).map_err(|e| format!("fn {}: {}", f.name, e))?;
            let t = self.fresh();
            self.set(t, kind, scale);
            params.push((pn.clone(), shape));
            self.vars.insert(pn.clone(), Slot { tmp: t, mutable: false, decl_scale: Some(scale), rng: None });
            if let ResolvedType::Mat { rows, cols, .. } = pt {
                self.mat_dims.insert(t, (rows.clone(), cols.clone()));
            }
            // Resolución de genéricos de dimensión contra este parámetro.
            if let ResolvedType::Mat { rows, cols, .. } = pt {
                for g in &f.generics {
                    if rows.is_bare_param(&g.name) {
                        dim_sources.push(DimSource { name: g.name.clone(), param: i as u32, side: Side::Rows });
                    } else if cols.is_bare_param(&g.name) {
                        dim_sources.push(DimSource { name: g.name.clone(), param: i as u32, side: Side::Cols });
                    }
                }
            }
        }

        let (ret_kind, ret_scale) = ret_info(&info.ret).map_err(|e| format!("fn {}: {}", f.name, e))?;
        let (ret_rows, ret_cols) = match &info.ret {
            ResolvedType::Mat { rows, cols, .. } => (Some(rows.clone()), Some(cols.clone())),
            // M16: Result<Mat> — el payload matricial necesita dims en la llamada.
            ResolvedType::Res(inner) => match &**inner {
                ResolvedType::Mat { rows, cols, .. } => (Some(rows.clone()), Some(cols.clone())),
                _ => (None, None),
            },
            _ => (None, None),
        };
        self.ret_rt = info.ret.clone();
        self.ret_kind = ret_kind;
        self.ret_scale = ret_scale;

        for s in &f.body {
            self.stmt(s)?;
        }
        if self.blocks[self.cur as usize].term.is_none() {
            self.term_cur(Term::Ret(None));
        }

        self.out.push(IrFn {
            name: f.name.clone(),
            export: f.export,
            kinds: std::mem::take(&mut self.kinds),
            scales: std::mem::take(&mut self.scales),
            params,
            ret: ret_kind,
            ret_scale,
            blocks: std::mem::take(&mut self.blocks),
            dim_sources,
            generic_names: f.generics.iter().map(|g| g.name.clone()).collect(),
            ret_rows,
            ret_cols,
            mat_dims: std::mem::take(&mut self.mat_dims),
            generic_bounds: f.generics.iter().map(|g| (g.name.clone(), g.bound)).collect(),
            ntmps: self.ntmp,
        });
        Ok(())
    }

    /// Rango del destino de `checked`/`saturate`: interior del `Result<T>` de
    /// retorno; si la función retorna un decimal directo (p. ej. `saturate`
    /// hacia `Techo`), el rango de ese tipo de retorno.
    fn checked_target(&self, at: &str) -> Result<(i128, i128, u8), String> {
        // Interior decimal del destino: interior del Result, o el retorno directo.
        let dest: ResolvedType = match &self.ret_rt {
            ResolvedType::Res(inner) => (**inner).clone(),
            other @ ResolvedType::Dec(_) => other.clone(),
            ResolvedType::Mat { elem, .. } => (**elem).clone(),
            _ => {
                return Err(format!(
                    "{}: checked/saturate sin destino decimal en la firma de la función",
                    at
                ))
            }
        };
        // M16: Result<Mat> — el rango de checked es por ELEMENTO.
        let dest: ResolvedType = match dest {
            ResolvedType::Mat { elem, .. } => (*elem).clone(),
            other => other,
        };
        match &dest {
            ResolvedType::Dec(info) => {
                let rng = info.range.unwrap_or_else(|| {
                    abada_domain::decimal::Num::representable_of(info.ty.digits, info.ty.scale)
                });
                Ok((rng.lo, rng.hi, info.ty.scale))
            }
            _ => Err(format!("{}: destino de checked no soportado", at)),
        }
    }

    // ---------- sentencias ----------

    fn stmt(&mut self, s: &Stmt) -> Result<(), String> {
        match &s.kind {
            StmtKind::Let { name, ann: _, init } => {
                let t = self.expr(init)?;
                self.vars.insert(name.clone(), Slot { tmp: t, mutable: false, decl_scale: None, rng: None });
                Ok(())
            }
            StmtKind::Var { name, ty, init } => {
                let decl = self.declared_scale(ty)?;
                let rng = self.declared_rng(ty);
                let is_lit = matches!(&init.kind, ExprKind::MatrixLit(_));
                // M16: el destino de `checked` en el init es el tipo declarado.
                self.checked_override = rng;
                let init = self.expr(init);
                self.checked_override = None;
                let init = init?;
                // M16: semántica de valor — una matriz Exact que nace de una
                // EXPRESIÓN (parámetro/otra var) se COPIA a un buffer propio;
                // el literal ya escribe en su buffer fresco (MatLit).
                let t = if self.kinds[init as usize] == Kind::Mat && !is_lit {
                    let d = self.fresh();
                    let s = self.scale_of(init);
                    self.push_ins(Ins::CopyMat { dst: d, src: init }, Kind::Mat, s)
                } else {
                    self.widen_to(decl, init)?
                };
                let rng = self.declared_rng(ty);
                self.vars.insert(name.clone(), Slot { tmp: t, mutable: true, decl_scale: decl, rng });
                Ok(())
            }
            StmtKind::Assign { name, expr } => {
                // M16: el destino de `checked` es el tipo declarado de la var.
                self.checked_override = self.vars.get(name).and_then(|s| s.rng);
                let t = self.expr(expr);
                self.checked_override = None;
                let t = t?;
                let t = {
                    let decl = self.vars.get(name).and_then(|s| s.decl_scale);
                    match decl {
                        Some(ds) => self.widen_to(Some(ds), t)?,
                        None => t,
                    }
                };
                // M16: la asignación completa de una matriz Exact COPIA a un
                // buffer propio (el alias compartiría memoria en C).
                let t = if self.kinds[t as usize] == Kind::Mat {
                    let d = self.fresh();
                    let s = self.scale_of(t);
                    self.push_ins(Ins::CopyMat { dst: d, src: t }, Kind::Mat, s)
                } else {
                    t
                };
                match self.vars.get_mut(name) {
                    Some(slot) if slot.mutable => {
                        slot.tmp = t;
                        Ok(())
                    }
                    Some(_) => Err(format!("asignación sobre `let` {} (el checker debió rechazarla)", name)),
                    None => Err(format!("asignación a desconocido {}", name)),
                }
            }
            StmtKind::For { var, from, to, body } => self.lower_for(var, *from, to, body),
            StmtKind::If { cond, then_body, else_body } => self.lower_if(cond, then_body, else_body),
            StmtKind::Return(e) => {
                let t = match e {
                    Some(x) => Some(self.expr(x)?),
                    None => None,
                };
                self.term_cur(Term::Ret(t));
                // Bloque muerto para cualquier sentencia posterior.
                self.cur = self.new_block();
                Ok(())
            }
            StmtKind::Assume { cond } => {
                let c = self.expr(cond)?;
                if self.kind_of(c) != Kind::Bool {
                    return Err("assume(cond) con condición no booleana en la bajada".into());
                }
                self.blocks[self.cur as usize].ins.push(Ins::Assert { cond: c });
                Ok(())
            }
            StmtKind::Print { args } => {
                // M44: los args se bajan COMPLETOS (ya verificados por el
                // checker); Print es efecto puro: sin dst y conservado por
                // el DCE (no está en la lista blanca).
                let mut ts = Vec::new();
                for a in args {
                    ts.push(self.expr(a)?);
                }
                self.blocks[self.cur as usize].ins.push(Ins::Print { args: ts });
                Ok(())
            }
            StmtKind::SetIndex { name, row, col, expr } => {
                // M15: escritura EN SITIO a elemento — el valor se alinea a
                // la escala del ELEMENTO (scales[t] de una Mat).
                let r = self.coord(row)?;
                let c = self.coord(col)?;
                // M16: el destino de `checked` es el ELEMENTO (rango del
                // tipo declarado de la matriz).
                self.checked_override = self.vars.get(name).and_then(|s| s.rng);
                let v = self.expr(expr);
                self.checked_override = None;
                let v = v?;
                let (mt, s_elem) = match self.vars.get(name) {
                    Some(slot) if slot.mutable => {
                        let mt = slot.tmp;
                        let se = if self.kind_of(mt) == Kind::Mat { Some(self.scale_of(mt)) } else { slot.decl_scale };
                        (mt, se)
                    }
                    Some(_) => return Err(format!("{} no es `var` (el checker debió rechazarlo)", name)),
                    None => return Err(format!("asignación a elemento de desconocido {}", name)),
                };
                let v = self.widen_to(s_elem, v)?;
                self.blocks[self.cur as usize].ins.push(Ins::SetIndex { src: mt, row: r, col: c, val: v });
                Ok(())
            }
            StmtKind::While { cond, body } => self.lower_while(cond, body),
            StmtKind::Case { .. } => Err("`case` no verificado en M0/M1 — el checker debió rechazarlo".into()),
        }
    }

    /// M15 — `while` honesto: cabecera con φ (contador + acumuladores),
    /// presupuesto de terminación verificado con `Assert` (E0710) y la
    /// condición evaluada CADA iteración sobre los valores del bucle.
    fn lower_while(&mut self, cond: &Expr, body: &[Stmt]) -> Result<(), String> {
        let entry_pred = self.cur;
        let header = self.new_block();
        let bodyb = self.new_block();
        let latch = self.new_block();
        let exitb = self.new_block();
        self.term_cur(Term::Jmp(header));

        // φ del contador de iteraciones (presupuesto de terminación).
        let c_phi = self.fresh();
        self.set(c_phi, Kind::Int, 0);
        let zero = self.int_tmp(0);
        let budget = self.int_tmp(crate::lower::MAX_ITER);

        // φ de los acumuladores (`var` mutables al entrar al bucle).
        let snapshot: Vec<(String, Tmp, Kind, u8)> = self
            .vars
            .iter()
            .filter(|(_, s)| s.mutable)
            .map(|(n, s)| (n.clone(), s.tmp, self.kind_of(s.tmp), self.scale_of(s.tmp)))
            .collect();
        let mut carried: Vec<(String, Tmp, Tmp)> = Vec::new();
        for (n, t, k, sc) in snapshot {
            let d = self.fresh();
            self.set(d, k, sc);
            carried.push((n, t, d));
        }

        {
            let hb = &mut self.blocks[header as usize];
            hb.phis.push(Phi { dst: c_phi, inputs: vec![(entry_pred, zero), (latch, u32::MAX)] });
            for (_, entry_t, phi_dst) in &carried {
                hb.phis.push(Phi { dst: *phi_dst, inputs: vec![(entry_pred, *entry_t), (latch, u32::MAX)] });
            }
        }

        // Cabecera: rebind ANTES de evaluar la condición (lee los valores
        // del bucle); presupuesto con Assert; condición con Br.
        self.cur = header;
        for (name, _, phi_dst) in &carried {
            if let Some(slot) = self.vars.get_mut(name) {
                slot.tmp = *phi_dst;
            }
        }
        let ok = self.fresh();
        self.push_ins(Ins::Cmp { dst: ok, op: CmpOp::Le, lhs: c_phi, rhs: budget }, Kind::Bool, 0);
        self.blocks[self.cur as usize].ins.push(Ins::Assert { cond: ok });
        let cond_t = self.expr(cond)?;
        self.term_cur(Term::Br { cond: cond_t, t: bodyb, f: exitb });

        // Cuerpo.
        self.cur = bodyb;
        for st in body {
            self.stmt(st)?;
        }

        // Cierre: si el cuerpo terminó en return no hay arista de vuelta.
        if self.blocks[self.cur as usize].term.is_none() {
            let one = self.int_tmp(1);
            let c_next = self.fresh();
            self.push_ins(Ins::Add { dst: c_next, lhs: c_phi, rhs: one }, Kind::Int, 0);
            self.term_cur(Term::Jmp(latch));

            self.cur = latch;
            self.term_cur(Term::Jmp(header));

            let mut latch_vals: Vec<(usize, Tmp)> = vec![(0, c_next)];
            for (k, (name, _, _)) in carried.iter().enumerate() {
                let val = self
                    .vars
                    .get(name)
                    .map(|s| s.tmp)
                    .ok_or_else(|| format!("acumulador {} desapareció", name))?;
                latch_vals.push((k + 1, val));
            }
            let hb = &mut self.blocks[header as usize];
            for (idx, val) in latch_vals {
                hb.phis[idx].inputs[1] = (latch, val);
            }
        } else {
            let hb = &mut self.blocks[header as usize];
            for p in &mut hb.phis {
                p.inputs.truncate(1);
            }
        }

        // Salida: los acumuladores conservan el valor del φ.
        self.cur = exitb;
        for (name, _, phi_dst) in &carried {
            if let Some(slot) = self.vars.get_mut(name) {
                slot.tmp = *phi_dst;
            }
        }
        Ok(())
    }


    fn lower_for(&mut self, var: &str, from: i64, to: &ForBound, body: &[Stmt]) -> Result<(), String> {
        let entry_pred = self.cur;
        let from_t = self.int_tmp(from);
        let to_t = match to {
            ForBound::Num(n) => self.int_tmp(*n),
            ForBound::Param(p) => {
                let d = self.fresh();
                self.push_ins(Ins::DimParam { dst: d, name: p.clone() }, Kind::Int, 0)
            }
        };

        let header = self.new_block();
        let bodyb = self.new_block();
        let latch = self.new_block();
        let exitb = self.new_block();
        self.term_cur(Term::Jmp(header));

        // φ del índice del bucle.
        let i_phi = self.fresh();
        self.set(i_phi, Kind::Int, 0);

        // φ de los acumuladores (`var` vivos y mutables al entrar al bucle).
        // Instantánea primero (préstamo compartido), luego φ nuevos.
        let snapshot: Vec<(String, Tmp, Kind, u8)> = self
            .vars
            .iter()
            .filter(|(_, s)| s.mutable)
            .map(|(n, s)| (n.clone(), s.tmp, self.kind_of(s.tmp), self.scale_of(s.tmp)))
            .collect();
        let mut carried: Vec<(String, Tmp, Tmp)> = Vec::new();
        for (n, t, k, sc) in snapshot {
            let d = self.fresh();
            self.set(d, k, sc);
            carried.push((n, t, d));
        }

        {
            let hb = &mut self.blocks[header as usize];
            hb.phis.push(Phi {
                dst: i_phi,
                inputs: vec![(entry_pred, from_t), (latch, u32::MAX)], // latch se fija al final
            });
            for (_, entry_t, phi_dst) in &carried {
                hb.phis.push(Phi {
                    dst: *phi_dst,
                    inputs: vec![(entry_pred, *entry_t), (latch, u32::MAX)],
                });
            }
        }

        // Condición i ≤ to en la cabecera.
        self.cur = header;
        let cond = self.fresh();
        self.push_ins(Ins::Cmp { dst: cond, op: CmpOp::Le, lhs: i_phi, rhs: to_t }, Kind::Bool, 0);
        self.term_cur(Term::Br { cond, t: bodyb, f: exitb });

        // Cuerpo: el índice y los acumuladores leen sus φ.
        self.cur = bodyb;
        self.vars.insert(var.to_string(), Slot { tmp: i_phi, mutable: false, decl_scale: None, rng: None });
        for (name, _, phi_dst) in &carried {
            if let Some(slot) = self.vars.get_mut(name) {
                slot.tmp = *phi_dst;
            }
        }
        for st in body {
            self.stmt(st)?;
        }

        // Cierre: si el cuerpo terminó en return no hay arista de vuelta
        // (los φ quedan con la única entrada de entrada al bucle).
        if self.blocks[self.cur as usize].term.is_none() {
            let one = self.int_tmp(1);
            let i_next = self.fresh();
            self.push_ins(Ins::Add { dst: i_next, lhs: i_phi, rhs: one }, Kind::Int, 0);
            self.term_cur(Term::Jmp(latch));

            self.cur = latch;
            self.term_cur(Term::Jmp(header));

            // Fija los valores de salida del bucle en los φ (arista latch→header).
            let mut latch_vals: Vec<(usize, Tmp)> = vec![(0, i_next)];
            for (k, (name, _, _)) in carried.iter().enumerate() {
                let val = self
                    .vars
                    .get(name)
                    .map(|s| s.tmp)
                    .ok_or_else(|| format!("acumulador {} desapareció", name))?;
                latch_vals.push((k + 1, val));
            }
            let hb = &mut self.blocks[header as usize];
            for (idx, val) in latch_vals {
                hb.phis[idx].inputs[1] = (latch, val);
            }
        } else {
            let hb = &mut self.blocks[header as usize];
            for p in &mut hb.phis {
                p.inputs.truncate(1);
            }
        }

        // Salida: los acumuladores conservan el valor del φ.
        self.cur = exitb;
        for (name, _, phi_dst) in &carried {
            if let Some(slot) = self.vars.get_mut(name) {
                slot.tmp = *phi_dst;
            }
        }
        Ok(())
    }

    fn lower_if(&mut self, cond: &Expr, then_body: &[Stmt], else_body: &[Stmt]) -> Result<(), String> {
        let c = self.expr(cond)?;
        let tb = self.new_block();
        let eb = self.new_block();
        let jb = self.new_block();
        self.term_cur(Term::Br { cond: c, t: tb, f: eb });

        // Mutación de `var` dentro de ramas: no soportada por el IR M2
        // (exigiría φ de unión; el corpus no la usa).
        let before: Vec<(String, Tmp)> = self
            .vars
            .iter()
            .filter(|(_, s)| s.mutable)
            .map(|(n, s)| (n.clone(), s.tmp))
            .collect();

        self.cur = tb;
        for st in then_body {
            self.stmt(st)?;
        }
        // M16: el predecesor REAL de jb (puede ser el bloque de salida de un
        // bucle dentro de la rama, no tb).
        let then_pred = self.cur;
        if self.blocks[self.cur as usize].term.is_none() {
            self.term_cur(Term::Jmp(jb));
        }

        // M16: valor de cada `var` al SALIR de la rama then (snapshot antes
        // de bajar la rama else, que parte de los valores de ENTRADA).
        let t_after: Vec<(String, Tmp)> = before
            .iter()
            .map(|(n, t0)| (n.clone(), self.vars.get(n).map(|s| s.tmp).unwrap_or(*t0)))
            .collect();
        for (n, t0) in &before {
            if let Some(slot) = self.vars.get_mut(n) {
                slot.tmp = *t0;
            }
        }

        self.cur = eb;
        for st in else_body {
            self.stmt(st)?;
        }
        let else_pred = self.cur;
        if self.blocks[self.cur as usize].term.is_none() {
            self.term_cur(Term::Jmp(jb));
        }

        // M16: fusión con φ en el bloque de unión — para cada `var` mutada
        // en ALGUNA rama (incluidas las MATRICES: sus φ se comportan igual
        // que las de los bucles — la escritura a elemento muta en sitio y
        // el buffer de cada tmp es privado porque `P := Q` baja a CopyMat).
        for ((n, t0), (_, t_then)) in before.iter().zip(t_after.iter()) {
            let t_else = self.vars.get(n).map(|s| s.tmp).unwrap_or(*t0);
            if *t_then == *t0 && t_else == *t0 {
                continue;
            }
            let k0 = self.kind_of(*t0);
            let d = self.fresh();
            self.set(d, k0, self.scale_of(*t0));
            let jbb = &mut self.blocks[jb as usize];
            jbb.phis.push(Phi {
                dst: d,
                inputs: vec![(then_pred, *t_then), (else_pred, t_else)],
            });
            if let Some(slot) = self.vars.get_mut(n) {
                slot.tmp = d;
            }
        }
        self.cur = jb;
        Ok(())
    }

    // ---------- expresiones ----------

    /// M16: rango declarado del destino de `checked` para una expresión de
    /// tipo: escalar Dec → su rango; matriz de Dec → el rango del ELEMENTO.
    fn declared_rng(&self, te: &abada_lang::ast::TypeExpr) -> Option<(i128, i128, u8)> {
        let rt = self.env.resolve_type(te).ok()?;
        let info = match rt {
            ResolvedType::Dec(i) => i,
            ResolvedType::Mat { elem, .. } => match *elem {
                ResolvedType::Dec(i) => i,
                _ => return None,
            },
            _ => return None,
        };
        let rng = info
            .range
            .unwrap_or_else(|| abada_domain::decimal::Num::representable_of(info.ty.digits, info.ty.scale));
        Some((rng.lo, rng.hi, info.ty.scale))
    }

    /// Escala declarada de una expresión de tipo (para widening en `var`).
    fn declared_scale(&self, te: &abada_lang::ast::TypeExpr) -> Result<Option<u8>, String> {
        match te {
            abada_lang::ast::TypeExpr::Decimal { scale, .. } => Ok(Some(*scale)),
            abada_lang::ast::TypeExpr::Named(n) => match self.env.types.get(n) {
                Some(ResolvedType::Dec(info)) => Ok(Some(info.ty.scale)),
                _ => Ok(None),
            },
            _ => Ok(None),
        }
    }

    /// Ensancha EXACTAMENTE `t` a escala `to` si hace falta (§3.7).
    fn widen_to(&mut self, to: Option<u8>, t: Tmp) -> Result<Tmp, String> {
        let Some(to) = to else { return Ok(t) };
        let s = self.scale_of(t);
        if to <= s || self.kind_of(t) != Kind::Dec {
            return Ok(t);
        }
        let d = self.fresh();
        Ok(self.push_ins(Ins::Widen { dst: d, src: t, to }, Kind::Dec, to))
    }

    fn kind_of(&self, t: Tmp) -> Kind {
        self.kinds[t as usize]
    }
    fn scale_of(&self, t: Tmp) -> u8 {
        self.scales[t as usize]
    }
    /// Dims simbólicas del temporal matriz `t` (fila o cero si se desconoce).
    fn mat_dims_of(&self, t: Tmp) -> abada_domain::dims::DimExpr {
        self.mat_dims
            .get(&t)
            .map(|(r, _)| r.clone())
            .unwrap_or_else(|| abada_domain::dims::DimExpr::konst(0))
    }
    /// Par de dims simbólicas del temporal matriz `t`.
    fn mat_dims_pair(&self, t: Tmp) -> Option<(abada_domain::dims::DimExpr, abada_domain::dims::DimExpr)> {
        self.mat_dims.get(&t).cloned()
    }

    fn expr(&mut self, e: &Expr) -> Result<Tmp, String> {
        match &e.kind {
            // RFC-0006 fase A: los cuantificadores viven SOLO en los
            // contratos (propiedades/ensures — el terreno del checker);
            // no son ejecutables y la bajada los rechaza honestamente.
            ExprKind::All { .. } | ExprKind::Exists { .. } => {
                Err("los cuantificadores all/exists son contratos, no expresiones ejecutables".to_string())
            }
            ExprKind::Literal(lit, _suffix) => Ok(self.const_tmp(lit.m, lit.s)),
            ExprKind::FLit { v, width, suffix: _ } => {
                let d = self.fresh();
                let k = if *width == 32 { Kind::F32 } else { Kind::F64 };
                // f32 guarda SUS bits (u64 contenedor); f64 los suyos.
                let bits = if *width == 32 { (*v as f32).to_bits() as u64 } else { v.to_bits() };
                Ok(self.push_ins(Ins::FLit { dst: d, bits, width: *width }, k, 0))
            }
            // M12 (O-5): literal de frontera — `const char *` en el IR.
            ExprKind::StrLit(text) => {
                let d = self.fresh();
                Ok(self.push_ins(Ins::StrLit { dst: d, text: text.clone() }, Kind::Str, 0))
            }
            // M50: literal de carácter — UN byte exacto (`unsigned char`).
            ExprKind::CharLit(b) => {
                let d = self.fresh();
                Ok(self.push_ins(Ins::CharLit { dst: d, byte: *b }, Kind::Char, 0))
            }
            ExprKind::Ident(n) => {
                if let Some(slot) = self.vars.get(n) {
                    return Ok(slot.tmp);
                }
                let cv = self.consts.iter().find(|(cn, _)| cn == n).map(|(_, v)| (v.m, v.s));
                if let Some((m, s)) = cv {
                    return Ok(self.const_tmp(m, s));
                }
                Err(format!("identificador desconocido en la bajada: {}", n))
            }
            ExprKind::Iv { lo, hi } => {
                let a = self.expr(lo)?;
                let b = self.expr(hi)?;
                // La escala del intervalo es la mayor de las escalas (el
                // alineamiento es ensanchamiento exacto, §3.7).
                let s = self.scale_of(a).max(self.scale_of(b));
                let d = self.fresh();
                Ok(self.push_ins(Ins::IvNew { dst: d, lo: a, hi: b, s }, Kind::Iv, s))
            }
            ExprKind::Neg(x) => {
                let a = self.expr(x)?;
                let d = self.fresh();
                let k = self.kind_of(a);
                let s = self.scale_of(a);
                if k == Kind::Iv {
                    return Ok(self.push_ins(Ins::IvNeg { dst: d, src: a }, Kind::Iv, s));
                }
                let k = if k == Kind::F64 || k == Kind::F32 { k } else { Kind::Dec };
                Ok(self.push_ins(Ins::Neg { dst: d, src: a }, k, s))
            }
            ExprKind::And(..) | ExprKind::Or(..) | ExprKind::Not(..) => {
                Err("operadores booleanos no verificados en M0/M1".into())
            }
            ExprKind::Bin { op, lhs, rhs } => {
                let a = self.expr(lhs)?;
                let b = self.expr(rhs)?;
                let d = self.fresh();
                let ka = self.kind_of(a);
                let kb = self.kind_of(b);
                // M43: aritmética de intervalos hacia afuera (infer garantizó
                // la forma y la adimensionalidad de los extremos).
                if ka == Kind::Iv || kb == Kind::Iv {
                    let ivop = match op {
                        BinOp::Add => IvOp::Add,
                        BinOp::Sub => IvOp::Sub,
                        BinOp::Mul => IvOp::Mul,
                        _ => return Err("operación no soportada sobre intervalos".into()),
                    };
                    let s = match ivop {
                        IvOp::Mul => self.scale_of(a) + self.scale_of(b),
                        _ => self.scale_of(a).max(self.scale_of(b)),
                    };
                    return Ok(self.push_ins(Ins::IvBin { dst: d, op: ivop, lhs: a, rhs: b }, Kind::Iv, s));
                }
                let mat = ka == Kind::Mat || kb == Kind::Mat;
                let fmat = ka == Kind::MatF64 || kb == Kind::MatF64;
                // Universo flotante (M4): la división `/` es FDiv (E0601 si
                // el divisor es 0 en runtime); en Exact sigue prohibida (R3).
                let fscal = ka == Kind::F64 || ka == Kind::F32 || kb == Kind::F64 || kb == Kind::F32;
                if *op == BinOp::Div && !fscal {
                    return Err("`/` prohibido (R3) — el checker debió rechazarlo".into());
                }
                let ins = match op {
                    BinOp::Add => Ins::Add { dst: d, lhs: a, rhs: b },
                    BinOp::Sub => Ins::Sub { dst: d, lhs: a, rhs: b },
                    BinOp::Mul => Ins::Mul { dst: d, lhs: a, rhs: b },
                    BinOp::Hadamard => Ins::Hadamard { dst: d, lhs: a, rhs: b },
                    BinOp::Div => Ins::FDiv { dst: d, lhs: a, rhs: b },
                };
                // Escala/kind de resultado (el runtime lo confirma por valor;
                // la anotación sirve al backend C).
                let s = match op {
                    BinOp::Add | BinOp::Sub | BinOp::Div => self.scale_of(a).max(self.scale_of(b)),
                    BinOp::Mul | BinOp::Hadamard => self.scale_of(a) + self.scale_of(b),
                };
                if mat || fmat {
                    let konst0 = abada_domain::dims::DimExpr::konst(0);
                    let (ra, ca) = self.mat_dims_pair(a).unwrap_or((konst0.clone(), konst0.clone()));
                    let dims = match op {
                        BinOp::Mul => {
                            let (_, cb) = self
                                .mat_dims_pair(b)
                                .unwrap_or((konst0.clone(), konst0));
                            (ra, cb)
                        }
                        _ => (ra, ca), // elementwise conserva dims del lhs
                    };
                    self.mat_dims.insert(d, dims);
                }
                let kind = if fmat {
                    Kind::MatF64
                } else if fscal {
                    if ka == Kind::F64 || ka == Kind::F32 { ka } else { kb }
                } else if mat {
                    Kind::Mat
                } else {
                    Kind::Dec
                };
                Ok(self.push_ins(ins, kind, s))
            }
            ExprKind::Pow { base, exp } => {
                let a = self.expr(base)?;
                let d = self.fresh();
                let s = self.scale_of(a) * (*exp as u8).min(3);
                Ok(self.push_ins(Ins::Pow { dst: d, base: a, exp: *exp }, Kind::Dec, s))
            }
            ExprKind::Call { func, generics, args } => self.lower_call(func, generics, args),
            ExprKind::Method { recv, name, .. } => {
                if name != "valor" {
                    return Err(format!("método desconocido en la bajada: {}", name));
                }
                let a = self.expr(recv)?;
                let d = self.fresh();
                let s = self.scale_of(a);
                Ok(self.push_ins(Ins::FuenteVal { dst: d, src: a }, Kind::Dec, s))
            }
            ExprKind::Index { recv, row, col } => {
                let a = self.expr(recv)?;
                let r = self.coord(row)?;
                let c = self.coord(col)?;
                let d = self.fresh();
                let s = self.scale_of(a);
                // Elemento de matriz flotante → F64 (MatF64 en el IR M4).
                let k = if self.kind_of(a) == Kind::MatF64 { Kind::F64 } else { Kind::Dec };
                Ok(self.push_ins(Ins::Index { dst: d, src: a, row: r, col: c }, k, s))
            }
            ExprKind::Attr { recv, name, args } => self.lower_attr(recv, *name, args),
            ExprKind::Checked(inner) => {
                let a = self.expr(inner)?;
                self.emit_checked(a)
            }
            ExprKind::Saturate(inner) => {
                let a = self.expr(inner)?;
                self.emit_saturate(a)
            }
            ExprKind::Assume(inner) => self.expr(inner), // identidad runtime (obligación en manifiesto)
            ExprKind::Propagate(inner) => {
                let a = self.expr(inner)?;
                let d = self.fresh();
                let s = self.scale_of(a);
                // M16: el kind del dst es el del PAYLOAD (Dec escalar o Mat).
                let k = self.res_payload.get(&a).copied().unwrap_or(Kind::Dec);
                Ok(self.push_ins(Ins::Propagate { dst: d, src: a }, k, s))
            }
            ExprKind::Cmp { op, lhs, rhs } => {
                let a = self.expr(lhs)?;
                let b = self.expr(rhs)?;
                let d = self.fresh();
                if *op == CmpOp::In {
                    return Ok(self.push_ins(Ins::IvIn { dst: d, lhs: a, rhs: b }, Kind::Bool, 0));
                }
                Ok(self.push_ins(Ins::Cmp { dst: d, op: *op, lhs: a, rhs: b }, Kind::Bool, 0))
            }
            ExprKind::MatrixLit(rows) => {
                if rows.is_empty() || rows[0].is_empty() {
                    return Err("matriz literal vacía".into());
                }
                let (r, c) = (rows.len() as u32, rows[0].len() as u32);
                let mut elems = Vec::new();
                let mut elem_scale: Option<u8> = None;
                for row in rows {
                    if row.len() as u32 != c {
                        return Err("filas de longitud desigual".into());
                    }
                    for el in row {
                        let t = self.expr(el)?;
                        let s = self.scale_of(t);
                        match elem_scale {
                            None => elem_scale = Some(s),
                            Some(prev) if prev != s => {
                                return Err("elementos de matriz literal con escalas distintas no soportados en el IR M2".into())
                            }
                            _ => {}
                        }
                        elems.push(t);
                    }
                }
                let d = self.fresh();
                let s = elem_scale.unwrap_or(0);
                self.mat_dims
                    .insert(d, (abada_domain::dims::DimExpr::konst(r as i64), abada_domain::dims::DimExpr::konst(c as i64)));
                let k = if self.kind_of(elems[0]) == Kind::F64 || self.kind_of(elems[0]) == Kind::F32 {
                    Kind::MatF64
                } else {
                    Kind::Mat
                };
                Ok(self.push_ins(Ins::MatLit { dst: d, rows: r, cols: c, elems }, k, s))
            }
            ExprKind::True => {
                let d = self.fresh();
                Ok(self.push_ins(Ins::BoolConst { dst: d, v: true }, Kind::Bool, 0))
            }
            ExprKind::False => {
                let d = self.fresh();
                Ok(self.push_ins(Ins::BoolConst { dst: d, v: false }, Kind::Bool, 0))
            }
        }
    }

    fn lower_call(&mut self, func: &str, generics: &[i64], args: &[Expr]) -> Result<Tmp, String> {
        match func {
            // M30 — I/O de datos estructurada: `leer_csv<D, F>("ruta", R, C)`.
            // La ruta y las dims son CONSTANTES de compilación (el checker
            // solo acepta literales); el intérprete y el C emitido leen el
            // archivo en runtime con el MISMO parser exacto (espejo).
            "leer_csv" => {
                if generics.len() != 2 {
                    return Err("leer_csv exige los genéricos <D, F> del elemento".into());
                }
                if args.len() != 3 {
                    return Err("leer_csv exige (ruta, filas, columnas)".into());
                }
                let path = match &args[0].kind {
                    ExprKind::StrLit(s) => s.clone(),
                    _ => return Err("la ruta debe ser un literal de cadena".into()),
                };
                let dim = |e: &Expr| -> Result<i64, String> {
                    match &e.kind {
                        ExprKind::Literal(l, None) if l.s == 0 && l.m >= 1 && l.m <= 4096 => {
                            Ok(l.m as i64)
                        }
                        _ => Err("las dimensiones deben ser literales enteros (1..4096)".into()),
                    }
                };
                let r = dim(&args[1])?;
                let c = dim(&args[2])?;
                let d = self.fresh();
                Ok(self.push_ins(
                    Ins::LeerCsv {
                        dst: d,
                        path,
                        rows: r,
                        cols: c,
                        digits: generics[0] as u8,
                        scale: generics[1] as u8,
                    },
                    Kind::Mat,
                    generics[1] as u8,
                ))
            }
            "sum" => {
                if args.len() != 1 {
                    return Err("sum exige 1 argumento".into());
                }
                let a = self.expr(&args[0])?;
                let d = self.fresh();
                let s = self.scale_of(a);
                // sum sobre matriz flotante (MatF64) → F64 (reducción
                // ascendente); sobre matriz exacta → Dec.
                let k = if self.kind_of(a) == Kind::MatF64 { Kind::F64 } else { Kind::Dec };
                Ok(self.push_ins(Ins::Sum { dst: d, src: a }, k, s))
            }
            "dot" => {
                // M14: azúcar — Hadamard + sum (sin IR nuevo).
                if args.len() != 2 {
                    return Err("dot exige 2 argumentos".into());
                }
                let a = self.expr(&args[0])?;
                let b = self.expr(&args[1])?;
                let h = self.fresh();
                let (kh, sh) = if self.kind_of(a) == Kind::MatF64 {
                    (Kind::MatF64, 0)
                } else {
                    (Kind::Mat, self.scale_of(a) + self.scale_of(b))
                };
                self.push_ins(Ins::Hadamard { dst: h, lhs: a, rhs: b }, kh, sh);
                let d = self.fresh();
                if kh == Kind::MatF64 {
                    Ok(self.push_ins(Ins::Sum { dst: d, src: h }, Kind::F64, 0))
                } else {
                    Ok(self.push_ins(Ins::Sum { dst: d, src: h }, Kind::Dec, sh))
                }
            }
            "sum_axis" => {
                // M14: reducción por eje — eje 0 → fila 1×C, eje 1 → columna R×1.
                if args.len() != 2 {
                    return Err("sum_axis(m, eje) exige 2 argumentos".into());
                }
                let a = self.expr(&args[0])?;
                let axis: u8 = match &args[1].kind {
                    ExprKind::Literal(l, _) if l.s == 0 && (l.m == 0 || l.m == 1) => {
                        if l.m == 0 { 0 } else { 1 }
                    }
                    _ => return Err("el eje de sum_axis debe ser el literal 0 o 1".into()),
                };
                let d = self.fresh();
                let k = if self.kind_of(a) == Kind::MatF64 { Kind::MatF64 } else { Kind::Mat };
                let konst1 = abada_domain::dims::DimExpr::konst(1);
                if let Some((r, c)) = self.mat_dims.get(&a).cloned() {
                    let shape = if axis == 0 { (konst1, c) } else { (r, konst1) };
                    self.mat_dims.insert(d, shape);
                }
                let s = self.scale_of(a);
                Ok(self.push_ins(Ins::SumAxis { dst: d, src: a, axis }, k, s))
            }
            "sqrt" | "exp" | "ln" | "sin" | "cos" | "tan" | "asin" | "acos" => {
                // M14/M18: matemática Approx de 1 argumento — 0=sqrt 1=exp
                // 2=ln 3=sin 4=cos 5=abs 6=tan 7=asin 8=acos.
                if args.len() != 1 {
                    return Err(format!("{} exige 1 argumento", func).into());
                }
                let a = self.expr(&args[0])?;
                let k = self.kind_of(a);
                if k != Kind::F64 && k != Kind::F32 {
                    return Err(format!("{} solo aplica a flotantes (universo Approx)", func).into());
                }
                let which: u8 = match func {
                    "sqrt" => 0,
                    "exp" => 1,
                    "ln" => 2,
                    "sin" => 3,
                    "cos" => 4,
                    "tan" => 6,
                    "asin" => 7,
                    _ => 8,
                };
                let d = self.fresh();
                Ok(self.push_ins(Ins::MathFn { dst: d, src: a, which }, k, 0))
            }
            "atan2" | "pow" | "hypot" => {
                // M18: matemática Approx de DOS argumentos — 9=atan2 10=pow
                // 11=hypot. El ancho resultante es F32 solo si AMBOS son F32
                // (promoción honesta a f64 en la mezcla — E0701 no aplica
                // aquí: la llamada es una frontera de promoción explícita).
                if args.len() != 2 {
                    return Err(format!("{} exige 2 argumentos", func).into());
                }
                let a = self.expr(&args[0])?;
                let b = self.expr(&args[1])?;
                let ka = self.kind_of(a);
                let kb = self.kind_of(b);
                if (ka != Kind::F64 && ka != Kind::F32) || (kb != Kind::F64 && kb != Kind::F32) {
                    return Err(format!("{} solo aplica a flotantes (universo Approx)", func).into());
                }
                let which: u8 = match func {
                    "atan2" => 9,
                    "pow" => 10,
                    _ => 11,
                };
                let k = if ka == Kind::F32 && kb == Kind::F32 { Kind::F32 } else { Kind::F64 };
                let d = self.fresh();
                Ok(self.push_ins(Ins::MathFn2 { dst: d, a, b, which }, k, 0))
            }
            "checked" => {
                let a = self.one_arg(func, args)?;
                self.emit_checked(a)
            }
            "saturate" => {
                let a = self.one_arg(func, args)?;
                self.emit_saturate(a)
            }
            "assume" => {
                let a = self.one_arg(func, args)?;
                Ok(a) // identidad runtime
            }
            "approx" => {
                let a = self.one_arg(func, args)?;
                let d = self.fresh();
                let k = if self.kind_of(a) == Kind::Mat { Kind::MatF64 } else { Kind::F64 };
                Ok(self.push_ins(Ins::ToF { dst: d, src: a, width: 64 }, k, 0))
            }
            // M11 — Dim→valor: la dim REAL se materializa como Decimal
            // exacto escala 0 (el checker demostró lo ≥ 1 con la cota).
            "rows" | "cols" => {
                let a = self.one_arg(func, args)?;
                let d = self.fresh();
                let ins = if func == "rows" {
                    Ins::RowsOf { dst: d, src: a }
                } else {
                    Ins::ColsOf { dst: d, src: a }
                };
                Ok(self.push_ins(ins, Kind::Dec, 0))
            }
            "exact_checked" => {
                if args.len() != 1 || generics.len() != 2 {
                    return Err("exact_checked<P, F>(e) exige 2 genéricos y 1 argumento".into());
                }
                let a = self.one_arg(func, args)?;
                let d = self.fresh();
                Ok(self.push_ins(
                    Ins::ToExact { dst: d, src: a, p: generics[0] as u8, f: generics[1] as u8 },
                    Kind::Res,
                    generics[1] as u8,
                ))
            }
            "texto" => {
                // M48: composición de texto EXACTA — los args se bajan
                // COMPLETOS (ya verificados por el checker) y el resultado
                // es una cadena de frontera (Kind::Str).
                let mut ts = Vec::new();
                for a in args {
                    ts.push(self.expr(a)?);
                }
                let d = self.fresh();
                Ok(self.push_ins(Ins::Texto { dst: d, args: ts }, Kind::Str, 0))
            }
            // M50: el texto EXACTO se puede medir — una instrucción por
            // builtin (el checker ya veredictó los tipos y las cotas).
            "largo" | "byte" | "char" | "codigo" => match func {
                "largo" => {
                    let a = self.expr(&args[0])?;
                    let d = self.fresh();
                    Ok(self.push_ins(Ins::Largo { dst: d, src: a }, Kind::Dec, 0))
                }
                "byte" => {
                    let a = self.expr(&args[0])?;
                    let i = self.expr(&args[1])?;
                    let d = self.fresh();
                    Ok(self.push_ins(Ins::ByteAt { dst: d, src: a, idx: i }, Kind::Char, 0))
                }
                "char" => {
                    let a = self.expr(&args[0])?;
                    let d = self.fresh();
                    Ok(self.push_ins(Ins::CharOf { dst: d, src: a }, Kind::Char, 0))
                }
                _ => {
                    let a = self.expr(&args[0])?;
                    let d = self.fresh();
                    Ok(self.push_ins(Ins::Codigo { dst: d, src: a }, Kind::Dec, 0))
                }
            },
            _ => {
                if self.env.fns.get(func).is_none() {
                    return Err(format!("función desconocida en la bajada: {}", func));
                }
                let mut at = Vec::new();
                for a in args {
                    at.push(self.expr(a)?);
                }
                let d = self.fresh();
                let (rk, s) = {
                    let info = self.env.fns.get(func).unwrap();
                    ret_info(&info.ret)?
                };
                let k = match rk {
                    RetKind::Mat => Kind::Mat,
                    RetKind::ScalarBool => Kind::Bool,
                    RetKind::ResScalar => Kind::Res,
                    RetKind::ResMat => {
                        self.res_payload.insert(d, Kind::Mat);
                        Kind::Res
                    }
                    RetKind::ScalarIv => Kind::Iv,
                    RetKind::ScalarStr => Kind::Str,
                    RetKind::ScalarF64 => Kind::F64,
                    RetKind::ScalarF32 => Kind::F32,
                    _ => Kind::Dec,
                };
                // Dims del retorno de la llamada: liga los genéricos del callee
                // a los dims reales de los argumentos o a los explícitos.
                if k == Kind::Mat {
                    let gen_names: Vec<String> = {
                        let info = self.env.fns.get(func).ok_or_else(|| {
                            format!("llamada a función sin firma en el entorno: {}", func)
                        })?;
                        info.generics.iter().map(|g| g.name.clone()).collect()
                    };
                    let mut binds: BTreeMap<String, abada_domain::dims::DimExpr> = BTreeMap::new();
                    for g in &gen_names {
                        let mut sym: Option<abada_domain::dims::DimExpr> = None;
                        for (idx, (_pn, pt)) in self
                            .env
                            .fns
                            .get(func)
                            .ok_or_else(|| format!("llamada a función sin firma en el entorno: {}", func))?
                            .params
                            .iter()
                            .enumerate()
                        {
                            if let ResolvedType::Mat { rows, cols, .. } = pt {
                                if rows.is_bare_param(g) {
                                    sym = Some(self.mat_dims_of(at[idx]));
                                    break;
                                }
                                if cols.is_bare_param(g) {
                                    let (_, c) = self.mat_dims_pair(at[idx]).unwrap_or_else(|| (rows.clone(), cols.clone()));
                                    sym = Some(c);
                                    break;
                                }
                            }
                        }
                        binds.insert(g.clone(), sym.unwrap_or_else(|| abada_domain::dims::DimExpr::param(g)));
                    }
                    let (rr, rc) = {
                        let info = self.env.fns.get(func).ok_or_else(|| {
                            format!("llamada a función sin firma en el entorno: {}", func)
                        })?;
                        (info.ret_rows_marker(), info.ret_cols_marker())
                    };
                    if let (Some(rr), Some(rc)) = (rr, rc) {
                        self.mat_dims.insert(d, (subst_dims(&rr, &binds), subst_dims(&rc, &binds)));
                    }
                }
                Ok(self.push_ins(Ins::Call { dst: Some(d), func: func.to_string(), args: at, generics: generics.to_vec() }, k, s))
            }
        }
    }

    fn one_arg(&mut self, func: &str, args: &[Expr]) -> Result<Tmp, String> {
        if args.len() != 1 {
            return Err(format!("{} exige exactamente 1 argumento", func));
        }
        self.expr(&args[0])
    }

    fn emit_checked(&mut self, a: Tmp) -> Result<Tmp, String> {
        let (lo, hi, st) = match self.checked_override {
            Some(t) => t,
            None => self.checked_target("checked")?,
        };
        let d = self.fresh();
        let s = self.scale_of(a);
        if self.kind_of(a) == Kind::Mat {
            self.res_payload.insert(d, Kind::Mat);
        }
        Ok(self.push_ins(Ins::Checked { dst: d, src: a, lo, hi, s_t: st }, Kind::Res, st.max(s)))
    }

    fn emit_saturate(&mut self, a: Tmp) -> Result<Tmp, String> {
        let (lo, hi, st) = self.checked_target("saturate")?;
        let d = self.fresh();
        let s = self.scale_of(a);
        Ok(self.push_ins(Ins::Saturate { dst: d, src: a, lo, hi, s_t: st }, Kind::Dec, st.max(s)))
    }

    /// M45: la bajada de `f'deriv(p, v1, …, vn)` — MISMA construcción que
    /// el checker (abada-lang::deriv es la única fuente): el checker ya
    /// aceptó la expansión, así que aquí solo se reconstruye y se baja con
    /// el machinery estándar. El espejo checker/bajada de SIEMPRE.
    fn lower_deriv(
        &mut self,
        recv: &Expr,
        args: &[Expr],
    ) -> Result<Tmp, String> {
        let fname = match &recv.kind {
            ExprKind::Ident(s) => s.clone(),
            _ => return Err("'deriv aplica a una función local por nombre: f'deriv(p, v1, …, vn)".into()),
        };
        let (pterms, body) = match self.env.fns.get(&fname) {
            Some(f) => {
                let mut pt = Vec::new();
                for (pn, prt) in &f.params {
                    match prt {
                        ResolvedType::Dec(i) => pt.push((pn.clone(), i.ty.unit.terms())),
                        _ => {
                            return Err(format!(
                                "el modelo {} tiene el parámetro `{}` no-Decimal (el checker debió rechazarlo)",
                                fname, pn
                            ))
                        }
                    }
                }
                (pt, f.body.clone())
            }
            None => return Err(format!("función local desconocida: {} (el checker debió rechazarlo)", fname)),
        };
        let body = body
            .ok_or_else(|| format!("el cuerpo de {} no es un modelo derivable (el checker debió rechazarlo)", fname))?;
        let target = match args.first().map(|a| &a.kind) {
            Some(ExprKind::Ident(s)) => s.clone(),
            _ => return Err("el PRIMER argumento de 'deriv es el nombre del parámetro".into()),
        };
        let expr = abada_lang::deriv::derivar(&pterms, &body, &args[1..], &target)
            .map_err(|e| format!("'deriv: {}", match e {
                abada_lang::deriv::DerivErr::Dirigida(m) => m,
                abada_lang::deriv::DerivErr::Op(m) => m,
            }))?;
        self.expr(&expr)
    }

    fn lower_attr(
        &mut self,
        recv: &Expr,
        name: abada_lang::ast::AttrName,
        args: &[Expr],
    ) -> Result<Tmp, String> {
        use abada_lang::ast::AttrName as A;
        if matches!(name, A::Deriv) {
            return self.lower_deriv(recv, args);
        }
        let a = self.expr(recv)?;
        let d = self.fresh();
        let s0 = self.scale_of(a);
        match name {
            A::Round => {
                if args.len() != 2 {
                    return Err("'round(F, modo) exige 2 argumentos".into());
                }
                let f = self.attr_f(&args[0])?;
                let mode = self.attr_mode(&args[1])?;
                let k = if self.kind_of(a) == Kind::Mat { Kind::Mat } else { Kind::Dec };
                Ok(self.push_ins(Ins::RoundMode { dst: d, src: a, f, mode }, k, f))
            }
            A::Div => {
                // M43: división de intervalos con escala explícita (hacia afuera).
                if self.kind_of(a) == Kind::Iv {
                    if args.len() != 2 {
                        return Err("'div(r2, F) sobre intervalos exige 2 argumentos".into());
                    }
                    let y = self.expr(&args[0])?;
                    let f = self.attr_f(&args[1])?;
                    return Ok(self.push_ins(Ins::IvDiv { dst: d, lhs: a, rhs: y, f }, Kind::Iv, f));
                }
                if args.len() != 3 {
                    return Err("'div(y, F, modo) exige 3 argumentos".into());
                }
                let y = self.expr(&args[0])?;
                let f = self.attr_f(&args[1])?;
                let mode = self.attr_mode(&args[2])?;
                let k = if self.kind_of(a) == Kind::Mat { Kind::Mat } else { Kind::Dec };
                Ok(self.push_ins(Ins::DivMode { dst: d, lhs: a, rhs: y, f, mode }, k, f))
            }
            A::Sqrt => {
                // M17: raíz exacta correctamente redondeada (elemento a
                // elemento en matrices, espejo de 'round).
                if args.len() != 2 {
                    return Err("'sqrt(F, modo) exige 2 argumentos".into());
                }
                let f = self.attr_f(&args[0])?;
                let mode = self.attr_mode(&args[1])?;
                let k = if self.kind_of(a) == Kind::Mat { Kind::Mat } else { Kind::Dec };
                Ok(self.push_ins(Ins::SqrtMode { dst: d, src: a, f, mode }, k, f))
            }
            A::Nroot => {
                // M19: raíz N-ésima exacta (elemento a elemento en
                // matrices, espejo de 'sqrt). Grado n ∈ [2, 255] (el
                // presupuesto de dígitos acota nF ≤ 76 en la práctica).
                if args.len() != 3 {
                    return Err("'nroot(n, F, modo) exige 3 argumentos".into());
                }
                let n = self.attr_f(&args[0])?;
                if n < 2 {
                    return Err("'nroot exige grado n ≥ 2".into());
                }
                let f = self.attr_f(&args[1])?;
                let mode = self.attr_mode(&args[2])?;
                let k = if self.kind_of(a) == Kind::Mat { Kind::Mat } else { Kind::Dec };
                Ok(self.push_ins(Ins::NrootMode { dst: d, src: a, n, f, mode }, k, f))
            }
            A::Mod => {
                // M13 (O-4): módulo Ada exacto, solo escalares Exact.
                if args.len() != 1 {
                    return Err("'mod(m) exige 1 argumento".into());
                }
                if self.kind_of(a) == Kind::Mat || self.kind_of(a) == Kind::MatF64 {
                    return Err("'mod sobre matrices no soportado en M13".into());
                }
                let y = self.expr(&args[0])?;
                if self.kind_of(y) == Kind::Mat || self.kind_of(y) == Kind::MatF64 {
                    return Err("'mod exige divisor escalar (M13)".into());
                }
                let s = s0.max(self.scale_of(y));
                Ok(self.push_ins(Ins::Mod { dst: d, lhs: a, rhs: y }, Kind::Dec, s))
            }
            A::Abs => {
                let ka = self.kind_of(a);
                if ka == Kind::F64 || ka == Kind::F32 {
                    // M14: 'abs flotante vía MathFn (fabs/fabsf en C).
                    return Ok(self.push_ins(Ins::MathFn { dst: d, src: a, which: 5 }, ka, 0));
                }
                let k = if ka == Kind::Mat { Kind::Mat } else { Kind::Dec };
                Ok(self.push_ins(Ins::Abs { dst: d, src: a }, k, s0))
            }
            A::Transpose => {
                if let Some((r, c)) = self.mat_dims.get(&a).cloned() {
                    self.mat_dims.insert(d, (c, r));
                }
                let k = if self.kind_of(a) == Kind::MatF64 { Kind::MatF64 } else { Kind::Mat };
                Ok(self.push_ins(Ins::Transpose { dst: d, src: a }, k, s0))
            }
            A::Lo | A::Hi => {
                // M43: proyección de extremos — decimal a la escala común.
                return Ok(self.push_ins(
                    Ins::IvProj { dst: d, src: a, hi_bound: matches!(name, A::Hi) },
                    Kind::Dec,
                    s0,
                ));
            }
            A::Width => {
                // M43: ancho exacto hi − lo.
                return Ok(self.push_ins(Ins::IvWidth { dst: d, src: a }, Kind::Dec, s0));
            }
            A::Deriv => unreachable!("'deriv se despacha en lower_deriv (M45)"),
        }
    }

    /// F de `'round`/`'div`: literal de valor entero (el checker ya validó).
    fn attr_f(&mut self, e: &Expr) -> Result<u8, String> {
        match &e.kind {
            ExprKind::Literal(l, _) => {
                if l.s == 0 {
                    Ok(u8::try_from(l.m.abs()).map_err(|_| "F excede u8")?)
                } else {
                    let p = super::kernel::p10(l.s as u32).ok_or("escala de F fuera de rango")?;
                    if l.m % p != 0 {
                        return Err(format!("F debe ser entero, obtuve {}", super::kernel::fmt_dec(l.m, l.s)));
                    }
                    u8::try_from((l.m / p).abs()).map_err(|e| format!("F excede u8: {}", e))
                }
            }
            _ => Err("F debe ser un literal entero".into()),
        }
    }

    fn attr_mode(&self, e: &Expr) -> Result<super::RMode, String> {
        match &e.kind {
            ExprKind::Ident(s) => super::RMode::from_id(s).ok_or_else(|| format!("modo desconocido: {}", s)),
            _ => Err("modo debe ser un identificador".into()),
        }
    }

    /// Coordenada de índice: literal entero o variable de bucle (Kind::Int).
    fn coord(&mut self, e: &Expr) -> Result<Tmp, String> {
        match &e.kind {
            ExprKind::Literal(l, _) => {
                let v = if l.s == 0 {
                    l.m
                } else {
                    let p = super::kernel::p10(l.s as u32).ok_or("escala de índice fuera de rango")?;
                    if l.m % p != 0 {
                        return Err("índice no entero".into());
                    }
                    l.m / p
                };
                let v = i64::try_from(v).map_err(|_| "índice excede i64")?;
                Ok(self.int_tmp(v))
            }
            _ => {
                let t = self.expr(e)?;
                if self.kind_of(t) == Kind::Int {
                    return Ok(t);
                }
                // M17: índice demostrado Dec escala-0 (var, lit±bucle,
                // (n+1)'div(2,0,floor)…) → conversión explícita a Int.
                if self.kind_of(t) == Kind::Dec && self.scale_of(t) == 0 {
                    let d = self.fresh();
                    return Ok(self.push_ins(Ins::ToInt { dst: d, src: t }, Kind::Int, 0));
                }
                Err("índice no entero en la bajada".into())
            }
        }
    }
}

/// Sustitución SIMBÓLICA de dims: `binds[p]` puede ser otra expresión lineal
/// (`DimExpr::substitute` solo acepta constantes).
fn subst_dims(e: &abada_domain::dims::DimExpr, binds: &BTreeMap<String, abada_domain::dims::DimExpr>) -> abada_domain::dims::DimExpr {
    use abada_domain::dims::DimExpr;
    let mut out = DimExpr::konst(e.constant);
    for (k, c) in &e.coeffs {
        let sym = binds.get(k).cloned().unwrap_or_else(|| DimExpr::param(k));
        out = out.add(&sym.scaled(*c));
    }
    out
}
