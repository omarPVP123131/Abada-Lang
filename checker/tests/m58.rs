//! Batería M58: FUZZING DE SOUNDNESS — la evidencia estadística (agenda del
//! revisor, punto 4; RFC-0004 §7).
//!
//! El generador construye programas Ábada con valor verdadero CONOCIDO
//! (aritmética exacta i128 en el propio generador — las mismas álgebras
//! que el kernel, así que sus intervalos DEBEN coincidir) y somete al
//! checker a tres invariantes:
//!
//! * S1 — jamás un falso ACEPTO: si el módulo con `ensures` es aceptado,
//!   el valor verdadero DEBE cumplir la propiedad.
//! * S2 — jamás un falso RECHAZO mentiroso: si el call site de un argumento
//!   LITERAL es rechazado con E0209, el valor verdadero DEBE violar la
//!   propiedad y el contraejemplo debe citar el intervalo REAL (rc.2).
//! * S3 — la reconciliación de la grieta A vive: módulo aceptado con
//!   obligación de firma sin descarga NO existe (o la firma la demostró
//!   o el call site la descargó).
//!
//! Más robustez: sopa aleatoria de bytes al parser y al checker — jamás
//! un pánico (Ok o Err, nunca crash).
//!
//! Todo DETERMINISTA: semillas fijas → el corpus es reproducible bit a
//! bit (la filosofía del proyecto; el test de determinismo lo vigila).
//! Un fallo imprime el PROGRAMA COMPLETO: el repro viene de serie.

use abada_checker::app::check;
use abada_checker::syntax::parse_module;

/// LCG determinista (la misma familia que std.random del lenguaje).
struct Lcg(u64);

impl Lcg {
    fn next(&mut self) -> u64 {
        self.0 = self
            .0
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        self.0
    }
    fn below(&mut self, n: u64) -> u64 {
        (self.next() >> 1) % n.max(1)
    }
}

/// Árbol de expresión PURO: literales, `x`, negación y + - * (nada que
/// llame, indexe o produzca texto — la pureza que la propagación rc.2
/// exige, por construcción).
enum Tree {
    Lit(i128, u32),
    Var,
    Neg(Box<Tree>),
    Bin(u8, Box<Tree>, Box<Tree>), // ADD · SUB · MUL
}

const ADD: u8 = 0;
const SUB: u8 = 1;
const MUL: u8 = 2;

/// Intervalo + escala del nodo — la MISMA álgebra del kernel, exacta en
/// i128 (magnitudes acotadas por generación): align por potencias de 10,
/// mul con productos de extremos min/max, sub cruzado.
fn ev(t: &Tree, lo_i: i128, hi_i: i128, s_param: u32) -> ((i128, i128), u32) {
    match t {
        Tree::Lit(c, s) => ((*c, *c), *s),
        Tree::Var => ((lo_i, hi_i), s_param),
        Tree::Neg(e) => {
            let ((l, h), s) = ev(e, lo_i, hi_i, s_param);
            ((-h, -l), s)
        }
        Tree::Bin(op, a, b) => {
            let ((la, ha), sa) = ev(a, lo_i, hi_i, s_param);
            let ((lb, hb), sb) = ev(b, lo_i, hi_i, s_param);
            match *op {
                ADD | SUB => {
                    let s = sa.max(sb);
                    let ka = 10i128.pow(s - sa);
                    let kb = 10i128.pow(s - sb);
                    let (al, ah) = (la * ka, ha * ka);
                    let (bl, bh) = (lb * kb, hb * kb);
                    if *op == ADD {
                        ((al + bl, ah + bh), s)
                    } else {
                        ((al - bh, ah - bl), s)
                    }
                }
                MUL => {
                    let ps = [la * lb, la * hb, ha * lb, ha * hb];
                    let m = *ps.iter().min().expect("no vacío");
                    let m2 = *ps.iter().max().expect("no vacío");
                    ((m, m2), sa + sb)
                }
                _ => unreachable!(),
            }
        }
    }
}

