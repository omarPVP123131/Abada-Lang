//! Suite de integración M1: el parser contra los ejemplos canónicos reales
//! (desde disco) + batería de programas fuente con el resultado esperado.
//!
//! Esta es la prueba del eslabón completo: **fuente → lexer → parser →
//! checker**, es decir, la especificación v0.3 tal como la leerá un usuario.

use abaco_checker::app::check;
use abaco_checker::domain::diag::DiagCode;
use abaco_checker::syntax::parse_module;

/// Parsea y verifica un fuente; devuelve (ok, códigos de diagnóstico).
fn check_src(src: &str) -> (bool, Vec<DiagCode>) {
    let module = match parse_module(src) {
        Ok(m) => m,
        Err(d) => return (false, vec![d.code]),
    };
    let out = check::check_module(&module);
    (out.ok, out.diags.iter().map(|d| d.code).collect())
}

fn expect_accept(name: &str, src: &str) {
    let (ok, codes) = check_src(src);
    assert!(ok, "{} debe aceptarse — códigos: {:?}", name, codes);
}

fn expect_reject(name: &str, src: &str, code: DiagCode) {
    let (ok, codes) = check_src(src);
    assert!(
        !ok,
        "{} debe rechazarse con {} — pero pasó",
        name,
        code.id()
    );
    assert!(
        codes.contains(&code),
        "{} esperaba {} — códigos obtenidos: {:?}",
        name,
        code.id(),
        codes
    );
}

// ===== 1. Los tres ejemplos canónicos reales, desde disco =====

fn repo_example(name: &str) -> String {
    let manifest = env!("CARGO_MANIFEST_DIR");
    std::fs::read_to_string(format!("{}/../examples/{}", manifest, name))
        .expect("no se pudo leer el ejemplo canónico")
}

#[test]
fn ejemplos_canonicos_parsean_y_verifican() {
    for name in ["dinamica.aba", "facturacion.aba", "patrones.aba"] {
        let src = repo_example(name);
        expect_accept(name, &src);
    }
}

#[test]
fn los_spans_del_parser_son_reales() {
    let src = repo_example("dinamica.aba");
    // Mutación en fuente: quitar el 'round → E0203 con span real (no 0:0)
    let mutado = src.replace(
        "return (masas * acel)'round(4, half_even);",
        "return (masas * acel);",
    );
    let module = parse_module(&mutado).expect("la mutación sigue siendo sintaxis válida");
    let out = check::check_module(&module);
    let d = out.diags.first().expect("E0203 esperado");
    assert_eq!(d.code, DiagCode::E0203);
    assert!(d.span.is_some(), "el diagnóstico debe tener span real");
    let sp = d.span.unwrap();
    assert!(sp.line >= 20, "span razonable en el archivo (línea {})", sp.line);
}

// ===== 2. Batería: programas fuente completos =====

const PRELUDE: &str = "module t;\nunit USD;\ntype P = Decimal<10, 2>[USD] where 0.00 .. 1000000.00;\ntype Q = Decimal<20, 2>[USD];\n";

#[test]
fn acepta_widening_implicito_de_escala() {
    // F 2 → 4 con padding de ceros: exacto, implícito permitido (R6)
    let src = format!(
        "{}function f(x : P) -> Decimal<12, 4>[USD] is\nbegin\n    return x;\nend f;\n",
        PRELUDE
    );
    expect_accept("widening", &src);
}

#[test]
fn acepta_literal_que_se_adapta_sin_anotacion() {
    // El literal 100.00[USD] se adapta por suffix; la suma usa el intervalo
    // de x (hasta 1e6) + 100 → excede P, por eso el retorno es Q (cabe).
    let src = format!(
        "{}function f(x : P) -> Q is\nbegin\n    let y = 100.00[USD];\n    return x + y;\nend f;\n",
        PRELUDE
    );
    expect_accept("literal adaptable", &src);
}

