//! Batería M60: LOS CUANTIFICADORES ACOTADOS del refutador exacto
//! (RFC-0006 fase A) — `all`/`exists` con poda de dominio completo y
//! enumeración exacta con presupuesto, testigos y contraejemplos EXACTOS.
//!
//! * `all n in 1..1000 : n*n >= n` DEMOSTRADO (la poda de dominio
//!   completo falla — n*n es no lineal y los intervalos dejan ver el
//!   −0 — y la ENUMERACIÓN exacta decide: cada punto evalúa exacto).
//! * `exists x in 10..20 : x*x = 169` DEMOSTRADO con TESTIGO (x = 13).
//! * Fermat n = 2 en 1..40 REFUTADO: `all a, b, c : a*a + b*b /= c*c`
//!   es falso — el contraejemplo EXACTO es el ternario pitagórico
//!   clásico (a = 3, b = 4, c = 5), no un intervalo: el testigo es
//!   re-ejecutable (la promesa del RFC-0006).
//! * La refutación por INTERVALOS (sin cuantificador) también es
//!   honesta: `v > 10.00` con v ∈ [1..9] es E0209 en la firma — la
//!   propiedad es falsa en su definición y NINGUNA llamada puede
//!   descargarla (reportar «obligación» sería mentir).
//! * El presupuesto (100 000 hojas) y la cota malformada son la familia
//!   honesta E0904/E0905 — el checker se rinde con la región alcanzada,
//!   jamás inventa un veredicto.
//! * El dominio VACÍO sigue la convención matemática: `all` en 5..3 es
//!   verdadero vacuo; `exists` en 5..3 es falso (refutado, sin hojas).
//! * El binder ANIDADO comparte su punto: `all i in 1..10, j in i..10
//!   : j >= i` — la cota del binder interno evalúa el PUNTO del externo.
//! * El TRI-ESTADO cierra la grieta del `not`: `not (a = b)` con
//!   solape es None HONESTO (ni demostrado ni refutado) — el falso-acepte
//!   del `Some(false)` heredado es imposible; con dominios DISJUNTOS la
//!   refutación de `=` alimenta al `not` y DEMUESTRA.

use abada_checker::app::check;
use abada_checker::syntax::parse_module;

/// El pipeline completo: parse → check → (ok, texto combinado de
/// notas + diagnósticos renderizados — un solo lugar donde buscar).
fn salida(src: &str) -> (bool, String) {
    let m = parse_module(src).expect("el parse debe pasar");
    let out = check::check_project(&m, &[], false);
    let mut txt = out.notes.join("\n");
    for d in &out.diags {
        txt.push('\n');
        txt.push_str(&d.render());
    }
    (out.ok, txt)
}

fn src_mono() -> String {
    // ORÁCULO 1: la monotonía de n² en el dominio exacto — la poda de
    // dominio completo NO decide (n*n deja ver el −0 en el intervalo)
    // y la enumeración de 1000 hojas exactas decide TODO verdadero.
    "module m60a;\n\
     property mono (v : Decimal<5, 0>) : all n in 1..1000 : n * n >= n;\n\
     function f (x : Decimal<5, 0> where 1..999) -> Decimal<5, 0>\n\
         ensures mono(x);\n\
     is\n\
     begin\n\
         return x;\n\
     end f;\n\
     "
    .to_string()
}

fn src_cuad() -> String {
    // ORÁCULO 2: el testigo del exists — x = 13 con 13*13 = 169 exacto.
    "module m60b;\n\
     property cuad (v : Decimal<5, 0>) : exists x in 10..20 : x * x = 169;\n\
     function f (x : Decimal<5, 0> where 1..999) -> Decimal<5, 0>\n\
         ensures cuad(x);\n\
     is\n\
     begin\n\
         return x;\n\
     end f;\n\
     "
    .to_string()
}

fn src_fermat() -> String {
    // ORÁCULO 3: Fermat n = 2 en 1..40 — falso; el contraejemplo exacto
    // es el ternario pitagórico (3, 4, 5): 9 + 16 = 25.
    "module m60c;\n\
     property fermat (a : Decimal<4, 0>, b : Decimal<4, 0>, c : Decimal<4, 0>) : all a in 1..40, b in 1..40, c in 1..40 : a * a + b * b /= c * c;\n\
     function g () -> Decimal<4, 0>\n\
         ensures fermat(0, 0, 0);\n\
     is\n\
     begin\n\
         return 0;\n\
     end g;\n\
     "
    .to_string()
}