fn digits10(v: u128) -> u32 {
    if v == 0 {
        1
    } else {
        (v as f64).log10().floor() as u32 + 1
    }
}

/// Enteros necesarios para un extremo i128 en escala `s`.
fn ent_de(v: i128, s: u32) -> u32 {
    digits10(v.unsigned_abs()).saturating_sub(s).max(1)
}

/// i128 en escala `s` → literal decimal Ábada exacto.
fn fmt_dec(v: i128, s: u32) -> String {
    if s == 0 {
        return v.to_string();
    }
    let neg = v < 0;
    let a = v.unsigned_abs();
    let p = 10u128.pow(s);
    format!(
        "{}{}.{:0width$}",
        if neg { "-" } else { "" },
        a / p,
        a % p,
        width = s as usize
    )
}

fn gen_tree(rng: &mut Lcg, depth: u32, s: u32) -> Tree {
    let d = rng.below(100);
    if depth == 0 || d < 40 {
        let hoja = rng.below(100);
        if hoja < 45 {
            Tree::Var
        } else if hoja < 80 {
            let c = rng.below(501) as i128;
            Tree::Lit(if rng.below(2) == 1 { -c } else { c }, s)
        } else {
            // negación de hoja: la rama pura de signo también se ejercita
            let c = rng.below(501) as i128;
            Tree::Neg(Box::new(Tree::Lit(if rng.below(2) == 1 { -c } else { c }, s)))
        }
    } else {
        let op = [ADD, SUB, MUL][rng.below(3) as usize];
        Tree::Bin(
            op,
            Box::new(gen_tree(rng, depth - 1, s)),
            Box::new(gen_tree(rng, depth - 1, s)),
        )
    }
}

fn render(t: &Tree) -> String {
    match t {
        Tree::Lit(c, s) => fmt_dec(*c, *s),
        Tree::Var => "x".to_string(),
        // el espacio evita formar "--" (prefijo de COMENTARIO del lenguaje)
        Tree::Neg(e) => format!("(- {})", render(e)),
        Tree::Bin(op, a, b) => {
            let o = match *op {
                ADD => "+",
                SUB => "-",
                _ => "*",
            };
            format!("({} {} {})", render(a), o, render(b))
        }
    }
}

/// Un caso de contrato. `cumple` es la VERDAD del generador (v > C con v
/// el punto exacto del argumento literal): el checker DEBE decidir igual
/// (S1/S2). None = el caso excede el presupuesto de dígitos/escala.
struct Caso {
    src: String,
    con_ensures: bool,
    cumple: bool,
    punto: i128,
    s2: u32,
    id: usize,
}

