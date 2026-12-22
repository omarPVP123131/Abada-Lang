//! Batería M59: LOS ORÁCULOS DE CORRELACIÓN del dominio octagonal
//! (RFC-0005 §4) — programas que el dominio de intervalos NO puede
//! demostrar y el octágono SÍ, con la verdad exacta del generador.
//!
//! * `x − x = 0` — la identidad deja de ser el parche M25 y pasa a
//!   teorema del dominio (la diagonal de la DBM es 0 por construcción).
//! * `let y = x;` transfiere el dominio: la cláusula `ensures pos(y)`
//!   refiere un LOCAL del cuerpo (ANTES de la fase 2 era E9990
//!   "identificador desconocido") — el replay relacional lo enlaza con
//!   su intervalo final exacto.
//! * `let i = n − 1;` con `n where 2..10`: `i < n` DEMOSTRADO (ANTES:
//!   E9990) — la relación del par `i − n = −1` vive en la celda de la
//!   DBM; los intervalos independientes [1..9] vs [2..10] no podían.
//! * LA SUMA del par (`a + b > 0` con `b = a`): la celda de suma de la
//!   DBM decide exacto.
//! * SOUNDNESS: los negativos se mantienen honestos — `i < n − 1.50` es
//!   FALSO (i = n − 1) y NO se demuestra; `x − y > 0` con `x = y − 1`
//!   es FALSO y NO se demuestra (el falso-acepte del espejo ingenuo
//!   −d[f_b][f̄_a] ≡ −U fue cazado en autorevisión y corregido).
//!
//! Los veredictos EXACTOS de la suite previa no cambian: el octágono
//! solo MEJORA a demostrado (el poliedro sobre-aproxima los estados —
//! si todo el poliedro cumple, todo estado del programa cumple).

use abada_checker::app::check;
use abada_checker::syntax::parse_module;

/// El pipeline completo: parse → check → (ok, notas del manifiesto).
fn notas(src: &str) -> (bool, String) {
    let m = parse_module(src).expect("el parse debe pasar");
    let out = check::check_project(&m, &[], false);
    (out.ok, out.notes.join("\n"))
}

fn src_cero() -> String {
    // ORÁCULO 1 (RFC-0005 §4.1): x − x = 0 demostrado — con el parche
    // M25 o, retirado este, como TEOREMA del dominio (la diagonal).
    "module m59a;\n\
     property cero (v : Decimal<4, 2>, w : Decimal<4, 2>) : v - w = 0.00;\n\
     function f (x : Decimal<4, 2> where 1.00 .. 9.00) -> Decimal<4, 2>\n\
         ensures cero(x, x);\n\
     is\n\
     begin\n\
         return x;\n\
     end f;\n\
     ".to_string()
}

fn src_transfer() -> String {
    // ORÁCULO 2 (RFC-0005 §4.2): `y = x` transfiere el dominio — la
    // cláusula refiere el LOCAL y (ANTES de la fase 2: E9990).
    "module m59b;\n\
     property pos (v : Decimal<4, 2>) : v > 0.00;\n\
     function f (x : Decimal<4, 2> where 1.00 .. 9.00) -> Decimal<4, 2>\n\
         ensures pos(y);\n\
     is\n\
     begin\n\
         let y = x;\n\
         return y;\n\
     end f;\n\
     ".to_string()
}

fn src_par() -> String {
    // ORÁCULO 3 (RFC-0005 §4.3): `i = n − 1` acota el par — `i < n`
    // demostrado por la celda d[(+i)][(+n)] = −1.00 de la DBM (ANTES: E9990).
    "module m59c;\n\
     property menor (i : Decimal<4, 2>, n : Decimal<4, 2>) : i < n;\n\
     function f (n : Decimal<4, 2> where 2.00 .. 10.00) -> Decimal<4, 2>\n\
         ensures menor(i, n);\n\
     is\n\
     begin\n\
         let i = n - 1.00;\n\
         return i;\n\
     end f;\n\
     ".to_string()
}

#[test]
fn m59_x_menos_x_es_cero_en_firma() {
    let (ok, ns) = notas(&src_cero());
    assert!(ok, "x − x = 0 aceptado: {}", ns);
    assert!(
        ns.contains("property cero DEMOSTRADA en la firma"),
        "la identidad demostrada en la firma: {}",
        ns
    );
}

#[test]
fn m59_y_x_transfiere_el_dominio_en_firma() {
    // El ANTES (fase 1): E9990 "identificador desconocido: y" — el
    // dominio de intervalos ni siquiera podía EXPRESAR el oráculo.
    let (ok, ns) = notas(&src_transfer());
    assert!(ok, "el módulo con la cláusula sobre el local: {}", ns);
    assert!(
        ns.contains("property pos DEMOSTRADA en la firma"),
        "y = x transfiere el dominio: {}",
        ns
    );
}