fn src_falso_acotado() -> String {
    // ORÁCULO 4 (sin cuantificador): la refutación por INTERVALOS en la
    // firma — v > 10.00 con v ∈ [1..9] es falso en TODO el dominio:
    // E0209 inmediato (ninguna llamada puede descargar una falsa).
    "module m60d;\n\
     property impos (v : Decimal<4, 2>) : v > 10.00;\n\
     function f (x : Decimal<4, 2> where 1.00 .. 9.00) -> Decimal<4, 2>\n\
         ensures impos(x);\n\
     is\n\
     begin\n\
         return x;\n\
     end f;\n\
     "
    .to_string()
}

fn src_presupuesto() -> String {
    // ORÁCULO 5: el dominio de 200 000 puntos agota el presupuesto de
    // 100 000 hojas — E0904 con la región alcanzada (el checker se
    // rinde HONESTAMENTE, jamás concluye sin haber recorrido).
    "module m60e;\n\
     property grande (v : Decimal<7, 0>) : all n in 1..200000 : n * n >= n;\n\
     function f (x : Decimal<7, 0> where 1..999) -> Decimal<7, 0>\n\
         ensures grande(x);\n\
     is\n\
     begin\n\
         return x;\n\
     end f;\n\
     "
    .to_string()
}

fn src_cota_malformada() -> String {
    // ORÁCULO 6: la cota del binder refiere un INTERVALO (el param v) —
    // una cota necesita un PUNTO evaluable: E0905.
    "module m60f;\n\
     property mal (v : Decimal<4, 2>) : all n in 1..v : n >= 1;\n\
     function f (x : Decimal<4, 2> where 1.00 .. 9.00) -> Decimal<4, 2>\n\
         ensures mal(x);\n\
     is\n\
     begin\n\
         return x;\n\
     end f;\n\
     "
    .to_string()
}

fn src_vacio_all() -> String {
    // ORÁCULO 7: el dominio vacío — `all` es verdadero VACUO (la
    // convención matemática: sin estados que violen).
    "module m60g;\n\
     property vacuo (v : Decimal<4, 0>) : all n in 5..3 : n >= 1000;\n\
     function f (x : Decimal<4, 0> where 1..9) -> Decimal<4, 0>\n\
         ensures vacuo(x);\n\
     is\n\
     begin\n\
         return x;\n\
     end f;\n\
     "
    .to_string()
}

fn src_vacio_exists() -> String {
    // ORÁCULO 8: el dominio vacío — `exists` es FALSO (no hay testigo
     // posible sin estados): refutado SIN evaluar una sola hoja.
    "module m60h;\n\
     property vacio (v : Decimal<4, 0>) : exists n in 5..3 : n >= 1;\n\
     function f (x : Decimal<4, 0> where 1..9) -> Decimal<4, 0>\n\
         ensures vacio(x);\n\
     is\n\
     begin\n\
         return x;\n\
     end f;\n\
     "
    .to_string()
}

fn src_anidado() -> String {
    // ORÁCULO 9: el binder anidado comparte el punto del externo — la
    // cota `i..10` del binder interno evalúa la asignación CORRIENTE.
    "module m60i;\n\
     property triangulo (v : Decimal<4, 0>) : all i in 1..10, j in i..10 : j >= i;\n\
     function f (x : Decimal<4, 0> where 1..9) -> Decimal<4, 0>\n\
         ensures triangulo(x);\n\
     is\n\
     begin\n\
         return x;\n\
     end f;\n\
     "
    .to_string()
}

fn src_not_solape() -> String {
    // ORÁCULO 10 (la regresión del tri-estado): `not (a = b)` con
    // intervalos QUE SE SOLAPAN es None HONESTO — la firma registra la
    // obligación (NO la «demuestra» como el falso-acepte antiguo).
    "module m60j;\n\
     property dist (a : Decimal<4, 2>, b : Decimal<4, 2>) : not (a = b);\n\
     function f (x : Decimal<4, 2> where 1.00 .. 9.00, y : Decimal<4, 2> where 2.00 .. 3.00) -> Decimal<4, 2>\n\
         ensures dist(x, y);\n\
     is\n\
     begin\n\
         return x;\n\
     end f;\n\
     "
    .to_string()
}

fn src_not_disjunto() -> String {
    // ORÁCULO 11 (el positivo del tri-estado): con dominios DISJUNTOS la
    // refutación exacta de `=` alimenta al `not` — DEMOSTRADO en firma.
    "module m60k;\n\
     property dist (a : Decimal<4, 2>, b : Decimal<4, 2>) : not (a = b);\n\
     function f (x : Decimal<4, 2> where 1.00 .. 1.00, y : Decimal<4, 2> where 2.00 .. 2.00) -> Decimal<4, 2>\n\
         ensures dist(x, y);\n\
     is\n\
     begin\n\
         return x;\n\
     end f;\n\
     "
    .to_string()
}

