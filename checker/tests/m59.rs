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

// ═══ FASE 3 — EL TIPADO CONSULTA LA DBM (el retiro del parche M25) ════════

#[test]
fn m59_x_menos_x_tipa_por_la_diagonal_sin_parche() {
    // RFC-0005 §4.1: el parche M25 (identidad shallow en infer_bin) está
    // RETIRADO — `x − x` infiere [0, 0] porque la DIAGONAL de la DBM es 0
    // por construcción y el tipado la consulta. Cae en `where 0..0`.
    let (ok, _ns) = notas(
        "module m59r;\n\
         function reflexiva (x : Decimal<12, 6>) -> Decimal<15, 6> where 0.0 .. 0.0 is\n\
         begin\n\
             return x - x;\n\
         end reflexiva;\n\
         ",
    );
    assert!(ok, "x − x tipa [0,0] por la diagonal de la DBM (sin parche)");
}

#[test]
fn m59_el_tipado_consulta_la_correlacion() {
    // IMPOSIBLE para el dominio de intervalos (con o sin parche M25):
    // `x − y` con `y = x` — la frontera da [−8, 8], la DBM da [0, 0]
    // exacto; el tipado la consulta y el retorno cabe en `where 0..0`.
    let (ok, _ns) = notas(
        "module m59c3;\n\
         function par (x : Decimal<4, 2> where 1.00 .. 9.00) -> Decimal<4, 2> where 0.00 .. 0.00 is\n\
         begin\n\
             let y = x;\n\
             return x - y;\n\
         end par;\n\
         ",
    );
    assert!(ok, "la correlación alimenta el TIPADO: x − y = 0 con y = x");
}

