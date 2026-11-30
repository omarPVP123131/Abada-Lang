//! M31 — GESTOR DE PAQUETES (O-6): paquetes de módulos `.aba` con vendor
//! content-addressed y lock determinista — CERO dependencias.
//!
//! Un paquete es un directorio con:
//!
//!   abaco.pkg      — manifiesto: { "pkg", "version", "entry"?, "deps": [ … ] }
//!   vendor/        — caché local: UN archivo `<nombre>.aba` por dependencia
//!   abaco.lock     — resolución FIRMADA por contenido: { "pkg", "version",
//!                    "entries": [ { name, version, hash, source } ] }
//!
//! La huella de contenido es FNV-1a 64 (cero dependencias) — el lock es
//! reproducible: la misma entrada produce los mismos bytes SIEMPRE
//! (BTreeMap ordenado). `pkg install` vendoriza (parsea, exige que el
//! módulo declare el nombre de la dep y copia al vendor); `pkg verify`
//! re-computa los hashes (detecta manipulación) y — si el manifiesto
//! declara `entry` — verifica el proyecto completo con el checker.
//!
//! La INTEGRACIÓN con el lenguaje está en app/link.rs: cuando un import
//! no encuentra hermano directo, se busca `vendor/<nombre>.aba` caminando
//! hacia arriba (máx 4 niveles) — los paquetes vendidos participan de la
//! clausura como cualquier módulo (y el LSP hereda la resolución).
//!
//! Errores del gestor (exit 1, prefijo estable — documentados RFC-0003):
//!   PKG-E0100 — abaco.pkg ausente o inválido
//!   PKG-E0101 — la dep declara un `module` que no coincide con su nombre
//!   PKG-E0102 — la dep no parsea
//!   PKG-E0103 — la dep no está en el manifiesto / lock malformado
//!   PKG-E0200 — vendor manipulado (hash ≠ lock)
//!   PKG-E0201 — lock ausente (corre `pkg install`)
//!   PKG-E0300 — el proyecto no verifica tras la vendorización

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use crate::domain::json::{jescape, jparse};
use crate::syntax::parse_module;

pub const MANIFEST: &str = "abaco.pkg";
pub const LOCK: &str = "abaco.lock";
pub const VENDOR: &str = "vendor";

/// Una dependencia del manifiesto.
#[derive(Debug, Clone)]
pub struct Dep {
    pub name: String,
    pub version: String,
    /// Ruta del archivo fuente ORIGINAL, relativa al directorio del paquete.
    pub path: String,
}

/// El manifiesto `abaco.pkg`.
#[derive(Debug, Clone)]
pub struct Manifest {
    pub pkg: String,
    pub version: String,
    /// Punto de entrada opcional: `pkg verify` también verifica el proyecto.
    pub entry: Option<String>,
    pub deps: Vec<Dep>,
}

/// Una entrada del lock `abaco.lock` (resolución firmada por contenido).
#[derive(Debug, Clone)]
pub struct Entrada {
    pub name: String,
    pub version: String,
    /// Huella FNV-1a 64 del CONTENIDO del módulo (`fnv64:<hex>`).
    pub hash: String,
    /// Ruta ORIGINAL de la que salió el vendido.
    pub source: String,
}

/// FNV-1a 64-bit (cero dependencias): la huella de contenido del vendor.
pub fn fnv1a64(data: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in data.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("fnv64:{:016x}", h)
}

// ─── Manifiesto ──────────────────────────────────────────────────────────────