#[test]
fn m60_mono_all_demostrada_por_enumeracion() {
    let (ok, txt) = salida(&src_mono());
    assert!(ok, "mono debe demostrarse: {}", txt);
    assert!(
        txt.contains("property mono DEMOSTRADA"),
        "la nota de la firma debe decir DEMOSTRADA: {}",
        txt
    );
}

#[test]
fn m60_cuad_exists_demostrada_con_testigo() {
    let (ok, txt) = salida(&src_cuad());
    assert!(ok, "cuad debe demostrarse (testigo x = 13): {}", txt);
    assert!(
        txt.contains("property cuad DEMOSTRADA"),
        "la nota de la firma debe decir DEMOSTRADA: {}",
        txt
    );
}

#[test]
fn m60_fermat_refutada_con_ternario_345() {
    let (ok, txt) = salida(&src_fermat());
    assert!(!ok, "fermat n = 2 es FALSO — el módulo no pasa: {}", txt);
    assert!(
        txt.contains("E0209"),
        "la refutación del `all` es E0209: {}",
        txt
    );
    assert!(
        txt.contains("a = 3, b = 4, c = 5"),
        "el contraejemplo EXACTO es el ternario pitagórico: {}",
        txt
    );
    assert!(
        txt.contains("refutada en la firma"),
        "la falsedad se descubre en la PROPIA firma: {}",
        txt
    );
}

#[test]
fn m60_falso_acotado_refutado_en_la_firma() {
    let (ok, txt) = salida(&src_falso_acotado());
    assert!(
        !ok,
        "v > 10.00 con v ∈ [1..9] es falso en todo el dominio: {}",
        txt
    );
    assert!(
        txt.contains("E0209") && txt.contains("refutada en la firma"),
        "la refutación sin cuantificador también es E0209 en firma: {}",
        txt
    );
    assert!(
        txt.contains("argumentos"),
        "sin cuantificador el contraejemplo son los intervalos: {}",
        txt
    );
}

#[test]
fn m60_presupuesto_agotado_es_e0904() {
    let (ok, txt) = salida(&src_presupuesto());
    assert!(!ok, "200 000 hojas > presupuesto: el módulo no pasa: {}", txt);
    assert!(
        txt.contains("E0904") && txt.contains("presupuesto"),
        "el agotamiento honesto es E0904 con la región: {}",
        txt
    );
}

#[test]
fn m60_cota_malformada_es_e0905() {
    let (ok, txt) = salida(&src_cota_malformada());
    assert!(
        !ok,
        "una cota que refiere un intervalo no evalúa: {}",
        txt
    );
    assert!(
        txt.contains("E0905"),
        "la cota no evaluable es E0905: {}",
        txt
    );
}

#[test]
fn m60_dominio_vacio_all_es_verdadero_vacuo() {
    let (ok, txt) = salida(&src_vacio_all());
    assert!(ok, "all sobre 5..3 es verdadero vacuo: {}", txt);
    assert!(
        txt.contains("property vacuo DEMOSTRADA"),
        "la convención matemática: {}",
        txt
    );
}

#[test]
fn m60_dominio_vacio_exists_es_falso() {
    let (ok, txt) = salida(&src_vacio_exists());
    assert!(
        !ok,
        "exists sobre 5..3 no tiene testigo posible: {}",
        txt
    );
    assert!(
        txt.contains("E0209") && txt.contains("refutada en la firma"),
        "el exists vacuo se refuta sin hojas: {}",
        txt
    );
}

#[test]
fn m60_anidado_comparte_el_punto_del_externo() {
    let (ok, txt) = salida(&src_anidado());
    assert!(ok, "j >= i con j ∈ i..10 vale para todo par: {}", txt);
    assert!(
        txt.contains("property triangulo DEMOSTRADA"),
        "el binder interno lee la asignación corriente: {}",
        txt
    );
}

#[test]
fn m60_not_con_solape_es_ninguno_honesto() {
    let (ok, txt) = salida(&src_not_solape());
    assert!(
        ok,
        "el solape [1..9] vs [2..3] NO se decide — obligación honesta: {}",
        txt
    );
    assert!(
        txt.contains("property dist NO demostrable en la firma"),
        "el tri-estado cierra la grieta: ni demostrado ni refutado: {}",
        txt
    );
    assert!(
        !txt.contains("DEMOSTRADA en la firma") || !txt.contains("dist DEMOSTRADA"),
        "el falso-acepte antiguo está cerrado: {}",
        txt
    );
}

#[test]
fn m60_not_con_disjuntos_se_demuestra() {
    let (ok, txt) = salida(&src_not_disjunto());
    assert!(ok, "[1..1] vs [2..2] son disjuntos: {}", txt);
    assert!(
        txt.contains("property dist DEMOSTRADA"),
        "la refutación exacta de `=` alimenta al `not`: {}",
        txt
    );
}
