//! Orquestación del checker (RFC-0001 §4, bloque 2): módulo → entorno →
//! funciones → sentencias. Acumula diagnósticos y el manifiesto de
//! conversiones exactas registradas (P2/R6).

use std::collections::BTreeMap;

use abada_domain::diag::Diagnostic;
use abada_domain::interval::Interval;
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
    CallSite(Vec<(Interval, u8)>, Option<(Interval, u8)>),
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
        Err(d) => return CheckOutcome { ok: false, diags: vec![d], notes: Vec::new(), assumes: Vec::new(), undischarged_call_obligations: Vec::new() },
    };
    check_with_env(m, env, prove)
}

/// M6 — verifica el módulo principal con las firmas EXPORTADAS de los
/// módulos importados inyectadas en su entorno (comparación estructural).
pub fn check_project(main: &Module, deps: &[&Module], prove: bool) -> CheckOutcome {
    let mut env = match Env::build(main) {
        Ok(e) => e,
        Err(d) => return CheckOutcome { ok: false, diags: vec![d], notes: Vec::new(), assumes: Vec::new(), undischarged_call_obligations: Vec::new() },
    };
    for dep in deps {
        match Env::build(dep) {
            Ok(e) => crate::env::inject_external(&mut env, &e),
            Err(d) => return CheckOutcome { ok: false, diags: vec![d], notes: Vec::new(), assumes: Vec::new(), undischarged_call_obligations: Vec::new() },
        }
    }
    check_with_env(main, env, prove)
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

fn check_with_env(m: &Module, env: Env, prove: bool) -> CheckOutcome {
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
    CheckOutcome { ok: diags.is_empty(), diags, notes, assumes, undischarged_call_obligations }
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
    for stmt in &f.body {
        ctx.exec_stmt(stmt)?;
    }
    Ok(())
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
                        self.locals.insert(name.clone(), Local::Typed(rt, false, iv));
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
                self.locals.insert(name.clone(), Local::Typed(rt, true, propagated));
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
                self.locals.insert(name.clone(), Local::Typed(rt, true, new_iv.intersect(decl_iv)));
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
                for inner in body {
                    self.exec_stmt(inner)?;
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
                for s in then_body {
                    self.exec_stmt(s)?;
                }
                for s in else_body {
                    self.exec_stmt(s)?;
                }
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
                }
                for inner in body {
                    self.exec_stmt(inner)?;
                }
                // Post-bucle: los mutados conservan SOLO el rango declarado
                // (sin conteo demostrable, el estrechamiento no es sound).
                for (n, t) in &snap {
                    self.locals.insert(n.clone(), Local::Typed(t.clone(), true, declared_interval(t)));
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
        let mut call_intervals: std::vec::IntoIter<(Interval, u8)> = match &mode {
            EnsuresModo::Signature => Vec::new().into_iter(),
            EnsuresModo::CallSite(bindings_ivs, _) => bindings_ivs.clone().into_iter(),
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
        } else if let EnsuresModo::CallSite(_, r) = &mode {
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
                let sig = self
                    .infer(ae)
                    .map_err(|d| d.with_context(self.ctx(&format!("ensures {}", item.prop))))?;
                    match sig {
                        Sig::Val(v) => (v.num.interval, v.num.scale),
                        // El universo Approx no se descarga por intervalos exactos (M34).
                        _ => {
                            *counterexample = format!("universo Approx no descargable · cuerpo: {}", item.body.show());
                            return Ok(EnsuresVeredicto::NotProven);
                        }
                    }
            } else {
                match call_intervals.next() {
                    Some(p) => p,
                    None => {
                        *counterexample = format!("sin enlace completo de argumentos · cuerpo: {}", item.body.show());
                        return Ok(EnsuresVeredicto::NotProven);
                    }
                }
            };
            bound_params.push((pn.clone(), iv, sc));
            saved_bindings.push((pn.clone(), self.locals.insert(pn.clone(), Local::Typed(pt.clone(), false, iv))));
        }
        // 2. Decidir el cuerpo (comparación o combinación booleana — M49).
        //    AND: ambos lados demostrables; OR: al menos uno (SOUND: si P
        //    vale en todos los estados, P∨Q también); NOT: el opuesto. La
        //    inferencia del cuerpo valida que TODO es Boolean.
        let verdict = match self.prove_bool(&item.body) {
            Some(true) => EnsuresVeredicto::Proven,
            _ => EnsuresVeredicto::NotProven,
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
            let parts: Vec<String> = bound_params
                .iter()
                .map(|(n, iv, s)| format!("{} ∈ [{} .. {}]", n, crate::infer::fmt_val(iv.lo, *s), crate::infer::fmt_val(iv.hi, *s)))
                .collect();
            *counterexample = format!("argumentos: {} · cuerpo: {}", parts.join(", "), item.body.show());
        }
        Ok(verdict)
    }

    /// Demuestra `lhs op rhs` con intervalos exactos: calcula el intervalo de
    /// `lhs − rhs` alineado a la escala máxima y contrasta contra 0.
    /// M49: decisión booleana recursiva para cuerpos de propiedad con
    /// and/or/not — AND exige ambos, OR basta con uno (sound con intervalos
    /// conservadores), NOT niega. Cmp cae al solver de intervalos (M34).
    fn prove_bool(&mut self, e: &Expr) -> Option<bool> {
        use abada_lang::ast::ExprKind as E;
        match &e.kind {
            E::Cmp { op, lhs, rhs } => {
                if !matches!(self.infer(e), Ok(Sig::Bool)) {
                    return None;
                }
                self.prove_cmp(*op, lhs, rhs)
            }
            E::And(a, b) => match (self.prove_bool(a), self.prove_bool(b)) {
                (Some(true), Some(true)) => Some(true),
                (Some(false), _) | (_, Some(false)) => Some(false),
                _ => None,
            },
            E::Or(a, b) => match (self.prove_bool(a), self.prove_bool(b)) {
                (Some(true), _) | (_, Some(true)) => Some(true),
                (Some(false), Some(false)) => Some(false),
                _ => None,
            },
            E::Not(a) => self.prove_bool(a).map(|b| !b),
            E::True => Some(true),
            E::False => Some(false),
            _ => None,
        }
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
        let ia = a.interval.align(a.scale, s)?;
        let ib = b.interval.align(b.scale, s)?;
        let diff = ia.sub(ib)?;
        if matches!(op, C::In) {
            return None; // M43: idem — fuera del solver de propiedades
        }
        Some(match op {
            C::Ge => diff.lo >= 0,
            C::Gt => diff.lo > 0,
            C::Le => diff.hi <= 0,
            C::Lt => diff.hi < 0,
            C::Eq => diff.lo == 0 && diff.hi == 0,
            C::Ne => diff.lo > 0 || diff.hi < 0,
            C::In => unreachable!("`in` descartado por el guard M43"),
        })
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