#[test]
fn acepta_inferencia_de_genericos_en_llamada() {
    let src = format!(
        "{}function suma<C : Dim in 1..100>(v : Matrix<C, 1, P>) -> Q is\nbegin\n    let s = sum(v);\n    return s;\nend suma;\nfunction g(v : Matrix<8, 1, P>) -> Q is\nbegin\n    return suma(v);\nend g;\n",
        PRELUDE
    );
    expect_accept("inferencia de genéricos", &src);
}

#[test]
fn acepta_atributos_exactos_abs_y_transpose() {
    let src = format!(
        "{}function f(v : Matrix<1, 8, P>) -> Matrix<8, 1, P> is\nbegin\n    return v'transpose;\nend f;\nfunction g(a : P, b : P) -> Q is\nbegin\n    let d = a - b;\n    return d'abs;\nend g;\n",
        PRELUDE
    );
    expect_accept("atributos", &src);
}

#[test]
fn acepta_div_con_divisor_demostrado() {
    let src = format!(
        "{}function f(x : P) -> Q is\nbegin\n    return x'div(2.00, 2, half_even);\nend f;\n",
        PRELUDE
    );
    expect_accept("div ok", &src);
}

#[test]
fn rechaza_e0101_decimal_imposible() {
    let src = "module t;\ntype X = Decimal<40, 2>;\n";
    expect_reject("E0101", src, DiagCode::E0101);
}

#[test]
fn rechaza_e0102_potencia_excede_presupuesto() {
    let src = format!(
        "{}function f(x : Q) -> Q is\nbegin\n    let y = x^2;\n    return y;\nend f;\n",
        PRELUDE
    );
    expect_reject("E0102", &src, DiagCode::E0102);
}

#[test]
fn rechaza_e0102_division_prohibida_sin_atributo() {
    let src = format!(
        "{}function f(x : P, y : P) -> Q is\nbegin\n    let z = x / y;\n    return z;\nend f;\n",
        PRELUDE
    );
    // El parser acepta `/`; el checker lo rechaza (R3: usa x'div)
    expect_reject("R3 con /", &src, DiagCode::E9990);
}

#[test]
fn rechaza_e0201_cota_con_escala_mayor_que_el_tipo() {
    let src = "module t;\ntype X = Decimal<6, 2> where 1.0000 .. 2.0000;\n";
    expect_reject("E0201", src, DiagCode::E0201);
}

#[test]
fn rechaza_e0203_sin_round() {
    let src = format!(
        "{}function f(x : Decimal<12, 4>[USD]) -> P is\nbegin\n    return x;\nend f;\n",
        PRELUDE
    );
    expect_reject("E0203", &src, DiagCode::E0203);
}

#[test]
fn rechaza_e0204_checked_antes_de_round() {
    let src = format!(
        "{}function f(x : Decimal<12, 4>[USD]) -> Result<P> is\nbegin\n    return checked(x);\nend f;\n",
        PRELUDE
    );
    expect_reject("E0204", &src, DiagCode::E0204);
}

#[test]
fn rechaza_e0205_anotacion_divergente() {
    let src = format!(
        "{}function f(x : P, y : P) -> P is\nbegin\n    let z : Decimal<24, 4>[USD] = x + y;\n    return z;\nend f;\n",
        PRELUDE
    );
    expect_reject("E0205", &src, DiagCode::E0205);
}

#[test]
fn rechaza_e0301_unidades_distintas_en_suma() {
    let src = "module t;\nunit m;\nunit s;\nfunction f(a : Decimal<8, 2>[m], b : Decimal<8, 2>[s]) -> Decimal<9, 2>[m] is\nbegin\n    return a + b;\nend f;\n";
    expect_reject("E0301", src, DiagCode::E0301);
}

#[test]
fn rechaza_e0301_sufijos_distintos_en_literales() {
    let src = "module t;\nunit m;\nunit s;\nfunction f() -> Decimal<8, 2>[m] is\nbegin\n    return 1.00[m] + 2.00[s];\nend f;\n";
    expect_reject("E0301 sufijos", src, DiagCode::E0301);
}

#[test]
fn rechaza_e0401_matmul_invertido() {
    let src = format!(
        "{}function f(a : Matrix<1, 3, P>, b : Matrix<1, 3, P>) -> Matrix<1, 1, P> is\nbegin\n    return a * b;\nend f;\n",
        PRELUDE
    );
    expect_reject("E0401", &src, DiagCode::E0401);
}

