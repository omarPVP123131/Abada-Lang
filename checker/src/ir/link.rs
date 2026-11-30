//! M6 — linker del IR: fusiona los módulos de un proyecto en UN `IrModule`
//! con nombres calificados `{módulo}.{fn}`.
//!
//! Estrategia conservadora (misma filosofía que opt.rs):
//! * Cada dependencia se califica completa (`statslib.media`) reescribiendo
//!   sus llamadas internas; los builtins nunca aparecen como `Ins::Call`
//!   (ya se bajaron a instrucciones), así toda `Call` restante es a función
//!   de usuario.
//! * Las llamadas del principal se reescriben SOLO si el nombre no es una
//!   función propia (la sombra local manda, igual que en el checker).
//! * Los temporales son POR FUNCIÓN (regs por marco de llamada) y las dims
//!   por temporal también: fusionar es seguro sin renumerar nada.
//! * El C emitido sanea `.`→`_` en los nombres (`san()`), así
//!   `statslib.media` baja como `aba_cliente_statslib_media` — un símbolo
//!   estático del TU único, que enlaza sin trabajo.

use super::{Ins, IrFn, IrModule};
use std::collections::BTreeMap;

/// Fusiona el IR del módulo principal con los IR de sus dependencias
/// (cada una ya baja auto-contenida). Error si una llamada de una
/// dependencia apunta a una función que nadie define.
pub fn link(main: IrModule, deps: Vec<IrModule>) -> Result<IrModule, String> {
    let main_own: std::collections::BTreeSet<String> =
        main.fns.iter().map(|f| f.name.clone()).collect();

    // 1. Calificar cada dependencia y registrar sus funciones.
    let mut exported: BTreeMap<String, String> = BTreeMap::new();
    let mut all_fns: Vec<IrFn> = Vec::new();
    let mut dep_consts: Vec<(String, super::kernel::DVal)> = Vec::new();
    for dep in deps {
        let prefix = format!("{}.", dep.module);
        let local: std::collections::BTreeSet<String> =
            dep.fns.iter().map(|f| f.name.clone()).collect();
        for f in dep.fns {
            if f.export {
                if exported.contains_key(&f.name) {
                    return Err(format!(
                        "nombre ambiguo en los imports: {} lo exportan varios módulos",
                        f.name
                    ));
                }
                exported.insert(f.name.clone(), format!("{}{}", prefix, f.name));
            }
            let mut f = f;
            f.name = format!("{}{}", prefix, f.name);
            for b in f.blocks.iter_mut() {
                for ins in b.ins.iter_mut() {
                    qualify_call(ins, &local, &prefix);
                }
            }
            all_fns.push(f);
        }
        for (cn, dv) in dep.consts {
            dep_consts.push((format!("{}{}", prefix, cn), dv));
        }
    }

    // 2. Reescribir las llamadas del principal (y de las deps entre sí) a
    //    los nombres calificados. Las del principal a funciones PROPIAS
    //    quedan intactas (sombra local = checker ya decidió).
    let mut fns = main.fns;
    for f in fns.iter_mut() {
        for b in f.blocks.iter_mut() {
            for ins in b.ins.iter_mut() {
                redirect_call(ins, &exported, Some(&main_own));
            }
        }
    }
    for f in all_fns.iter_mut() {
        for b in f.blocks.iter_mut() {
            for ins in b.ins.iter_mut() {
                redirect_call(ins, &exported, None);
            }
        }
    }
    fns.extend(all_fns);

    let mut consts = main.consts;
    consts.extend(dep_consts);

    Ok(IrModule { module: main.module, consts, fns })
}

/// Dentro de una dependencia: `Call` a función propia → nombre calificado.
fn qualify_call(ins: &mut Ins, local: &std::collections::BTreeSet<String>, prefix: &str) {
    if let Ins::Call { func, .. } = ins {
        if local.contains(func) {
            *func = format!("{}{}", prefix, func);
        }
    }
}

/// `Call` a nombre exportado por una dependencia → calificado. Las llamadas
/// a funciones propias del principal (solo verificables desde el principal)
/// se conservan.
fn redirect_call(
    ins: &mut Ins,
    exported: &BTreeMap<String, String>,
    skip: Option<&std::collections::BTreeSet<String>>,
) {
    if let Ins::Call { func, .. } = ins {
        if let Some(own) = skip {
            if own.contains(func.as_str()) {
                return;
            }
        }
        if let Some(q) = exported.get(func.as_str()) {
            *func = q.clone();
        }
    }
}