#[test]
fn m59_i_n_menos_uno_acota_el_par() {
    // El ANTES (fase 1): E9990 "identificador desconocido: i"; con
    // intervalos independientes [1..9] vs [2..10] el `i < n` NO era
    // demostrable jamás — la correlación comprada por la DBM.
    let (ok, ns) = notas(&src_par());
    assert!(ok, "el módulo con el par acotado: {}", ns);
    assert!(
        ns.contains("property menor DEMOSTRADA en la firma"),
        "i = n − 1 ⟹ i < n demostrado: {}",
        ns
    );
}

#[test]
fn m59_la_suma_del_par_entra_por_la_celda() {
    // RFC-0005 §4.4: `x + z > 0` con `z = x` y `x where 1..9` — la suma
    // del par (2x ≥ 2.00) sale de la celda de suma de la DBM.
    let (ok, ns) = notas(&format!(
        "module m59d;\n\
         property suma (a : Decimal<4, 2>, b : Decimal<4, 2>) : a + b > 0.00;\n\
         function f (x : Decimal<4, 2> where 1.00 .. 9.00) -> Decimal<4, 2>\n\
             ensures suma(x, z);\n\
         is\n\
         begin\n\
             let z = x;\n\
             return z;\n\
         end f;\n\
         "
    ));
    assert!(ok, "la suma del par aceptada: {}", ns);
    assert!(
        ns.contains("property suma DEMOSTRADA en la firma"),
        "a + b > 0 por la celda de suma: {}",
        ns
    );
}

#[test]
fn m59_el_negativo_del_par_se_mantiene_honesto() {
    // SOUNDNESS: `i < n − 1.50` es FALSO (i = n − 1 exacto ⟹ i − n +
    // 1.50 = 0.50 > 0) — el octágono NO debe demostrarlo.
    let (ok, ns) = notas(
        "module m59n;\n\
         property fuerte (i : Decimal<4, 2>, n : Decimal<4, 2>) : i < n - 1.50;\n\
         function f (n : Decimal<4, 2> where 2.00 .. 10.00) -> Decimal<4, 2>\n\
             ensures fuerte(i, n);\n\
         is\n\
         begin\n\
             let i = n - 1.00;\n\
             return i;\n\
         end f;\n\
         ",
    );
    assert!(ok, "el negativo es obligación, no error: {}", ns);
    assert!(
        ns.contains("property fuerte NO demostrable en la firma"),
        "el falso NO se demuestra: {}",
        ns
    );
}

#[test]
fn m59_el_falso_acepte_del_espejo_no_existe() {
    // SOUNDNESS (la grieta que la autorevisión cazó): `x − y > 0` con
    // `x = y − 1` es FALSO; la cota inferior ingenua −d[f_b][f̄_a] ≡ −U
    // lo habría "demostrado" cuando U < 0 — la fórmula correcta
    // −d[f̄_a][f_b] lo mantiene honesto.
    let (ok, ns) = notas(
        "module m59f;\n\
         property mayor (a : Decimal<4, 2>, b : Decimal<4, 2>) : a - b > 0.00;\n\
         function f (y : Decimal<4, 2> where 2.00 .. 10.00) -> Decimal<4, 2>\n\
             ensures mayor(x, y);\n\
         is\n\
         begin\n\
             let x = y - 1.00;\n\
             return x;\n\
         end f;\n\
         ",
    );
    assert!(ok, "el negativo es obligación, no error: {}", ns);
    assert!(
        ns.contains("property mayor NO demostrable en la firma"),
        "el falso acepte del espejo ingenuo NO existe: {}",
        ns
    );
}

#[test]
fn m59_el_where_del_param_sigue_decidiendo_el_tipado() {
    // La PROYECCIÓN manda (RFC-0005 §3): el tipado del call site sigue
    // en el dominio de intervalos — un where estrecho alrededor de un
    // punto sigue E0501 igual que en la rc.2 (los oráculos exactos de la
    // suite NO cambian).
    let m = parse_module(
        "module m59t;\n\
         property pos (v : Decimal<4, 2>) : v > 0.00;\n\
         function f (x : Decimal<4, 2> where 1.00 .. 9.00) -> Decimal<4, 2>\n\
             ensures pos(y);\n\
         is\n\
         begin\n\
             let y = x;\n\
             return y;\n\
         end f;\n\
         \n\
         function llamador () -> Decimal<4, 2> is\n\
         begin\n\
             return f(5.00);\n\
         end llamador;\n\
         ",
    )
    .expect("parse");
    let out = check::check_project(&m, &[], false);
    // el call site de f: la cláusula pos(y) instancia posicionalmente —
    // el módulo COMPLETO pasa (la descarga por posición del arg real).
    assert!(out.ok, "el módulo con call site pasa: {:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
}