fn gen_caso(rng: &mut Lcg, id: usize) -> Option<Caso> {
    let s: u32 = rng.below(3) as u32; // escala de entrada 0..2
    // dominio del parámetro: estricto (lo < hi), magnitud acotada
    let lo_i = -(rng.below(20_000) as i128) - 1;
    let hi_i = rng.below(20_000) as i128 + 1;
    let profundidad = 1 + rng.below(3) as u32;
    let tree = gen_tree(rng, profundidad, s);
    let ((ilo, ihi), s2) = ev(&tree, lo_i, hi_i, s);
    if s2 > 8 || ilo >= ihi {
        return None; // presupuesto de escala · el where exige dominio no vacío
    }
    let d2 = ent_de(ilo, s2).max(ent_de(ihi, s2)) + s2;
    if d2 > 36 {
        return None;
    }
    // punto verdadero: argumento LITERAL del call site
    let p_i = lo_i + rng.below((hi_i - lo_i) as u64) as i128;
    let ((punto, _), s2p) = ev(&tree, p_i, p_i, s);
    debug_assert_eq!(s2p, s2, "la escala no depende de los extremos");
    // where de g: el dominio DECLARADO del retorno del callee — el
    // intervalo de TIPO de un call es el where del callee (conservador,
    // sound); la propagación fina del punto (rc.2) alimenta las
    // DECISIONES de contrato (E0209), no el tipado del llamador.
    let (glo, ghi) = (ilo, ihi);
    let d3 = d2;
    // la propiedad, EN LA ESCALA DEL RETORNO: C = punto + k (raw) — la
    // verdad es EXACTA: v > C ⇔ k < 0 (¡k=0 es falsa: `>` es estricto!)
    let con_ensures = rng.below(100) < 60;
    let k = rng.below(7) as i128 - 3; // -3..3
    let cumple = k < 0;
    let c2 = punto + k;
    let d = ent_de(lo_i, s).max(ent_de(hi_i, s)) + s;
    if d > 36 {
        return None;
    }
    let ensures = if con_ensures {
        "    ensures p(resultado);\n".to_string()
    } else {
        String::new()
    };
    let src = format!(
        "module fz{idx};\n\
property p (x : Decimal<{d2}, {s2}>) : x > {c};\n\
export function f (x : Decimal<{d}, {s}> where {lo} .. {hi}) -> Decimal<{d2}, {s2}> where {ilo} .. {ihi}\n\
{ensures}\
is\n\
begin\n\
    return {expr};\n\
end f;\n\
export function g () -> Decimal<{d3}, {s2}> where {glo} .. {ghi}\n\
is\n\
begin\n\
    return f({arg});\n\
end g;\n",
        idx = id,
        d2 = d2,
        s2 = s2,
        c = fmt_dec(c2, s2),
        d = d,
        s = s,
        lo = fmt_dec(lo_i, s),
        hi = fmt_dec(hi_i, s),
        ilo = fmt_dec(ilo, s2),
        ihi = fmt_dec(ihi, s2),
        ensures = ensures,
        expr = render(&tree),
        d3 = d3,
        glo = fmt_dec(glo, s2),
        ghi = fmt_dec(ghi, s2),
        arg = fmt_dec(p_i, s),
    );
    Some(Caso { src, con_ensures, cumple, punto, s2, id })
}

fn render_diags(out: &check::CheckOutcome) -> String {
    out.diags
        .iter()
        .map(|d| d.render())
        .collect::<Vec<_>>()
        .join("\n")
}

// ─── S1+S2+S3: la decisión del checker contra la VERDAD del generador ───────

#[test]
fn m58_fuzz_contratos_soundness() {
    let mut rng = Lcg(0xC0FFEE_2027);
    let (mut casos, mut saltos, mut aceptados, mut rechazados) = (0usize, 0usize, 0usize, 0usize);
    for i in 0..10_000 {
        let caso = match gen_caso(&mut rng, i) {
            Some(c) => c,
            None => {
                saltos += 1;
                continue;
            }
        };
        casos += 1;
        let m = match parse_module(&caso.src) {
            Ok(m) => m,
            Err(d) => panic!(
                "el generador emitió sintaxis inválida (caso {}):\n{}\nparse: {}",
                caso.id,
                caso.src,
                d.render()
            ),
        };
        let out = check::check_project(&m, &[], false);
        let texto = render_diags(&out);
        if out.ok {
            aceptados += 1;
            // S1 — jamás un falso acepto (solo hay contrato con ensures)
            if caso.con_ensures {
                assert!(
                    caso.cumple,
                    "FALSO ACEPTO: v={} NO cumple la propiedad y el módulo se aceptó (caso {}):\n{}\n{}",
                    caso.punto, caso.id, caso.src, texto
                );
            }
            // S3 — la grieta A sigue cerrada bajo fuzzing
            assert!(
                out.undischarged_call_obligations.is_empty(),
                "módulo aceptado con obligación de firma SIN descarga (grieta A viva, caso {}):\n{}\n{}",
                caso.id,
                caso.src,
                texto
            );
        } else if texto.contains("error[E0209]") {
            rechazados += 1;
            // S2 — jamás un falso rechazo con contraejemplo
            assert!(
                !caso.cumple,
                "FALSO RECHAZO: v={} SÍ cumple la propiedad y el call site se rechazó (caso {}):\n{}\n{}",
                caso.punto, caso.id, caso.src, texto
            );
            // la honestidad rc.2: el contraejemplo cita el intervalo REAL
            let real = format!("[{} .. {}]", fmt_dec(caso.punto, caso.s2), fmt_dec(caso.punto, caso.s2));
            assert!(
                texto.contains(&real),
                "el contraejemplo NO cita el intervalo real {} (caso {}):\n{}\n{}",
                real,
                caso.id,
                caso.src,
                texto
            );
        } else {
            // el generador y el checker comparten álgebra: E0501 sobre un
            // programa bien construido es una DIVERGENCIA de intervalos
            assert!(
                !texto.contains("E0501"),
                "divergencia de intervalos generador/checker (caso {}):\n{}\n{}",
                caso.id,
                caso.src,
                texto
            );
            saltos += 1;
        }
    }
    println!(
        "m58 contratos: {} casos · {} aceptados · {} rechazados E0209 · {} saltos",
        casos, aceptados, rechazados, saltos
    );
    assert!(
        aceptados > 100 && rechazados > 100,
        "el corpus debe ejercitar AMBAS decisiones: {} aceptados, {} rechazados",
        aceptados,
        rechazados
    );
}

