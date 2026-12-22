//! Batería M61: LA FASE B del refutador exacto (RFC-0006 §4) — los
//! certificados JSON canónicos y el KERNEL DE BRUIJN verificador
//! independiente.
//!
//! * El modo `--refuta` barre cada propiedad cuantificada y emite su
//!   certificado con los NUEVE campos exactos del contrato (el orden de
//!   los campos ES el contrato): modulo (hash FNV del render canónico),
//!   propiedad, clase, dominio (null en las cotas dependientes),
//!   veredicto, testigo, podados_octagono, evaluados, presupuesto.
//! * El certificado es DETERMINISTA: dos corridas, bytes idénticos.
//! * El kernel re-parsea el módulo, convierte el cuerpo a ÍNDICES DE DE
//!   BRUIJN (una captura de variable es imposible por construcción) y
//!   re-enumera el dominio con SU PROPIO evaluador exacto — sin
//!   intervalos, sin octágonos, sin poda. Certificado y kernel deben
//!   COINCIDIR (dos lecturas independientes del mismo lenguaje).
//! * La batería de ALTERACIÓN: veredicto invertido, testigo cambiado,
//!   dominio alterado, hash del módulo equivocado, propiedad desconocida
//!   y presupuesto recortado — cada tamper es DETECTADO.
//! * El sombreado legítimo de binders (`exists n in 1..3, n in 4..6`)
//!   produce el testigo del binder VISIBLE (de Bruijn lo ve igual).
//! * La cota dependiente (`j in i..10`) viaja como `null` en el dominio
//!   y el kernel la deriva del MÓDULO.
//! * El AGOTADO coincide (mismo presupuesto, misma contabilidad de hojas)
//!   y el JSON malformado es error honesto, no veredicto.

use abada_checker::app::check;
use abada_checker::syntax::parse_module;

/// El pipeline del conjeturador: parse → check con --refuta → (ok, certs).
fn refuta(src: &str, presupuesto: u64) -> (bool, Vec<String>) {
    let m = parse_module(src).expect("el parse debe pasar");
    let out = check::check_project_opts(&m, &[], false, Some(check::Refuta { presupuesto }));
    (out.ok, out.certs)
}

fn cert_de(certs: &[String], prop: &str) -> String {
    certs
        .iter()
        .find(|c| c.contains(&format!("\"propiedad\": \"{}\"", prop)))
        .unwrap_or_else(|| panic!("el certificado de {} no está", prop))
        .clone()
}

/// El módulo conjetura de la batería: propiedades SUELTAS (sin ensures —
/// el matemático escribe su conjetura y el barrido responde).
const CONJETURA: &str = concat!(
    "module m61a;\n",
    "property mono (v : Decimal<5, 0>) : all n in 1..1000 : n * n >= n;\n",
    "property cuad (v : Decimal<5, 0>) : exists x in 10..20 : x * x = 169;\n",
    "property fermat (a : Decimal<4, 0>, b : Decimal<4, 0>, c : Decimal<4, 0>) : all a in 1..40, b in 1..40, c in 1..40 : a * a + b * b /= c * c;\n",
    "function eco (x : Decimal<5, 0> where 1..999) -> Decimal<5, 0>\n",
    "is\n",
    "begin\n",
    "    return x;\n",
    "end eco;\n",
);