pub fn read_manifest(dir: &Path) -> Result<Manifest, String> {
    let path = dir.join(MANIFEST);
    let text = std::fs::read_to_string(&path)
        .map_err(|_| format!("PKG-E0100: {} ausente (¿es un paquete Ábaco?)", path.display()))?;
    let j = jparse(&text)
        .ok_or_else(|| format!("PKG-E0100: {} no es JSON válido", path.display()))?;
    let pkg = j
        .get("pkg")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "PKG-E0100: falta \"pkg\" en el manifiesto".to_string())?
        .to_string();
    let version = j
        .get("version")
        .and_then(|v| v.as_str())
        .unwrap_or("0.0.0")
        .to_string();
    let entry = j.get("entry").and_then(|v| v.as_str()).map(String::from);
    let mut deps = Vec::new();
    if let Some(arr) = j.get("deps").and_then(|v| v.as_arr()) {
        for d in arr {
            let name = d
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "PKG-E0100: dep sin \"name\"".to_string())?
                .to_string();
            let version = d
                .get("version")
                .and_then(|v| v.as_str())
                .unwrap_or("0.0.0")
                .to_string();
            let path = d
                .get("path")
                .and_then(|v| v.as_str())
                .ok_or_else(|| format!("PKG-E0100: dep {} sin \"path\"", name))?
                .to_string();
            deps.push(Dep { name, version, path });
        }
    }
    Ok(Manifest { pkg, version, entry, deps })
}

// ─── Install: vendorizar + lock ──────────────────────────────────────────────

pub fn install(dir: &Path) -> Result<String, String> {
    let man = read_manifest(dir)?;
    let vendor_dir = dir.join(VENDOR);
    std::fs::create_dir_all(&vendor_dir)
        .map_err(|e| format!("PKG-E0100: no se pudo crear {}: {}", vendor_dir.display(), e))?;
    let mut entradas: BTreeMap<String, Entrada> = BTreeMap::new();
    let mut report = String::new();
    for dep in &man.deps {
        let src_path = dir.join(&dep.path);
        let src = std::fs::read_to_string(&src_path).map_err(|_| {
            format!(
                "PKG-E0100: la dep {} apunta a {} que no existe",
                dep.name,
                src_path.display()
            )
        })?;
        let modulo = parse_module(&src)
            .map_err(|d| format!("PKG-E0102: la dep {} no parsea:\n{}", dep.name, d.render()))?;
        if modulo.name != dep.name {
            return Err(format!(
                "PKG-E0101: la dep {} declara `module {};` — el nombre no coincide",
                dep.name, modulo.name
            ));
        }
        let hash = fnv1a64(&src);
        let vendido = vendor_dir.join(format!("{}.aba", dep.name));
        std::fs::write(&vendido, &src)
            .map_err(|e| format!("PKG-E0100: no se pudo escribir {}: {}", vendido.display(), e))?;
        entradas.insert(
            dep.name.clone(),
            Entrada { name: dep.name.clone(), version: dep.version.clone(), hash: hash.clone(), source: dep.path.clone() },
        );
        report.push_str(&format!("vendida: {} {} (desde {})\n", dep.name, &hash[..16], dep.path));
    }
    // Lock DETERMINISTA: entradas ordenadas por nombre (BTreeMap), una línea.
    let items: Vec<String> = entradas
        .values()
        .map(|e| {
            format!(
                "{{\"name\":\"{}\",\"version\":\"{}\",\"hash\":\"{}\",\"source\":\"{}\"}}",
                jescape(&e.name),
                jescape(&e.version),
                jescape(&e.hash),
                jescape(&e.source)
            )
        })
        .collect();
    let lock = format!(
        "{{\"pkg\":\"{}\",\"version\":\"{}\",\"entries\":[{}]}}",
        jescape(&man.pkg),
        jescape(&man.version),
        items.join(",")
    );
    std::fs::write(dir.join(LOCK), &lock)
        .map_err(|e| format!("PKG-E0100: no se pudo escribir el lock: {}", e))?;
    if entradas.is_empty() {
        report.push_str("sin dependencias (lock vacío)\n");
    }
    Ok(report)
}

// ─── Verify: hashes íntegros + proyecto verifica ─────────────────────────────

