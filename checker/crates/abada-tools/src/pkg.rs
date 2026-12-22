//! M31 — GESTOR DE PAQUETES (O-6): paquetes de módulos `.aba` con vendor
//! content-addressed y lock determinista — CERO dependencias.
//!
//! Un paquete es un directorio con:
//!
//!   abada.pkg      — manifiesto: { "pkg", "version", "entry"?, "deps": [ … ] }
//!   vendor/        — caché local: UN archivo `<name>.aba` por dependencia
//!   abada.lock     — resolución FIRMADA por contenido: { "pkg", "version",
//!                    "entries", "assumes" (marcas M35: agujeros declarados),
//!                    "entries": [ { name, version, hash, source } ] }
//!
//! La huella de contenido es FNV-1a 64 (cero dependencias) — el lock es
//! reproducible: la misma entrada produce los mismos bytes SIEMPRE
//! (BTreeMap ordenado). `pkg install` vendoriza (parsea, exige que el
//! módulo declare el name de la dep y copia al vendor); `pkg verify`
//! re-computa los hashes (detecta manipulación) y — si el manifiesto
//! declara `entry` — verifica el proyecto completo con el checker.
//!
//! La INTEGRACIÓN con el lenguaje está en app/link.rs: cuando un import
//! no encuentra hermano directo, se busca `vendor/<name>.aba` caminando
//! hacia arriba (máx 4 niveles) — los paquetes vendidos participan de la
//! clausura como cualquier módulo (y el LSP hereda la resolución).
//!
//! Errores del gestor (exit 1, prefijo estable — documentados RFC-0003):
//!   PKG-E0100 — abada.pkg ausente o inválido
//!   PKG-E0101 — la dep declara un `module` que no coincide con su name
//!   PKG-E0102 — la dep no parsea
//!   PKG-E0103 — la dep no está en el manifiesto / lock malformado
//!   PKG-E0200 — vendor manipulado (hash ≠ lock)
//!   PKG-E0201 — lock ausente (corre `pkg install`)
//!   PKG-E0300 — el proyecto no verifica tras la vendorización
//!
//! M46 — EL REGISTRO REMOTO: un DIRECTORIO que actúa como remoto (git-push-
//! a-una-ruta, CERO dependencias y determinista):
//!
//!   <registro>/index.json                      — el índice (orden BTreeMap)
//!   <registro>/pkgs/<name>@<versión>.abapkg  — el artefacto abapkg-v1
//!
//! El artefacto es una envolvente JSON con el FUENTE del módulo escapado:
//! la cadena de suministro VIAJA en el archivo (deps con sus versiones).
//! `pkg publish` exige que `module <pkg>;` coincida y que el módulo viva en
//! la raíz (`<pkg>.aba`); la versión es INMUTABLE (regla crates.io): re-
//! publicar exige el MISMO hash (idempotente) o es PKG-E0403. `pkg fetch`
//! resuelve las deps SIN "path" (deps de registro): índice → artefacto →
//! verificación de hash (el registro no puede mentir: PKG-E0404) → vendor/
//! + lock con `source: "registry:<n>@<v>"`. Las deps CON path siguen en
//! `pkg install` (M31). Nuevos códigos:
//!   PKG-E0400 — paquete/versión no encontrados en el registro
//!   PKG-E0401 — registro no especificado (CLI ni manifiesto)
//!   PKG-E0402 — index.json ausente o corrupto
//!   PKG-E0403 — versión inmutable: ya publicada con OTRO hash
//!   PKG-E0404 — registro manipulado (contenido ≠ hash / identidad)
//!   PKG-E0406 — RESERVADO (sin asignar: asignarlo exige RFC compatible, §10)

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use abada_domain::json::{jescape, jparse};
use abada_syntax::parse_module;

pub const MANIFEST: &str = "abada.pkg";
pub const LOCK: &str = "abada.lock";
pub const VENDOR: &str = "vendor";

/// Una dependencia del manifiesto.
#[derive(Debug, Clone)]
pub struct Dep {
    pub name: String,
    pub version: String,
    /// Ruta del archivo fuente ORIGINAL, relativa al directorio del paquete.
    /// M46: `None` = dep de REGISTRO (se resuelve con `pkg fetch`).
    pub path: Option<String>,
}