#[test]
fn m61_certificados_canonicos_con_los_nueve_campos() {
    let (ok, certs) = refuta(CONJETURA, 100_000);
    assert!(ok, "el módulo conjetura pasa: certs = {:?}", certs);
    assert_eq!(certs.len(), 3, "una línea por propiedad cuantificada");
    // cuad: el testigo EXACTO en el campo exacto del contrato
    let cuad = cert_de(&certs, "cuad");
    assert!(cuad.contains("\"clase\": \"exists\""), "clase exists: {}", cuad);
    assert!(cuad.contains("\"veredicto\": \"demostrado\""), "demostrado: {}", cuad);
    assert!(cuad.contains("\"testigo\": {\"x\":13}"), "el testigo es 13: {}", cuad);
    assert!(cuad.contains("\"dominio\": [[10,20]]"), "dominio literal: {}", cuad);
    assert!(cuad.contains("\"evaluados\": 4"), "10,11,12,13 → 4 hojas: {}", cuad);
    assert!(cuad.contains("\"podados_octagono\": 0"), "sin poda (el -0): {}", cuad);
    assert!(cuad.contains("\"presupuesto\": 100000"), "el presupuesto va en el cert: {}", cuad);
    // fermat: la REFUTACIÓN con el ternario pitagórico exacto
    let fermat = cert_de(&certs, "fermat");
    assert!(fermat.contains("\"veredicto\": \"refutado\""), "refutado: {}", fermat);
    assert!(
        fermat.contains("\"testigo\": {\"a\":3,\"b\":4,\"c\":5}"),
        "el contraejemplo exacto (3, 4, 5): {}",
        fermat
    );
    assert!(
        fermat.contains("\"dominio\": [[1,40],[1,40],[1,40]]"),
        "tres binders literales: {}",
        fermat
    );
    // mono: demostrado SIN testigo (el all satisfecho no lleva punto)
    let mono = cert_de(&certs, "mono");
    assert!(mono.contains("\"veredicto\": \"demostrado\""), "demostrado: {}", mono);
    assert!(mono.contains("\"testigo\": null"), "all demostrado sin testigo: {}", mono);
    assert!(mono.contains("\"evaluados\": 1000"), "el dominio completo evaluado: {}", mono);
    // el hash FNV del módulo es el MISMO en los tres (el lazo cert↔módulo)
    let hashes: Vec<&str> = certs
        .iter()
        .filter_map(|c| c.split("\"modulo\": ").nth(1))
        .filter_map(|x| x.split(',').next())
        .collect();
    assert_eq!(hashes.len(), 3, "tres hashes");
    assert_eq!(hashes[0], hashes[1], "mismo módulo → mismo hash");
    assert_eq!(hashes[1], hashes[2], "mismo módulo → mismo hash");
}

#[test]
fn m61_el_certificado_es_determinista() {
    let (_, a) = refuta(CONJETURA, 100_000);
    let (_, b) = refuta(CONJETURA, 100_000);
    assert_eq!(a, b, "dos corridas → certificados byte-idénticos (canónico)");
}

#[test]
fn m61_el_kernel_valida_los_tres() {
    let (ok, certs) = refuta(CONJETURA, 100_000);
    assert!(ok);
    for c in &certs {
        let v = abada_kernel::verifica(c, CONJETURA)
            .unwrap_or_else(|e| panic!("el kernel no debería fallar: {}", e));
        assert!(v.valido, "el kernel debe VALIDAR {}: {} (kernel: {})", c, v.razon, v.veredicto_kernel);
    }
}

#[test]
fn m61_el_kernel_rechaza_el_veredicto_alterado() {
    let (_, certs) = refuta(CONJETURA, 100_000);
    let mono = cert_de(&certs, "mono").replace("\"veredicto\": \"demostrado\"", "\"veredicto\": \"refutado\"");
    let v = abada_kernel::verifica(&mono, CONJETURA).expect("cert parsea");
    assert!(!v.valido, "el veredicto mentiroso es DETECTADO: {}", v.razon);
    assert!(v.razon.contains("el kernel dice `demostrado`"), "el kernel dice su verdad: {}", v.razon);
}

#[test]
fn m61_el_kernel_rechaza_el_testigo_alterado() {
    let (_, certs) = refuta(CONJETURA, 100_000);
    let fermat = cert_de(&certs, "fermat").replace("\"c\":5", "\"c\":6");
    assert_ne!(fermat, cert_de(&certs, "fermat"), "el tamper se aplicó");
    let v = abada_kernel::verifica(&fermat, CONJETURA).expect("cert parsea");
    assert!(!v.valido, "el testigo falso es DETECTADO: {}", v.razon);
    assert!(
        v.razon.contains("no coincide con el del kernel"),
        "la discrepancia del punto es el motivo: {}",
        v.razon
    );
}

#[test]
fn m61_el_kernel_rechaza_el_dominio_alterado() {
    let (_, certs) = refuta(CONJETURA, 100_000);
    let mono = cert_de(&certs, "mono").replace("[[1,1000]]", "[[1,999]]");
    let v = abada_kernel::verifica(&mono, CONJETURA).expect("cert parsea");
    assert!(!v.valido, "el dominio alterado es DETECTADO contra el módulo: {}", v.razon);
    assert!(v.razon.contains("el módulo dice [1, 1000]"), "el módulo manda: {}", v.razon);
}

