//! Presupuesto de memoria estática (M3, RFC-0001 §memoria/RFC-0002 §10):
//! Ábaco promete memoria estática acotada — sin heap, sin GC. Este módulo
//! computa, por función y por instanciación, el peor caso de celdas de
//! matriz (con las cotas declaradas de los genéricos) y lo traduce a bytes
//! (`aba_i128` = 16 B por celda). El C emitido no hace `malloc`: los
//! buffers son VLA de pila acotados por este presupuesto.

use super::IrModule;
use crate::domain::dims::DimExpr;

pub const CELL_BYTES: u64 = 16; // sizeof(aba_i128)
pub const REG_BYTES: u64 = 16; // todo temporal escalar es aba_i128/int64

#[derive(Clone, Debug)]
pub struct FnMem {
    pub fn_name: String,
    /// Genéricos sin cota: el presupuesto queda indeterminado (el llamador
    /// decide) — se reporta como `None`.
    pub cells: Option<u64>,
    pub bytes: Option<u64>,
    /// Desglose por temporal matriz: `v7 (N × 3) → 1536 B` (peor caso).
    pub breakdown: Vec<(String, String, Option<u64>)>,
    /// Temporales escalares/enteros (registros).
    pub n_regs: u32,
}

impl FnMem {
    pub fn show(&self) -> String {
        let total = match self.bytes {
            Some(b) => format!("{} B", b),
            None => "sin cota (genérico libre: la determina el llamador)".to_string(),
        };
        format!("{}: {} registros + buffers → {}", self.fn_name, self.n_regs, total)
    }
}

/// Cota superior de una expresión de dimensión bajo las cotas declaradas.
fn upper(e: &DimExpr, bounds: &std::collections::BTreeMap<String, (i64, i64)>) -> Option<u64> {
    let (_, hi) = e.eval_bounds(bounds)?;
    if hi < 0 {
        return Some(0);
    }
    u64::try_from(hi).ok()
}

pub fn budget(m: &IrModule) -> Vec<FnMem> {
    let mut out = Vec::new();
    for f in &m.fns {
        let mut bounds = std::collections::BTreeMap::new();
        for (n, b) in &f.generic_bounds {
            if let Some((lo, hi)) = b {
                bounds.insert(n.clone(), (*lo, *hi));
            }
        }
        let n_params = f.params.len() as u32;
        let mut cells_total: Option<u64> = Some(0);
        let mut breakdown = Vec::new();
        // Buffers: solo temporales LOCALES (los parámetros viven en el llamador).
        let mut local_mats: Vec<u32> = f.mat_dims.keys().copied().filter(|t| *t >= n_params).collect();
        local_mats.sort();
        for t in local_mats {
            let (r, c) = &f.mat_dims[&t];
            let (ru, cu) = (upper(r, &bounds), upper(c, &bounds));
            let cells = match (ru, cu) {
                (Some(a), Some(b)) => a.checked_mul(b),
                _ => None,
            };
            let bytes = cells.map(|c| c.saturating_mul(CELL_BYTES));
            breakdown.push((
                format!("v{}", t),
                format!("{} × {}", r, c),
                bytes,
            ));
            cells_total = match (cells_total, cells) {
                (Some(acc), Some(c)) => acc.checked_add(c),
                _ => None,
            };
        }
        let bytes = cells_total.map(|c| c.saturating_mul(CELL_BYTES).saturating_add((f.ntmps as u64) * REG_BYTES));
        out.push(FnMem {
            fn_name: f.name.clone(),
            cells: cells_total,
            bytes,
            breakdown,
            n_regs: f.ntmps,
        });
    }
    out
}

/// Resumen del presupuesto del módulo completo (peor caso simultáneo).
pub fn module_total(budgets: &[FnMem]) -> Option<u64> {
    let mut acc = Some(0u64);
    for b in budgets {
        acc = match (acc, b.bytes) {
            (Some(a), Some(x)) => a.checked_add(x),
            _ => None,
        };
    }
    acc
}