/// El manifiesto `abada.pkg`.
#[derive(Debug, Clone)]
pub struct Manifest {
    pub pkg: String,
    pub version: String,
    /// Punto de entrada opcional: `pkg verify` también verifica el proyecto.
    pub entry: Option<String>,
    /// M46: el registro DECLARADO en el manifiesto (una ruta-remoto); el
    /// argumento CLI manda sobre este campo.
    pub registry: Option<String>,
    pub deps: Vec<Dep>,
}

/// Una entrada del lock `abada.lock` (resolución firmada por contenido).
#[derive(Debug, Clone)]
pub struct Entry {
    pub name: String,
    pub version: String,
    /// Huella FNV-1a 64 del CONTENIDO del módulo (`fnv64:<hex>`).
    pub hash: String,
    /// Ruta ORIGINAL de la que salió el vendido.
    pub source: String,
}

/// M35 — marca de assumes en el lock: el "sorry honesto" de la cadena de
/// suministro. Las obligaciones `assume` DECLARADAS por una dependencia
/// quedan firmadas (count + digest FNV-1a 64 + muestra) — quien descarga
/// el paquete sabe EXACTAMENTE qué agujeros declarados trae.
#[derive(Debug, Clone)]
pub struct AssumeMark {
    pub module: String,
    pub count: usize,
    pub digest: String,
    pub first: String,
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
        .map_err(|_| format!("PKG-E0100: {} ausente (¿es un paquete Ábada?)", path.display()))?;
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
    let registry = j.get("registry").and_then(|v| v.as_str()).map(String::from);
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
            // M46: "path" es OPCIONAL — una dep sin path es de REGISTRO.
            let path = d.get("path").and_then(|v| v.as_str()).map(String::from);
            deps.push(Dep { name, version, path });
        }
    }
    Ok(Manifest { pkg, version, entry, registry, deps })
}

// ─── Install: vendorizar + lock ──────────────────────────────────────────────

/// M35 — obligaciones assume de una dep verificada CON SU CLAUSURA
/// (hermanos del paquete). Devuelve (obligaciones "func: detail", …);
/// clausura que no descubre → vacío (verify reporta la mark tal cual).
fn obligaciones_de(src_path: &Path) -> Vec<String> {
    let path = match src_path.to_str() {
        Some(p) => p.to_string(),
        None => return Vec::new(),
    };
    (|| -> Option<Vec<String>> {
        let project = abada_app::link::discover(&path).ok()?;
        let flat = abada_app::link::flatten(&project.deps);
        let out = abada_app::check::check_project(&project.main, &flat, false);
        Some(
            out.assumes
                .iter()
                .map(|a| format!("{}: {}", a.func, a.detail))
                .collect::<Vec<_>>(),
        )
    })()
    .unwrap_or_default()
}

/// M35 — la mark completa: count + digest determinista + muestra.
fn assume_mark_of(src_path: &Path, module: &str) -> AssumeMark {
    let obs = obligaciones_de(src_path);
    let n = obs.len();
    if n == 0 {
        return AssumeMark { module: module.to_string(), count: 0, digest: String::new(), first: String::new() };
    }
    let mut sorted = obs.clone();
    sorted.sort();
    let digest = fnv1a64(&sorted.join("\n"));
    AssumeMark { module: module.to_string(), count: n, digest, first: obs[0].clone() }
}