#[test]
fn m61_el_kernel_rechaza_el_hash_equivocado() {
    let (_, certs) = refuta(CONJETURA, 100_000);
    let mono = cert_de(&certs, "mono");
    let h: u64 = mono
        .split("\"modulo\": ")
        .nth(1)
        .unwrap()
        .split(',')
        .next()
        .unwrap()
        .parse()
        .expect("hash numérico");
    let mono_falso = mono.replacen(&format!("\"modulo\": {}", h), &format!("\"modulo\": {}", h + 1), 1);
    let v = abada_kernel::verifica(&mono_falso, CONJETURA).expect("cert parsea");
    assert!(!v.valido, "el lazo cert↔módulo roto es DETECTADO: {}", v.razon);
    assert!(v.razon.contains("el hash del módulo no coincide"), "el motivo es el hash: {}", v.razon);
}

#[test]
fn m61_el_kernel_rechaza_la_propiedad_desconocida() {
    let (_, certs) = refuta(CONJETURA, 100_000);
    let fantasma = cert_de(&certs, "mono").replace("\"propiedad\": \"mono\"", "\"propiedad\": \"fantasma\"");
    let r = abada_kernel::verifica(&fantasma, CONJETURA);
    assert!(r.is_err(), "sin propiedad que verificar → error de infraestructura");
    assert!(
        r.unwrap_err().contains("no declara la propiedad `fantasma`"),
        "el motivo nombra la propiedad"
    );
}

#[test]
fn m61_el_kernel_rechaza_el_presupuesto_recortado() {
    let (_, certs) = refuta(CONJETURA, 100_000);
    // el certificado fermat refuta en la hoja 3325 — con presupuesto 10 el
    // kernel no llega: veredictos discrepan → tamper DETECTADO
    let fermat = cert_de(&certs, "fermat").replace("\"presupuesto\": 100000", "\"presupuesto\": 10");
    let v = abada_kernel::verifica(&fermat, CONJETURA).expect("cert parsea");
    assert!(!v.valido, "el presupuesto recortado cambia el veredicto del kernel: {}", v.razon);
    // 10 hojas alcanzan (1,1,c=1..10) sin contraejemplo y el agotamiento
    // honesto (la hoja 11 no hay presupuesto) — AGOTADO, jamás inventa
    assert_eq!(v.veredicto_kernel, "agotado", "sin presupuesto no hay veredicto: {}", v.veredicto_kernel);
}

#[test]
fn m61_el_sombreado_de_binders_es_el_binder_visible() {
    // exists n in 1..3, n in 4..6 — el sombreado legítimo: el testigo es
    // el binder INTERIOR (de Bruijn: la distancia al más cercano).
    let src = "module m61b;\n\
               property sombra (v : Decimal<4, 0>) : exists n in 1..3, n in 4..6 : n >= 4;\n\
               function eco (x : Decimal<4, 0> where 1..9) -> Decimal<4, 0>\n\
               is\n\
               begin\n\
                   return x;\n\
               end eco;\n\
               ";
    let (ok, certs) = refuta(src, 100_000);
    assert!(ok, "el sombreado tipa y pasa: certs = {:?}", certs);
    let sombra = cert_de(&certs, "sombra");
    assert!(
        sombra.contains("\"dominio\": [[1,3],[4,6]]"),
        "los dos binders con sus dominios: {}",
        sombra
    );
    // LA PODA decidió por dominios ([4..6] ≥ 4 siempre): testigo null y
    // podados = 9 — el certificado honesto del camino sin enumeración
    assert!(sombra.contains("\"veredicto\": \"demostrado\""), "demostrado: {}", sombra);
    assert!(sombra.contains("\"podados_octagono\": 9"), "la poda venció al sombreado: {}", sombra);
    assert!(sombra.contains("\"testigo\": null"), "el intervalo no elige puntos: {}", sombra);
    let v = abada_kernel::verifica(&sombra, src).expect("cert parsea");
    assert!(v.valido, "el kernel re-enumera TODO y coincide: {} (kernel: {:?})", v.razon, v.punto);
    assert_eq!(v.punto.as_ref().map(|p| p.len()), Some(1), "un binder visible en el punto de Bruijn");
}