// ─── El corpus es DETERMINISTA: la misma semilla, la misma decisión ─────────

#[test]
fn m58_fuzz_determinista_bit_a_bit() {
    let secuencia = |base: u64| -> Vec<(usize, bool)> {
        let mut rng = Lcg(base);
        let mut v = Vec::new();
        for i in 0..1_000 {
            if let Some(caso) = gen_caso(&mut rng, i) {
                if let Ok(m) = parse_module(&caso.src) {
                    v.push((i, check::check_project(&m, &[], false).ok));
                }
            }
        }
        v
    };
    assert_eq!(
        secuencia(0xA_BAD_A1),
        secuencia(0xA_BAD_A1),
        "la misma semilla DEBE dar la misma secuencia de veredictos"
    );
    assert!(!secuencia(0xA_BAD_A1).is_empty(), "el corpus no puede ser vacío");
}

// ─── Robustez: basura aleatoria JAMÁS panica (parse y checker) ──────────────

#[test]
fn m58_fuzz_parse_jamas_panico() {
    let mut rng = Lcg(0xBEEF_2027);
    const ALFABETO: &[u8] =
        b"abcdegzhijklmnopqrstuvwxyzABCZ0123456789 .;(){}<>+*/-=\n\"'#";
    let (mut oks, mut errs) = (0usize, 0usize);
    for i in 0..800 {
        let src = if i % 2 == 0 {
            // sopa pura: bytes aleatorios — el parser decide Ok/Err
            let len = 30 + rng.below(200) as usize;
            String::from_utf8_lossy(
                &(0..len)
                    .map(|_| ALFABETO[rng.below(ALFABETO.len() as u64) as usize])
                    .collect::<Vec<u8>>(),
            )
            .into_owned()
        } else {
            // MUTACIONAL SEMÁNTICO: un programa válido del generador con
            // 1-2 DÍGITOS mutados — la sintaxis sobrevive, los números
            // cambian (los E0501/E0209 del checker deciden sobre variados)
            match gen_caso(&mut rng, i) {
                Some(c) => {
                    let mut bytes = c.src.into_bytes();
                    let digitos: Vec<usize> = (0..bytes.len())
                        .filter(|&i| bytes[i].is_ascii_digit())
                        .collect();
                    let n = 1 + rng.below(2) as usize;
                    for _ in 0..n.min(digitos.len()) {
                        let pos = digitos[rng.below(digitos.len() as u64) as usize];
                        bytes[pos] = b'0' + rng.below(10) as u8;
                    }
                    String::from_utf8_lossy(&bytes).into_owned()
                }
                None => continue,
            }
        };
        match parse_module(&src) {
            Ok(m) => {
                let _ = check::check_project(&m, &[], false);
                oks += 1;
            }
            Err(_) => errs += 1,
        }
    }
    println!(
        "m58 robustez: {} parses aceptados · {} rechazados — 0 pánicos",
        oks, errs
    );
    assert!(oks > 100, "el mutacional debe producir parseables: {}", oks);
}