#[test]
fn rechaza_e0402_sum_sin_cota() {
    let src = format!(
        "{}function f<N : Dim>(v : Matrix<N, 1, P>) -> Q is\nbegin\n    let s = sum(v);\n    return s;\nend f;\n",
        PRELUDE
    );
    expect_reject("E0402", &src, DiagCode::E0402);
}

#[test]
fn rechaza_e0403_indice_base_cero() {
    let src = format!(
        "{}function f(v : Matrix<8, 1, P>) -> P is\nbegin\n    return v[0, 1];\nend f;\n",
        PRELUDE
    );
    expect_reject("E0403", &src, DiagCode::E0403);
}

#[test]
fn rechaza_e0403_indice_pasado_del_rango() {
    let src = format!(
        "{}function f(v : Matrix<8, 1, P>) -> P is\nbegin\n    return v[9, 1];\nend f;\n",
        PRELUDE
    );
    expect_reject("E0403 alto", &src, DiagCode::E0403);
}

#[test]
fn rechaza_e0501_sin_checked() {
    let src = format!(
        "{}function f(x : Q) -> Result<P> is\nbegin\n    return x'round(2, half_even);\nend f;\n",
        PRELUDE
    );
    expect_reject("E0501", &src, DiagCode::E0501);
}

#[test]
fn rechaza_e0601_divisor_que_puede_ser_cero() {
    let src = format!(
        "{}function f(x : P, y : Decimal<3, 2> where 0.00 .. 1.00) -> Q is\nbegin\n    return x'div(y, 2, half_even);\nend f;\n",
        PRELUDE
    );
    expect_reject("E0601", &src, DiagCode::E0601);
}

#[test]
fn rechaza_e9990_while_y_case_no_verificados() {
    let src_while = format!(
        "{}function f(x : P) -> P is\nbegin\n    while x >= 1.00[USD] loop\n        x := x;\n    end loop;\n    return x;\nend f;\n",
        PRELUDE
    );
    expect_reject("while", &src_while, DiagCode::E9990);

    let src_case = format!(
        "{}function f(r : Result<P>) -> Result<P> is\nbegin\n    case r is\n        when Ok(v) => return v;\n        when Err(e) => return r;\n    end case;\nend f;\n",
        PRELUDE
    );
    expect_reject("case", &src_case, DiagCode::E9990);
}

#[test]
fn rechaza_e9990_asignacion_sobre_let() {
    let src = format!(
        "{}function f(x : P) -> P is\nbegin\n    let y = x;\n    y := x;\n    return y;\nend f;\n",
        PRELUDE
    );
    expect_reject("assign sobre let", &src, DiagCode::E9990);
}

// ===== 3. Errores de sintaxis (E0900) con spans =====

#[test]
fn e0900_falta_punto_y_coma() {
    let (ok, codes) = check_src("module t;\nfunction f(a : P) -> P is\nbegin\n    return a\nend f;\n");
    assert!(!ok);
    assert_eq!(codes, vec![DiagCode::E0900]);
}

#[test]
fn e0900_cierre_nominal_incorrecto() {
    let (ok, codes) = check_src("module t;\nfunction f(a : P) -> P is\nbegin\n    return a;\nend g;\n");
    assert!(!ok);
    assert_eq!(codes, vec![DiagCode::E0900]);
}

#[test]
fn e0900_caracter_inesperado() {
    let (ok, codes) = check_src("module t;\nlet @ = 1;\n");
    assert!(!ok);
    assert_eq!(codes, vec![DiagCode::E0900]);
}

#[test]
fn e0900_comparacion_no_asociativa() {
    let (ok, codes) = check_src(
        "module t;\nfunction f(a : P, b : P, c : P) -> Boolean is\nbegin\n    return a >= 1.00[USD] >= 2.00[USD];\nend f;\n",
    );
    assert!(!ok);
    assert_eq!(codes, vec![DiagCode::E0900]);
}