#[test]
fn m61_la_cota_dependiente_viaja_como_null() {
    let src = "module m61c;\n\
               property triangulo (v : Decimal<4, 0>) : all i in 1..10, j in i..10 : j >= i;\n\
               function eco (x : Decimal<4, 0> where 1..9) -> Decimal<4, 0>\n\
               is\n\
               begin\n\
                   return x;\n\
               end eco;\n\
               ";
    let (ok, certs) = refuta(src, 100_000);
    assert!(ok, "el triángulo pasa: certs = {:?}", certs);
    let tri = cert_de(&certs, "triangulo");
    assert!(
        tri.contains("\"dominio\": [[1,10],null]"),
        "la cota dependiente es null en el certificado: {}",
        tri
    );
    assert!(tri.contains("\"veredicto\": \"demostrado\""), "55 hojas exactas: {}", tri);
    let v = abada_kernel::verifica(&tri, src).expect("cert parsea");
    assert!(v.valido, "el kernel DERIVA la cota del módulo: {}", v.razon);
}

#[test]
fn m61_el_agotado_coincide_con_el_kernel() {
    let src = "module m61d;\n\
               property grande (v : Decimal<7, 0>) : all n in 1..2000 : n * n >= n;\n\
               function eco (x : Decimal<7, 0> where 1..999) -> Decimal<7, 0>\n\
               is\n\
               begin\n\
                   return x;\n\
               end eco;\n\
               ";
    // presupuesto 1000 < dominio 2000: el checker se agota en la hoja 1000
    // y el kernel — con el MISMO presupuesto — se agota en la MISMA hoja
    let (ok, certs) = refuta(src, 1_000);
    assert!(ok, "el agotado NO es un error del módulo: certs = {:?}", certs);
    let grande = cert_de(&certs, "grande");
    assert!(grande.contains("\"veredicto\": \"agotado\""), "honesto: {}", grande);
    assert!(grande.contains("\"evaluados\": 1000"), "las hojas gastadas: {}", grande);
    assert!(grande.contains("\"testigo\": null"), "sin veredicto no hay testigo: {}", grande);
    let v = abada_kernel::verifica(&grande, src).expect("cert parsea");
    assert!(v.valido, "mismo presupuesto → mismo agotamiento: {}", v.razon);
    assert_eq!(v.veredicto_kernel, "agotado", "el kernel también se queda sin hojas");
}

#[test]
fn m61_el_dominio_vacio_certifica_la_vacuidad() {
    let src = "module m61e;\n\
               property vacuo (v : Decimal<4, 0>) : all n in 5..3 : n >= 1000;\n\
               property vacio (v : Decimal<4, 0>) : exists n in 5..3 : n >= 1;\n\
               function eco (x : Decimal<4, 0> where 1..9) -> Decimal<4, 0>\n\
               is\n\
               begin\n\
                   return x;\n\
               end eco;\n\
               ";
    let (ok, certs) = refuta(src, 100_000);
    assert!(ok, "la convención matemática pasa: certs = {:?}", certs);
    let vacuo = cert_de(&certs, "vacuo");
    assert!(vacuo.contains("\"veredicto\": \"demostrado\""), "all vacuo es verdadero: {}", vacuo);
    assert!(vacuo.contains("\"evaluados\": 0"), "cero hojas: {}", vacuo);
    let vacio = cert_de(&certs, "vacio");
    assert!(vacio.contains("\"veredicto\": \"refutado\""), "exists vacuo es falso: {}", vacio);
    assert!(vacio.contains("\"testigo\": null"), "sin testigo posible: {}", vacio);
    for c in &certs {
        let v = abada_kernel::verifica(c, src).expect("cert parsea");
        assert!(v.valido, "el kernel conoce la convención vacía: {}", v.razon);
    }
}

#[test]
fn m61_sin_cuantificador_no_hay_certificado() {
    let src = "module m61f;\n\
               property mayor (v : Decimal<4, 2>) : v > 0.00;\n\
               function eco (x : Decimal<4, 2> where 1.00 .. 9.00) -> Decimal<4, 2>\n\
                   ensures mayor(x);\n\
               is\n\
               begin\n\
                   return x;\n\
               end eco;\n\
               ";
    let (ok, certs) = refuta(src, 100_000);
    assert!(ok, "el módulo con descarga normal pasa");
    assert!(certs.is_empty(), "sin cuantificador acotado no hay barrido: {:?}", certs);
}

#[test]
fn m61_el_json_malformado_es_error_honesto() {
    // certificado truncado → error de infraestructura (nunca un veredicto)
    let r = abada_kernel::verifica("{ \"modulo\": 1", CONJETURA);
    assert!(r.is_err(), "el JSON truncado no emite veredicto");
    // campo ausente → error
    let r2 = abada_kernel::verifica("{ \"modulo\": 5 }", CONJETURA);
    assert!(r2.is_err() && r2.unwrap_err().contains("falta el campo"), "el esquema es estricto");
}