#[test]
fn m59_la_clausula_relacional_hereda_su_veredicto() {
    // fase 3 — la cláusula `menor(i, n)` NO es expresable por el llamador
    // (sus args son un local del callee): SIN E0209 espurio en el call
    // site — hereda el veredicto de la firma (la firma la demostró) y el
    // audit no reporta obligación sin descargador.
    let m = parse_module(
        "module m59h;\n\
         property menor (i : Decimal<4, 2>, n : Decimal<4, 2>) : i < n;\n\
         function f (n : Decimal<4, 2> where 2.00 .. 10.00) -> Decimal<4, 2>\n\
             ensures menor(i, n);\n\
         is\n\
         begin\n\
             let i = n - 1.00;\n\
             return i;\n\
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
    assert!(out.ok, "sin E0209 espurio: {:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
    assert!(
        out.undischarged_call_obligations.is_empty(),
        "la firma la descargó: sin obligaciones huérfanas {:?}",
        out.undischarged_call_obligations
    );
}

#[test]
fn m59_la_obligacion_relativa_es_honesta_en_el_audit() {
    // fase 3 — la cláusula FALSA relativa (`fuerte(i, n)` con i = n − 1)
    // no es demostrable NI expresable: la firma la deja como obligación,
    // el call site la hereda y la RECONCILIACIÓN del audit la reporta
    // huérfana (el veredicto jamás puede ser CONFIANZA COMPLETA).
    let m = parse_module(
        "module m59o;\n\
         property fuerte (i : Decimal<4, 2>, n : Decimal<4, 2>) : i < n - 1.50;\n\
         function f (n : Decimal<4, 2> where 2.00 .. 10.00) -> Decimal<4, 2>\n\
             ensures fuerte(i, n);\n\
         is\n\
         begin\n\
             let i = n - 1.00;\n\
             return i;\n\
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
    assert!(out.ok, "sin E0209 espurio (el llamador no puede ajustar un local ajeno)");
    assert_eq!(
        out.undischarged_call_obligations,
        vec![("f".to_string(), "fuerte".to_string())],
        "la obligación relativa queda huérfana y el audit la ve"
    );
}

#[test]
fn m59_el_falso_acepte_posicional_no_existe() {
    // fase 3 — el arg NO-Ident (`pos(1.00 - x)`) jamás se enlaza por
    // posición al primer arg de la llamada (el falso-acepte latente de la
    // rc.2: la cláusula `1 − x >= 0` es FALSA para x = 5 y el enlace
    // posicional habría probado `5 >= 0`). Hoy: hereda, no descarga.
    // RFC-0006 fase A: el `>` estricto con v ∈ [−8, 0] (frontera hi = 0)
    // ahora se REFUTA en la firma (E0209 honesto) — el `>=` conserva el
    // SOLAPE que este test ejercita (None → obligación huérfana).
    let m = parse_module(
        "module m59p;\n\
         property pos (v : Decimal<4, 2>) : v >= 0.00;\n\
         function f (x : Decimal<4, 2> where 1.00 .. 9.00) -> Decimal<4, 2>\n\
             ensures pos(1.00 - x);\n\
         is\n\
         begin\n\
             return x;\n\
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
    assert!(out.ok, "sin E0209 espurio: {:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
    assert_eq!(
        out.undischarged_call_obligations,
        vec![("f".to_string(), "pos".to_string())],
        "la cláusula falsa con arg no expresable queda huérfana (honesto)"
    );
}

// ═══ LA BATERÍA RELACIONAL DEL GENERADOR (RFC-0005 §5.4) ═════════════════

struct Lcg59(u64);
impl Lcg59 {
    fn below(&mut self, n: u64) -> u64 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 1) % n.max(1)
    }
}

/// Familias deterministas de programas relacionales con la verdad del
/// generador: la transferencia (`z = x`) conserva la demostrabilidad del
/// intervalo; el par (`i = n − 1`) compra `i < n`; el false del par
/// (`i < n − 1.50`) se queda honesto; el arg no expresable hereda.
/// El TRI-ESTADO del RFC-0006 divide el falso: el solape es obligación
/// y la frontera violada en todo el dominio es REFUTACIÓN (E0209).
#[test]
fn m59_la_bateria_relacional_del_generador() {
    let mut rng = Lcg59(0x0C59_2027);
    let mut demostradas = 0u32;
    let mut obligaciones = 0u32;
    let mut refutadas = 0u32;
    for _ in 0..15 {
        let lo = 1 + rng.below(5) as i128; // 1..5
        let hi = lo + 4 + rng.below(6) as i128; // lo+4..lo+9
        let fmt = |v: i128| -> String {
            let ent = v / 100;
            let dec = v.rem_euclid(100);
            format!("{}.{}", ent, format!("{:02}", dec))
        };
        // familia A: la transferencia — p(z) ≡ p(x). El TRI-ESTADO
        // (RFC-0006 fase A) parte el «falso» antiguo en dos honestos:
        // el SOLAPE (k = hi − 1, algún v lo cumple) queda OBLIGACIÓN;
        // la FRONTERA violada en todo el dominio (k = hi, v > hi jamás)
        // se REFUTA en la firma (E0209 — ninguna llamada la descarga).
        for (k, clase) in [
            (lo * 100 - 100, "demostrada"),
            (hi * 100 - 100, "obligacion"),
            (hi * 100, "refutada"),
        ] {
            let src = format!(
                "module m59g;\n\
                 property p (v : Decimal<4, 2>) : v > {};\n\
                 function f (x : Decimal<4, 2> where {} .. {}) -> Decimal<4, 2>\n\
                     ensures p(z);\n\
                 is\n\
                 begin\n\
                     let z = x;\n\
                     return z;\n\
                 end f;\n\
                 ",
                fmt(k),
                fmt(lo * 100),
                fmt(hi * 100)
            );
            let m = parse_module(&src).expect("parse fam A");
            let out = check::check_project(&m, &[], false);
            let mut ns = out.notes.join("\n");
            for d in &out.diags {
                ns.push('\n');
                ns.push_str(&d.render());
            }
            let ok = out.ok;
            match clase {
                "demostrada" => {
                    assert!(ok, "fam A aceptada (k={})", k);
                    assert!(ns.contains("property p DEMOSTRADA en la firma"), "A demostrada: {}", ns);
                    demostradas += 1;
                }
                "obligacion" => {
                    assert!(ok, "fam A solape honesto (k={})", k);
                    assert!(ns.contains("property p NO demostrable"), "A honesta: {}", ns);
                    obligaciones += 1;
                }
                _ => {
                    assert!(!ok, "fam A frontera violada refuta (k={})", k);
                    assert!(
                        ns.contains("E0209") && ns.contains("refutada en la firma"),
                        "A refutada: {}",
                        ns
                    );
                    refutadas += 1;
                }
            }
        }
        // familia B: el par — i = n − 1 compra i < n; el falso se queda
        for (delta, espera) in [(0, true), (150, false)] {
            let (ok, ns) = notas(&format!(
                "module m59i;\n\
                 property menor (i : Decimal<4, 2>, n : Decimal<4, 2>) : i < n - {};\n\
                 function f (n : Decimal<4, 2> where {} .. {}) -> Decimal<4, 2>\n\
                     ensures menor(i, n);\n\
                 is\n\
                 begin\n\
                     let i = n - 1.00;\n\
                     return i;\n\
                 end f;\n\
                 ",
                fmt(delta),
                fmt(lo * 100),
                fmt(hi * 100)
            ));
            assert!(ok, "fam B aceptada (delta={})", delta);
            if espera {
                assert!(ns.contains("property menor DEMOSTRADA"), "B demostrada: {}", ns);
                demostradas += 1;
            } else {
                assert!(ns.contains("property menor NO demostrable"), "B honesta: {}", ns);
                obligaciones += 1;
            }
        }
    }
    assert_eq!(demostradas, 30, "las verdaderas se demuestran");
    assert_eq!(obligaciones, 30, "los solapes quedan como obligaciones");
    assert_eq!(refutadas, 15, "las fronteras violadas se refutan (E0209)");
}

// ═══ FASE 4 — LA DESCARGA RELACIONAL CRUZA LA FRONTERA ═══════════════════

const F1_FRONTERA: &str = concat!(
    "module m59f1;\n",
    "property menor (i : Decimal<4, 2>, n : Decimal<4, 2>) : i < n;\n",
    "function f (a : Decimal<4, 2> where 1.00 .. 9.00, b : Decimal<4, 2> where 2.00 .. 10.00) -> Decimal<4, 2>\n",
    "    ensures menor(a, b);\n",
    "is\n",
    "begin\n",
    "    return a;\n",
    "end f;\n",
    "\n",
    "function llamador (n : Decimal<4, 2> where 2.00 .. 10.00) -> Decimal<4, 2> is\n",
    "begin\n",
    "    let i = n - 1.00;\n",
    "    return f(i, n);\n",
    "end llamador;\n",
);

#[test]
fn m59_la_descarga_relacional_cruza_la_frontera() {
    // RFC-0005 fase 4: la firma NO puede demostrar `menor(a, b)` (a y b
    // independientes) → obligación; el CALL SITE la descarga con la DBM
    // del LLAMADOR (i = n − 1 exacto) — los intervalos posicionales
    // [1..9] vs [2..10] jamás podrían. El par cruza la frontera.
    let m = parse_module(F1_FRONTERA).expect("parse");
    let out = check::check_project(&m, &[], false);
    assert!(out.ok, "el call site con correlación pasa: {:?}", out.diags.iter().map(|d| d.render()).collect::<Vec<_>>());
    assert!(
        out.notes.iter().any(|n| n.contains("property menor DESCARGADA en call site")),
        "la cláusula se descargó en el call site con la DBM del llamador: {:?}",
        out.notes
    );
    assert!(
        out.undischarged_call_obligations.is_empty(),
        "sin obligaciones huérfanas: {:?}",
        out.undischarged_call_obligations
    );
}

#[test]
fn m59_la_descarga_relacional_falsa_es_honesta() {
    // SOUNDNESS cross-frontera: el falso relacional (`a < b − 1.50` con
    // i = n − 1 pasado) NO se descarga — la DBM del llamador sabe que
    // i − (n − 1.50) = 0.50 > 0 y el E0209 sale con el contraejemplo.
    let src = F1_FRONTERA
        .replace("property menor", "property fuerte")
        .replace("i < n;", "i < n - 1.50;")
        .replace("ensures menor(a, b);", "ensures fuerte(a, b);");
    let m = parse_module(&src).expect("parse");
    let out = check::check_project(&m, &[], false);
    assert!(!out.ok, "el falso relacional NO se acepta");
    let e = out.diags.iter().map(|d| d.render()).collect::<Vec<_>>().join("\n");
    assert!(e.contains("E0209"), "E0209 honesto: {}", e);
}

#[test]
fn m59_sin_correlacion_el_tipado_rechaza_honesto() {
    // Sin relación en el llamador (x, y independientes), el argumento y
    // ∈ [1..9] NO cabe en b where 2..10 → E0501 del tipado (la frontera
    // conservadora vigente; la cláusula jamás llega a evaluarse).
    let src = F1_FRONTERA.replace(
        "function llamador (n : Decimal<4, 2> where 2.00 .. 10.00) -> Decimal<4, 2> is\nbegin\n    let i = n - 1.00;\n    return f(i, n);",
        "function llamador (x : Decimal<4, 2> where 1.00 .. 9.00, y : Decimal<4, 2> where 1.00 .. 9.00) -> Decimal<4, 2> is\nbegin\n    return f(x, y);",
    );
    let m = parse_module(&src).expect("parse");
    let out = check::check_project(&m, &[], false);
    assert!(!out.ok, "sin correlación, el tipado rechaza");
    let e = out.diags.iter().map(|d| d.render()).collect::<Vec<_>>().join("\n");
    assert!(e.contains("E0501"), "E0501 del tipado: {}", e);
}