pub fn verify(dir: &Path) -> Result<String, String> {
    let man = read_manifest(dir)?;
    let lock_path = dir.join(LOCK);
    let text = std::fs::read_to_string(&lock_path)
        .map_err(|_| "PKG-E0201: abaco.lock ausente (corre `pkg install`)".to_string())?;
    let j = jparse(&text).ok_or_else(|| "PKG-E0103: abaco.lock no es JSON válido".to_string())?;
    let arr = j
        .get("entries")
        .and_then(|v| v.as_arr())
        .ok_or_else(|| "PKG-E0103: abaco.lock sin \"entries\"".to_string())?;
    let mut n = 0usize;
    for e in arr {
        let name = e
            .get("name")
            .and_then(|v| v.as_str())
            .ok_or_else(|| "PKG-E0103: entrada del lock sin \"name\"".to_string())?;
        let hash_lock = e
            .get("hash")
            .and_then(|v| v.as_str())
            .ok_or_else(|| format!("PKG-E0103: entrada {} sin \"hash\"", name))?;
        let vendido = dir.join(VENDOR).join(format!("{}.aba", name));
        let src = std::fs::read_to_string(&vendido).map_err(|_| {
            format!("PKG-E0200: {} falta en el vendor (el lock lo exige)", vendido.display())
        })?;
        let hash_real = fnv1a64(&src);
        if hash_real != hash_lock {
            return Err(format!(
                "PKG-E0200: {} manipulado — lock {} ≠ vendor {}",
                vendido.display(),
                hash_lock,
                hash_real
            ));
        }
        n += 1;
    }
    // si el manifiesto declara entry, el PROYECTO completo debe verificar
    // (la clausura sale del vendor — la integración de link.rs)
    if let Some(entry) = &man.entry {
        let entry_path = dir.join(entry);
        let project = crate::app::link::discover(entry_path.to_str().ok_or_else(|| {
            "PKG-E0100: la entry no es una ruta válida".to_string()
        })?)
        .map_err(|e| format!("PKG-E0300: la clausura del proyecto falla: {}", e))?;
        let flat = crate::app::link::flatten(&project.deps);
        let out = crate::app::check::check_project(&project.main, &flat, false);
        if !out.ok {
            return Err(format!(
                "PKG-E0300: el proyecto no verifica:\n{}",
                out.diags.iter().map(|d| d.render()).collect::<Vec<_>>().join("\n")
            ));
        }
    }
    let mut report = format!("ok: {} dep(s) con hash íntegro", n);
    if man.entry.is_some() {
        report.push_str(" · proyecto verifica");
    }
    report.push('\n');
    Ok(report)
}

/// `pkg init <dir>`: esqueleto de paquete (manifiesto + vendor vacío).
pub fn init(dir: &Path) -> Result<String, String> {
    let manifest_path = dir.join(MANIFEST);
    if manifest_path.exists() {
        return Err(format!("PKG-E0100: {} ya existe", manifest_path.display()));
    }
    let name = dir
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_else(|| "mi-paquete".to_string());
    let contenido = format!(
        "{{\n  \"pkg\": \"{}\",\n  \"version\": \"1.0.0\",\n  \"entry\": null,\n  \"deps\": []\n}}\n",
        jescape(&name)
    );
    std::fs::create_dir_all(dir.join(VENDOR))
        .map_err(|e| format!("PKG-E0100: no se pudo crear el vendor: {}", e))?;
    std::fs::write(&manifest_path, contenido)
        .map_err(|e| format!("PKG-E0100: no se pudo escribir el manifiesto: {}", e))?;
    Ok(format!("paquete {} inicializado en {}", name, dir.display()))
}

/// Punto de entrada del CLI: `abaco_checker pkg <init|install|verify> [dir]`.
pub fn run(cmd: &str, dir: &str) -> Result<String, String> {
    let d = PathBuf::from(if dir.is_empty() { "." } else { dir });
    match cmd {
        "init" => init(&d),
        "install" => install(&d),
        "verify" => verify(&d),
        other => Err(format!(
            "subcomando desconocido: {} (init | install | verify)",
            other
        )),
    }
}
