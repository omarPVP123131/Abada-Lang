//! Batería M56: EL CONGELAMIENTO (v1.0.0-rc.1) — LA SUITE VIGILA EL FREEZE.
//!
//! v1.0-rc no añade features: PROMETE. Esta batería certifica que la
//! promesa está ESCRITA y VIGILADA (si uno de estos tests falla, el
//! freeze perdió su contrato):
//!
//!   * RFC-0003 está CONGELADO: la EBNF v1.0 declara que todo cambio
//!     sintáctico posterior es un RFC de compatibilidad
//!   * RFC-0002 es ESTABLE: los diagnósticos E0xxx/E9xxx son API
//!     PÚBLICA prometida y `abapkg-v1` queda congelado
//!   * CHANGELOG.md canónico: una sección por TAG — los 37 tags de la
//!     historia + el rc, desde 0.4.0-mvp hasta 1.0.0-rc.1
//!   * CAMINO 1.0: las casillas del contrato quedan marcadas
//!   * TUTORIAL-5-minutos.md: la puerta de entrada de los 32 ejemplos
//!   * logo-abada.png: la bestia de un cuerno tiene su dibujo
//!   * LA VERSIÓN ES RC: la workspace compila como 1.0.0-rc.1 — solo
//!     fixes hasta v1.0.0 (semver de verdad)

// ─── La versión ES la rc ─────────────────────────────────────────────────────

#[test]
fn m56_la_version_es_rc() {
    // CARGO_PKG_VERSION se cocina en compile-time desde checker/Cargo.toml:
    // si la workspace no está a la rc VIGENTE, la suite avisa — la versión
    // es parte del contrato de release. rc.2 = la fix de la revisión
    // externa (grietas A/B/C — m57); la gramática NO cambió (freeze).
    assert_eq!(env!("CARGO_PKG_VERSION"), "1.0.0-rc.2");
}

// ─── La gramática congelada (RFC-0003 v1.0) ─────────────────────────────────

#[test]
fn m56_rfc0003_congelado() {
    let rfc = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../docs/rfc/RFC-0003-sintaxis-y-gramatica-abaco.md"
    ))
    .expect("RFC-0003 presente");
    assert!(rfc.contains("CONGELADA — v1.0.0-rc.1"), "el RFC-0003 debe declarar el freeze");
    assert!(
        rfc.contains("RFC de compatibilidad"),
        "el freeze exige: todo cambio sintáctico posterior es un RFC de compatibilidad"
    );
    assert!(
        rfc.contains("| 1.0.0-rc.1 | 2026-12-05 | M56 — EL CONGELAMIENTO"),
        "el historial debe llevar la fila del congelamiento"
    );
}

// ─── Los diagnósticos son API pública (RFC-0002 estable) ─────────────────────

#[test]
fn m56_rfc0002_diagnosticos_estables() {
    let rfc = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../docs/rfc/RFC-0002-reglas-de-tipado-y-semantica.md"
    ))
    .expect("RFC-0002 presente");
    assert!(rfc.contains("ESTABLE — v1.0.0-rc.1"), "el RFC-0002 debe declarar el freeze");
    assert!(
        rfc.contains("API PÚBLICA PROMETIDA"),
        "los diagnósticos son contrato: cambiarlos es breaking"
    );
    assert!(
        rfc.contains("abapkg-v1") && rfc.contains("CONGELADO"),
        "el formato de artefacto queda congelado"
    );
    assert!(
        rfc.contains("| 1.0.0-rc.1 | 2026-12-05 | M56 — EL CONGELAMIENTO"),
        "el historial debe llevar la fila del congelamiento"
    );
}

// ─── El CHANGELOG canónico: una sección por TAG ──────────────────────────────

#[test]
fn m56_changelog_cubre_la_historia() {
    let cl = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../CHANGELOG.md"
    ))
    .expect("CHANGELOG presente");
    // Los hitos frontera del proyecto: el MVP, el renombre, la v0.9
    // completa (M52…M55) y el rc que abre el congelamiento.
    for tag in [
        "0.4.0-mvp",
        "0.5.1-m34",
        "0.6.0-m42",
        "0.7.0-m48",
        "0.8.0-m49",
        "0.8.2-m51",
        "0.9.0-m52",
        "0.9.1-m53",
        "0.9.2-m54",
        "0.9.3-m55",
        "1.0.0-rc.1",
    ] {
        assert!(
            cl.contains(&format!("## [{tag}]")),
            "el CHANGELOG debe tener la sección del tag {tag}"
        );
    }
    // La promesa semver de la 1.0 está ESCRITA en el encabezado.
    assert!(
        cl.contains("breaking = minor+1 prohibido"),
        "la política semver es parte del contrato"
    );
    // Una sección por tag: la historia tiene 37 tags + el rc = 38 secciones.
    let secciones = cl.lines().filter(|l| l.starts_with("## [")).count();
    assert!(
        secciones >= 38,
        "el CHANGELOG debía cubrir los 38 tags (historia completa): {secciones}"
    );
}

// ─── Las casillas del contrato (CAMINO 1.0) ──────────────────────────────────

#[test]
fn m56_camino_casillas_del_freeze() {
    let camino = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../docs/CAMINO-1.0.md"
    ))
    .expect("CAMINO presente");
    assert!(
        camino.contains("- [x] Gramática congelada"),
        "la casilla de RFC-0003 v1.0 debe estar marcada"
    );
    assert!(
        camino.contains("- [x] Diagnósticos estables"),
        "la casilla de RFC-0002 v1.0 debe estar marcada"
    );
    assert!(
        camino.contains("- [x] CHANGELOG.md canónico"),
        "la casilla del CHANGELOG debe estar marcada"
    );
    assert!(
        camino.contains("- [x] Logo e identidad visual"),
        "la casilla del logo debe estar marcada"
    );
    assert!(
        camino.contains("v1.0.0-rc.1"),
        "el CAMINO debe nombrar el tag de la rc"
    );
}

// ─── La puerta de entrada (TUTORIAL-5-minutos) ───────────────────────────────

#[test]
fn m56_tutorial_presente() {
    let tut = std::fs::read_to_string(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../docs/TUTORIAL-5-minutos.md"
    ))
    .expect("TUTORIAL presente");
    assert!(tut.contains("Ábada en 5 minutos"));
    assert!(
        tut.contains("property no_negativo"),
        "el tutorial muestra el destilado de Lean"
    );
    assert!(
        tut.contains("examples"),
        "el tutorial apunta al corpus de 32 clientes"
    );
}

// ─── La identidad visual (el logo) ───────────────────────────────────────────

#[test]
fn m56_logo_presente() {
    let logo = std::fs::read(concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../docs/logo-abada.png"
    ))
    .expect("logo presente");
    // PNG real y de verdad (no un placeholder): magic bytes + tamaño.
    assert_eq!(&logo[0..8], &[0x89, b'P', b'N', b'G', 0x0d, 0x0a, 0x1a, 0x0a]);
    assert!(logo.len() > 50_000, "el logo debía ser una imagen de verdad: {} bytes", logo.len());
}
