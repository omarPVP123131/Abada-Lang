//! M6 — descubrimiento de proyectos multi-módulo (RFC-0003 §3, imports).
//!
//! `import statslib.*;` en `dir/modulo.aba` resuelve contra el archivo
//! hermano `dir/statslib.aba` (recursivo, con detección de ciclos y cota de
//! profundidad). Desde M7, `std.*` resuelve contra la STDLIB EMBEBIDA en el
//! binario (`app::stdlib::lookup`, include_str!) — nunca se busca en disco;
//! un `std.*` que no esté registrado es E0100 (M6 lo tenía declarativo).
//! Cualquier otro import con archivo hermano ausente también es E0100. El
//! descubrimiento es el único punto de E/S de archivos reales del checker —
//! el resto del pipeline trabaja con módulos ya parseados.

use crate::lang::ast::Module;
use crate::syntax::parse_module;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Un módulo de la clausura de imports, con SUS propias dependencias.
#[derive(Debug)]
pub struct Dep {
    pub module: Module,
    pub path: PathBuf,
    pub deps: Vec<Dep>,
}

/// Proyecto completo: módulo principal + clausura de dependencias.
#[derive(Debug)]
pub struct Project {
    pub main: Module,
    pub main_path: PathBuf,
    pub deps: Vec<Dep>,
}

/// Descubre la clausura de imports de `main_path`.
pub fn discover(main_path: &str) -> Result<Project, String> {
    let src = std::fs::read_to_string(main_path)
        .map_err(|e| format!("no se pudo leer {}: {}", main_path, e))?;
    let main = parse_module(&src).map_err(|d| d.render())?;
    let deps = clausura_de(&main, main_path).map_err(|e| format!("E0100: {}", e))?;
    Ok(Project { main, main_path: PathBuf::from(main_path), deps })
}

/// M27 — clausura de imports para un módulo EN MEMORIA (LSP): el principal
/// ya está parseado (viene del buffer del editor); los hermanos se buscan
/// desde el directorio de `main_path` en disco.
pub fn clausura_de(main: &Module, main_path: &str) -> Result<Vec<Dep>, String> {
    let dir = Path::new(main_path)
        .parent()
        .map(|p| p.to_path_buf())
        .unwrap_or_else(|| PathBuf::from("."));
    let mut visited: BTreeSet<String> = BTreeSet::new();
    visited.insert(main.name.clone());
    discover_deps(main, &dir, &mut visited, 0)
}

fn discover_deps(
    m: &Module,
    dir: &Path,
    visited: &mut BTreeSet<String>,
    depth: usize,
) -> Result<Vec<Dep>, String> {
    if depth > 8 {
        return Err(format!(
            "profundidad de imports excedida (¿ciclo?) a partir de {}",
            m.name
        ));
    }
    let mut out = Vec::new();
    for seg in &m.imports {
        let root = seg.split('.').next().unwrap_or(seg);
        // Auto-import (el módulo se importa a sí mismo): no-op.
        if seg == &m.name {
            continue;
        }
        if visited.contains(seg) {
            return Err(format!(
                "ciclo de imports: {} → {} ya está en la clausura",
                m.name, seg
            ));
        }
        // M7: `std.*` vive EMBEBIDO en el binario (ROM) — nunca en disco.
        let (label, src) = if root == "std" {
            match crate::app::stdlib::lookup(seg) {
                Some(s) => (format!("stdlib://{}.aba", seg), s.to_string()),
                None => {
                    return Err(format!(
                        "el módulo `{}` no existe en la stdlib embebida (registrados: {})",
                        seg,
                        crate::app::stdlib::names().join(", ")
                    ))
                }
            }
        } else {
            // Import REAL contra archivos hermanos: DEBE existir (E0100).
            let path = dir.join(format!("{}.aba", root));
            let src = std::fs::read_to_string(&path).map_err(|_| {
                format!(
                    "no se encuentra el módulo `{}` (se buscó {}) — importado por {}",
                    root,
                    path.display(),
                    m.name
                )
            })?;
            (path.display().to_string(), src)
        };
        let dep = parse_module(&src).map_err(|d| {
            format!("error de sintaxis en {} (importado por {}):\n{}", label, m.name, d.render())
        })?;
        if dep.name != *seg {
            return Err(format!(
                "el archivo {} declara `module {};` pero se importó como {}",
                label,
                dep.name,
                seg
            ));
        }
        visited.insert(seg.clone());
        let sub = discover_deps(&dep, dir, visited, depth + 1)?;
        out.push(Dep { module: dep, path: PathBuf::from(&label), deps: sub });
    }
    Ok(out)
}

/// Aplana la clausura en orden de descubrimiento (BFS pre-orden) para
/// verificar/injectar cada módulo una sola vez.
pub fn flatten(deps: &[Dep]) -> Vec<&Module> {
    let mut out = Vec::new();
    for d in deps {
        out.push(&d.module);
        out.extend(flatten(&d.deps));
    }
    out
}