pub fn install(dir: &Path) -> Result<String, String> {
    let man = read_manifest(dir)?;
    let vendor_dir = dir.join(VENDOR);
    std::fs::create_dir_all(&vendor_dir)
        .map_err(|e| format!("PKG-E0100: no se pudo crear {}: {}", vendor_dir.display(), e))?;
    let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
    let mut marcas: BTreeMap<String, AssumeMark> = BTreeMap::new();
    let mut report = String::new();
    for dep in &man.deps {
        let dep_path = dep.path.clone().ok_or_else(|| {
            format!(
                "PKG-E0100: la dep {} es de REGISTRO (sin \"path\") — corre `pkg fetch`",
                dep.name
            )
        })?;
        let src_path = dir.join(&dep_path);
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
        entries.insert(
            dep.name.clone(),
            Entry { name: dep.name.clone(), version: dep.version.clone(), hash: hash.clone(), source: dep_path.clone() },
        );
        // M35 — WATERMARK: la honestidad viaja en el lock. La dep se
        // verifica con su clausura y sus obligaciones assume quedan
        // firmadas (count + digest FNV-1a 64 + muestra del detail).
        let mark = assume_mark_of(&src_path, &dep.name);
        if mark.count > 0 {
            report.push_str(&format!(
                "marca de assumes: {} {} obligación(es) (digest {})\n",
                dep.name,
                mark.count,
                &mark.digest[..16]
            ));
            marcas.insert(dep.name.clone(), mark);
        }
        report.push_str(&format!("vendida: {} {} (desde {})\n", dep.name, &hash[..16], dep_path));
    }
    let lock = render_lock(&man, &entries, &marcas);
    std::fs::write(dir.join(LOCK), &lock)
        .map_err(|e| format!("PKG-E0100: no se pudo escribir el lock: {}", e))?;
    if entries.is_empty() {
        report.push_str("sin dependencias (lock vacío)\n");
    }
    Ok(report)
}

/// El lock DETERMINISTA (M31): entries ordenadas por name (BTreeMap),
/// marcas de assumes M35 — la misma forma para install (M31) y fetch (M46).
fn render_lock(
    man: &Manifest,
    entries: &BTreeMap<String, Entry>,
    marcas: &BTreeMap<String, AssumeMark>,
) -> String {
    let items: Vec<String> = entries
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
    let marcas_json: Vec<String> = marcas
        .values()
        .map(|m| {
            format!(
                "{{\"module\":\"{}\",\"count\":{},\"digest\":\"{}\",\"first\":\"{}\"}}",
                jescape(&m.module),
                m.count,
                jescape(&m.digest),
                jescape(&m.first)
            )
        })
        .collect();
    format!(
        "{{\"pkg\":\"{}\",\"version\":\"{}\",\"entries\":[{}],\"assumes\":[{}]}}",
        jescape(&man.pkg),
        jescape(&man.version),
        items.join(","),
        marcas_json.join(",")
    )
}

// ─── Verify: hashes íntegros + proyecto verifica ─────────────────────────────

pub fn verify(dir: &Path) -> Result<String, String> {
    let man = read_manifest(dir)?;
    let lock_path = dir.join(LOCK);
    let text = std::fs::read_to_string(&lock_path)
        .map_err(|_| "PKG-E0201: abada.lock ausente (corre `pkg install`)".to_string())?;
    let j = jparse(&text).ok_or_else(|| "PKG-E0103: abada.lock no es JSON válido".to_string())?;
    let arr = j
        .get("entries")
        .and_then(|v| v.as_arr())
        .ok_or_else(|| "PKG-E0103: abada.lock sin \"entries\"".to_string())?;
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
        let project = abada_app::link::discover(entry_path.to_str().ok_or_else(|| {
            "PKG-E0100: la entry no es una ruta válida".to_string()
        })?)
        .map_err(|e| format!("PKG-E0300: la clausura del proyecto falla: {}", e))?;
        let flat = abada_app::link::flatten(&project.deps);
        let out = abada_app::check::check_project(&project.main, &flat, false);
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
    // M35 — el lock puede traer MARCAS de assumes (obligaciones declaradas
    // del vendido): la honestidad viaja en la cadena de suministro.
    let mut n_marcas = 0usize;
    let mut mods_marcas = 0usize;
    if let Some(arr) = j.get("assumes").and_then(|v| v.as_arr()) {
        for m in arr {
            let count = m.get("count").and_then(|v| v.as_f64()).unwrap_or(0.0) as usize;
            if count > 0 {
                n_marcas += count;
                mods_marcas += 1;
            }
        }
    }
    if n_marcas > 0 {
        report.push_str(&format!(
            "· assumes en el lock: {} obligación(es) en {} módulo(s) — el vendido declara agujeros (audítalos antes de confiar)\n",
            n_marcas, mods_marcas
        ));
    }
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

// ─── M46: EL REGISTRO — publish / fetch / list ───────────────────────────────

pub const INDEX: &str = "index.json";
pub const REG_PKGS: &str = "pkgs";
pub const REG_FORMAT: &str = "abada-registry-v1";
pub const ART_FORMAT: &str = "abapkg-v1";

/// M52 — el CONTRATO del paquete: lo que el módulo DECLARA y que el
/// consumidor puede esperar. `props`/`ensures` vienen del AST (exactos);
/// `assumes` es la mark de obligaciones M35 (la MISMA fuente del lock —
/// coherente por construcción). El contrato viaja en el índice y su
/// integridad es PARTE de la inmutabilidad de la versión: alterarlo bajo
/// la misma versión es PKG-E0405.
#[derive(Debug, Clone, PartialEq)]
pub struct Contrato {
    pub props: usize,
    pub ensures: usize,
    pub assumes: usize,
}

/// Una versión registrada: hash + archivo + el contrato (None = legado
/// pre-M52: el índice viejo sigue LEYÉNDOSE, pero sin garantía de contrato).
#[derive(Debug, Clone)]
pub struct RegVersion {
    pub hash: String,
    pub file: String,
    pub contrato: Option<Contrato>,
}

/// El índice: name → versión → RegVersion. BTreeMap: los bytes del
/// índice son REPRODUCIBLES (la misma historia produce el mismo índice).
type Indice = BTreeMap<String, BTreeMap<String, RegVersion>>;

/// Lee el índice ESTRICTO (fetch/list): el archivo DEBE existir y ser válido.
fn read_index(reg: &Path) -> Result<Indice, String> {
    let path = reg.join(INDEX);
    let text = std::fs::read_to_string(&path)
        .map_err(|_| format!("PKG-E0402: {} ausente (¿es un registro Ábada?)", path.display()))?;
    parse_index(&path, &text)
}

/// Lee el índice LENIENTO (publish): un registro NUEVO no tiene índice aún
/// (→ índice vacío); un índice presente pero corrupto es PKG-E0402.
fn read_index_leniente(reg: &Path) -> Result<Indice, String> {
    let path = reg.join(INDEX);
    match std::fs::read_to_string(&path) {
        Ok(text) => parse_index(&path, &text),
        Err(_) => Ok(BTreeMap::new()),
    }
}

fn parse_index(path: &Path, text: &str) -> Result<Indice, String> {
    let j = jparse(text)
        .ok_or_else(|| format!("PKG-E0402: {} no es JSON válido", path.display()))?;
    if j.get("format").and_then(|v| v.as_str()) != Some(REG_FORMAT) {
        return Err(format!(
            "PKG-E0402: {} no es un índice {}",
            path.display(),
            REG_FORMAT
        ));
    }
    let mut idx: Indice = BTreeMap::new();
    if let Some(arr) = j.get("pkgs").and_then(|v| v.as_arr()) {
        for p in arr {
            let name = p
                .get("name")
                .and_then(|v| v.as_str())
                .ok_or_else(|| "PKG-E0402: paquete del índice sin \"name\"".to_string())?
                .to_string();
            let vers = p
                .get("versions")
                .and_then(|v| v.as_arr())
                .ok_or_else(|| format!("PKG-E0402: {} sin \"versions\"", name))?;
            for v in vers {
                let ver = v
                    .get("version")
                    .and_then(|x| x.as_str())
                    .ok_or_else(|| format!("PKG-E0402: versión de {} sin \"version\"", name))?
                    .to_string();
                let hash = v
                    .get("hash")
                    .and_then(|x| x.as_str())
                    .ok_or_else(|| format!("PKG-E0402: {}@{} sin \"hash\"", name, ver))?
                    .to_string();
                let file = v
                    .get("file")
                    .and_then(|x| x.as_str())
                    .ok_or_else(|| format!("PKG-E0402: {}@{} sin \"file\"", name, ver))?
                    .to_string();
                let props = v.get("props").and_then(|x| x.as_f64());
                let ensures = v.get("ensures").and_then(|x| x.as_f64());
                let assumes = v.get("assumes").and_then(|x| x.as_f64());
                // Legado pre-M52: sin los tres campos → None (se lee, sin
                // garantía de contrato). Si hay alguno, los tres son
                // obligatorios (el índice M52 es canónico).
                let contrato = match (props, ensures, assumes) {
                    (Some(p), Some(e), Some(a)) => {
                        Some(Contrato { props: p as usize, ensures: e as usize, assumes: a as usize })
                    }
                    (None, None, None) => None,
                    _ => {
                        return Err(format!(
                            "PKG-E0402: {}@{} tiene el contrato a medias — el índice exige props+ensures+assumes juntos",
                            name, ver
                        ))
                    }
                };
                idx.entry(name.clone()).or_default().insert(ver, RegVersion { hash, file, contrato });
            }
        }
    }
    Ok(idx)
}

/// Escribe el índice en orden canónico (BTreeMap → bytes reproducibles).
fn write_index(reg: &Path, idx: &Indice) -> Result<(), String> {
    let pkgs: Vec<String> = idx
        .iter()
        .map(|(name, vers)| {
            let vs: Vec<String> = vers
                .iter()
                .map(|(v, rv)| {
                    let contrato = match &rv.contrato {
                        Some(c) => format!(
                            ",\"props\":{},\"ensures\":{},\"assumes\":{}",
                            c.props, c.ensures, c.assumes
                        ),
                        None => String::new(),
                    };
                    format!(
                        "{{\"version\":\"{}\",\"hash\":\"{}\",\"file\":\"{}\"{}}}",
                        jescape(v),
                        jescape(&rv.hash),
                        jescape(&rv.file),
                        contrato
                    )
                })
                .collect();
            format!("{{\"name\":\"{}\",\"versions\":[{}]}}", jescape(name), vs.join(","))
        })
        .collect();
    let text = format!("{{\"format\":\"{}\",\"pkgs\":[{}]}}\n", REG_FORMAT, pkgs.join(","));
    std::fs::write(reg.join(INDEX), &text)
        .map_err(|e| format!("PKG-E0402: no se pudo escribir el índice: {}", e))
}

/// El registro: el argumento CLI MANDA sobre el campo "registry" del
/// manifiesto; sin ninguno → PKG-E0401.
fn reg_de(man: &Manifest, reg_opt: Option<&str>) -> Result<PathBuf, String> {
    match reg_opt {
        Some(r) if !r.is_empty() => Ok(PathBuf::from(r)),
        _ => match &man.registry {
            Some(r) if !r.is_empty() => Ok(PathBuf::from(r)),
            _ => Err(
                "PKG-E0401: registro no especificado — pasa la ruta (`pkg publish <dir> <registro>`) o declara \"registry\" en el manifiesto"
                    .to_string(),
            ),
        },
    }
}

/// M46 — `pkg publish <dir> [registro]`: empaqueta el módulo del paquete
/// (`<pkg>.aba` en la raíz, `module <pkg>;` exacto) y lo publica con la
/// versión INMUTABLE (regla crates.io): re-publicar la misma versión exige
/// el MISMO hash (idempotente, no reescribe) o es PKG-E0403.
pub fn publish(dir: &Path, reg_opt: Option<&str>) -> Result<String, String> {
    let man = read_manifest(dir)?;
    let reg = reg_de(&man, reg_opt)?;
    let src_path = dir.join(format!("{}.aba", man.pkg));
    let src = std::fs::read_to_string(&src_path).map_err(|_| {
        format!(
            "PKG-E0100: el paquete no tiene su módulo {} en la raíz (lo que se publica)",
            src_path.display()
        )
    })?;
    let modulo = parse_module(&src)
        .map_err(|d| format!("PKG-E0102: el módulo {} no parsea:\n{}", man.pkg, d.render()))?;
    if modulo.name != man.pkg {
        return Err(format!(
            "PKG-E0101: el archivo declara `module {};` pero el paquete es {} — el módulo publicado lleva el nombre del paquete",
            modulo.name, man.pkg
        ));
    }
    let hash = fnv1a64(&src);
    let file = format!("{}/{}@{}.abapkg", REG_PKGS, man.pkg, man.version);
    // M52 — el CONTRATO que viaja: props/ensures del AST + la mark de
    // assumes M35 (la misma fuente del lock — coherente por construcción).
    let contrato = Contrato {
        props: modulo.properties.len(),
        ensures: modulo.functions.iter().map(|f| f.ensures.len()).sum(),
        assumes: assume_mark_of(&src_path, &man.pkg).count,
    };
    std::fs::create_dir_all(reg.join(REG_PKGS))
        .map_err(|e| format!("PKG-E0402: no se pudo crear {}: {}", reg.join(REG_PKGS).display(), e))?;
    let mut idx = read_index_leniente(&reg)?;
    if let Some(rv_previo) = idx.get(&man.pkg).and_then(|v| v.get(&man.version)) {
        if rv_previo.hash == hash {
            return Ok(format!(
                "ya publicada: {}@{} (hash idéntico {}) — la versión es INMUTABLE, no se reescribe\n",
                man.pkg,
                man.version,
                &hash[..16]
            ));
        }
        return Err(format!(
            "PKG-E0403: {}@{} ya está publicada con hash {} — las versiones son INMUTABLES; publica una versión nueva",
            man.pkg,
            man.version,
            &rv_previo.hash
        ));
    }
    // El artefacto abapkg-v1: el fuente VIAJA y la cadena de suministro
    // con él (deps con sus versiones — la historia del paquete es parte
    // del archivo, no de una base de datos externa).
    let deps_json: Vec<String> = man
        .deps
        .iter()
        .map(|d| {
            format!(
                "{{\"name\":\"{}\",\"version\":\"{}\",\"path\":{}}}",
                jescape(&d.name),
                jescape(&d.version),
                match &d.path {
                    Some(p) => format!("\"{}\"", jescape(p)),
                    None => "null".to_string(),
                }
            )
        })
        .collect();
    let artefacto = format!(
        "{{\"format\":\"{}\",\"pkg\":\"{}\",\"version\":\"{}\",\"entry\":{},\"module\":\"{}\",\"content\":\"{}\",\"deps\":[{}]}}",
        ART_FORMAT,
        jescape(&man.pkg),
        jescape(&man.version),
        match &man.entry {
            Some(e) => format!("\"{}\"", jescape(e)),
            None => "null".to_string(),
        },
        jescape(&hash),
        jescape(&src),
        deps_json.join(",")
    );
    let art_path = reg.join(REG_PKGS).join(format!("{}@{}.abapkg", man.pkg, man.version));
    std::fs::write(&art_path, &artefacto)
        .map_err(|e| format!("PKG-E0402: no se pudo escribir {}: {}", art_path.display(), e))?;
    idx.entry(man.pkg.clone()).or_default().insert(
        man.version.clone(),
        RegVersion { hash: hash.clone(), file: file.clone(), contrato: Some(contrato.clone()) },
    );
    write_index(&reg, &idx)?;
    let n_p = idx.len();
    let n_v: usize = idx.values().map(|v| v.len()).sum();
    Ok(format!(
        "publicado: {}@{} {} → {}\ncontrato: {} propiedades, {} ensures, {} assume\níndice: {} paquete(s), {} versión(es) en {}\n",
        man.pkg,
        man.version,
        &hash[..16],
        file,
        contrato.props,
        contrato.ensures,
        contrato.assumes,
        n_p,
        n_v,
        reg.display()
    ))
}

/// M46 — `pkg fetch <dir> [registro]`: resuelve el manifiesto COMPLETO.
/// Las deps SIN "path" vienen del registro (índice → artefacto → verificación
/// de hash: el registro NO puede mentir, PKG-E0404); las deps CON path se
/// vendorizan localmente (M31). El lock queda COMPLETO en ambos casos.
pub fn fetch(dir: &Path, reg_opt: Option<&str>) -> Result<String, String> {
    let man = read_manifest(dir)?;
    let reg = reg_de(&man, reg_opt)?;
    let idx = read_index(&reg)?;
    let vendor_dir = dir.join(VENDOR);
    std::fs::create_dir_all(&vendor_dir)
        .map_err(|e| format!("PKG-E0100: no se pudo crear {}: {}", vendor_dir.display(), e))?;
    let mut entries: BTreeMap<String, Entry> = BTreeMap::new();
    let mut marcas: BTreeMap<String, AssumeMark> = BTreeMap::new();
    let mut report = String::new();
    for dep in &man.deps {
        let (src, source) = match &dep.path {
            Some(p) => {
                // dep LOCAL (M31): el archivo debe existir en el paquete.
                let sp = dir.join(p);
                let s = std::fs::read_to_string(&sp).map_err(|_| {
                    format!("PKG-E0100: la dep {} apunta a {} que no existe", dep.name, sp.display())
                })?;
                (s, p.clone())
            }
            None => {
                // dep de REGISTRO: índice → artefacto → hash → fuente.
                let rv_idx = idx
                    .get(&dep.name)
                    .and_then(|v| v.get(&dep.version))
                    .ok_or_else(|| {
                        let disponibles = idx
                            .get(&dep.name)
                            .map(|v| v.keys().cloned().collect::<Vec<_>>().join(", "))
                            .unwrap_or_else(|| "ninguna".to_string());
                        format!(
                            "PKG-E0400: {}@{} no está en el registro {} (versiones: {})",
                            dep.name,
                            dep.version,
                            reg.display(),
                            disponibles
                        )
                    })?;
                let file = rv_idx.file.clone();
                let art_path = reg.join(file);
                let text = std::fs::read_to_string(&art_path).map_err(|_| {
                    format!("PKG-E0404: el índice apunta a {} que NO existe — registro manipulado", art_path.display())
                })?;
                let a = jparse(&text).ok_or_else(|| {
                    format!("PKG-E0404: {} no es JSON válido — registro manipulado", art_path.display())
                })?;
                if a.get("format").and_then(|v| v.as_str()) != Some(ART_FORMAT) {
                    return Err(format!("PKG-E0404: {} no es abapkg-v1", art_path.display()));
                }
                let name = a.get("pkg").and_then(|v| v.as_str()).unwrap_or("");
                let version = a.get("version").and_then(|v| v.as_str()).unwrap_or("");
                if name != dep.name || version != dep.version {
                    return Err(format!(
                        "PKG-E0404: {} dice ser {}@{} — el índice pide {}@{} — registro manipulado",
                        art_path.display(),
                        name,
                        version,
                        dep.name,
                        dep.version
                    ));
                }
                let content = a
                    .get("content")
                    .and_then(|v| v.as_str())
                    .ok_or_else(|| format!("PKG-E0404: {} sin \"content\"", art_path.display()))?;
                let hash_art = fnv1a64(content);
                if hash_art != rv_idx.hash {
                    return Err(format!(
                        "PKG-E0404: {} manipulado — contenido {} ≠ índice {}",
                        art_path.display(),
                        hash_art,
                        rv_idx.hash
                    ));
                }
                let s = content.to_string();
                report.push_str(&format!(
                    "del registro: {}@{} {} ({} bytes)\n",
                    dep.name,
                    dep.version,
                    &hash_art[..16],
                    s.len()
                ));
                (s, format!("registry:{}@{}", dep.name, dep.version))
            }
        };
        let modulo = parse_module(&src)
            .map_err(|d| format!("PKG-E0102: la dep {} no parsea:\n{}", dep.name, d.render()))?;
        if modulo.name != dep.name {
            return Err(format!(
                "PKG-E0101: la dep {} declara `module {};` — el nombre no coincide",
                dep.name, modulo.name
            ));
        }
        // M52 — el CONTRATO del índice se verifica contra lo descargado
        // (props/ensures del AST; assumes contra la mark M35 más abajo):
        // la inmutabilidad de la versión extiende AL CONTRATO — si lo que
        // llega difiere de lo registrado, PKG-E0405.
        let contrato_idx: Option<Contrato> = match &dep.path {
            Some(_) => None,
            None => idx
                .get(&dep.name)
                .and_then(|v| v.get(&dep.version))
                .and_then(|rv| rv.contrato.clone()),
        };
        if let Some(c) = &contrato_idx {
            let props_ahora = modulo.properties.len();
            let ensures_ahora: usize = modulo.functions.iter().map(|f| f.ensures.len()).sum();
            if c.props != props_ahora || c.ensures != ensures_ahora {
                return Err(format!(
                    "PKG-E0405: {}@{} llegó con un CONTRATO distinto del registrado (índice: {} props, {} ensures; llegó: {} props, {} ensures) — el contrato viaja con la versión y es INMUTABLE",
                    dep.name, dep.version, c.props, c.ensures, props_ahora, ensures_ahora
                ));
            }
        }
        let hash = fnv1a64(&src);
        let vendido = vendor_dir.join(format!("{}.aba", dep.name));
        std::fs::write(&vendido, &src)
            .map_err(|e| format!("PKG-E0100: no se pudo escribir {}: {}", vendido.display(), e))?;
        entries.insert(
            dep.name.clone(),
            Entry { name: dep.name.clone(), version: dep.version.clone(), hash: hash.clone(), source: source.clone() },
        );
        // M35 — el watermark de assumes viaja TAMBIÉN desde el registro.
        let mark = assume_mark_of(&vendido, &dep.name);
        // M52 — la parte assumes del contrato: la mark del descargado
        // contra la registrada (la misma fuente, coherente por diseño).
        if let Some(c) = &contrato_idx {
            if c.assumes != mark.count {
                return Err(format!(
                    "PKG-E0405: {}@{} llegó con {} assume declarada(s) y el índice registra {} — el contrato viaja con la versión y es INMUTABLE",
                    dep.name, dep.version, mark.count, c.assumes
                ));
            }
            report.push_str(&format!(
                "contrato verificado: {} props, {} ensures, {} assume\n",
                c.props, c.ensures, c.assumes
            ));
        }
        if mark.count > 0 {
            report.push_str(&format!(
                "marca de assumes: {} {} obligación(es) (digest {})\n",
                dep.name,
                mark.count,
                &mark.digest[..16]
            ));
            marcas.insert(dep.name.clone(), mark);
        }
        report.push_str(&format!("vendida: {} {} (desde {})\n", dep.name, &hash[..16], source));
    }
    let lock = render_lock(&man, &entries, &marcas);
    std::fs::write(dir.join(LOCK), &lock)
        .map_err(|e| format!("PKG-E0100: no se pudo escribir el lock: {}", e))?;
    if entries.is_empty() {
        report.push_str("sin dependencias (lock vacío)\n");
    }
    Ok(report)
}

/// M46 — `pkg list <registro>`: el índice completo, ordenado (BTreeMap).
pub fn list(reg: &Path) -> Result<String, String> {
    let idx = read_index(reg)?;
    let mut n_v = 0usize;
    let mut out = String::new();
    for (name, vers) in &idx {
        for (v, rv) in vers {
            let contrato = match &rv.contrato {
                Some(c) => format!(" (props: {}, ensures: {}, assume: {})", c.props, c.ensures, c.assumes),
                None => " (contrato: sin registrar)".to_string(),
            };
            out.push_str(&format!("{} {} {} {}{}\n", name, v, &rv.hash[..16], rv.file, contrato));
            n_v += 1;
        }
    }
    out.push_str(&format!("— {} paquete(s), {} versión(es) en {}\n", idx.len(), n_v, reg.display()));
    Ok(out)
}

/// Punto de entrada del CLI:
/// `abada_checker pkg <init|install|verify|publish|fetch|list> [dir] [registro]`.
pub fn run(cmd: &str, dir: &str, reg_opt: Option<&str>) -> Result<String, String> {
    let d = PathBuf::from(if dir.is_empty() { "." } else { dir });
    match cmd {
        "init" => init(&d),
        "install" => install(&d),
        "verify" => verify(&d),
        "publish" => publish(&d, reg_opt),
        "fetch" => fetch(&d, reg_opt),
        "list" => list(&d),
        other => Err(format!(
            "subcomando desconocido: {} (init | install | verify | publish | fetch | list)",
            other
        )),
    }
}
