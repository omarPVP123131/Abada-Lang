//! `examples/facturacion.aba` (v0.3) como AST manual + mutaciones de rechazo.

use super::*;

pub enum Mut {
    Base,
    /// `return total_bruto'round(...)` sin `checked` → E0501.
    SinChecked,
    /// `let iva : Decimal<24, 4>[USD] = ...` diverge de la inferencia (23) → E0205.
    AnotacionMal,
    /// `let ratio = total_bruto'div(tasa, 4, half_even);` con tasa ∈ [0,1] → E0601.
    DivCero,
}

pub fn build(m: Mut) -> Module {
    let units = vec![unit_base("USD"), unit_base("EUR")];

    let types = vec![
        tdecl("PrecioUSD", dec(10, 2, Some(terms(&[("USD", 1)])), Some((lnum(0, 2), lnum(100_000_000, 2))))),
        tdecl("Impuesto", dec(3, 2, None, Some((lnum(0, 2), lnum(100, 2))))),
        tdecl("Cantidad", dec(4, 0, None, Some((lnum(0, 0), lnum(9999, 0))))),
        tdecl("MontoEUR", dec(12, 2, Some(terms(&[("EUR", 1)])), Some((lnum(0, 2), lnum(1_000_000_000, 2))))),
        tdecl(
            "TipoCambioUSDperEUR",
            dec(12, 6, Some(terms(&[("USD", 1), ("EUR", -1)])), Some((lnum(1, 6), lnum(100_000_000, 6)))),
        ),
    ];

    let consts = vec![ConstDecl {
        span: abaco_domain::diag::Span::synthetic(),
        name: "IVA_FRONTERA".to_string(),
        ty: "Impuesto".to_string(),
        value: lnum(16, 2),
    }];

    // ---- subtotal_cobrado (privada): Hadamard + suma acotada ----
    let subtotal_cobrado = fndecl(
        false,
        "subtotal_cobrado",
        vec![genp("C", Some((1, 1000)))],
        vec![
            ("precios", matrix(kp("C"), kc(1), named("PrecioUSD"))),
            ("cantidades", matrix(kp("C"), kc(1), named("Cantidad"))),
        ],
        dec(20, 2, Some(terms(&[("USD", 1)])), None),
        vec![let_("lineas", call1("sum", bin_had(id("precios"), id("cantidades")))), ret(id("lineas"))],
    );

    // ---- aplicar_iva (export): exactitud total + 'round + checked ----
    let mut aplicar_body = match m {
        Mut::AnotacionMal => vec![let_ann(
            "iva",
            dec(24, 4, Some(terms(&[("USD", 1)])), None),
            bin_mul(id("subtotal"), id("tasa")),
        )],
        _ => vec![let_("iva", bin_mul(id("subtotal"), id("tasa")))],
    };
    aplicar_body.push(let_("total_bruto", bin_add(id("subtotal"), id("iva"))));
    if let Mut::DivCero = m {
        // tasa ∈ [0.00 .. 1.00] contiene al 0 → E0601 (no está dentro de checked)
        aplicar_body.push(let_("ratio", div_attr(id("total_bruto"), id("tasa"), 4, "half_even")));
    }
    let ret_iva = match m {
        Mut::SinChecked => round_attr(id("total_bruto"), 2, "half_even"),
        _ => checked(round_attr(id("total_bruto"), 2, "half_even")),
    };
    aplicar_body.push(ret(ret_iva));

    let aplicar_iva = fndecl(
        true,
        "aplicar_iva",
        vec![],
        vec![("subtotal", dec(20, 2, Some(terms(&[("USD", 1)])), None)), ("tasa", named("Impuesto"))],
        res(named("PrecioUSD")),
        aplicar_body,
    );

    // ---- tasa_por_volumen (privada): comparaciones sin coerción (R5) ----
    let tasa_por_volumen = fndecl(
        false,
        "tasa_por_volumen",
        vec![],
        vec![("subtotal", dec(20, 2, Some(terms(&[("USD", 1)])), None))],
        named("Impuesto"),
        vec![if3(
            cmp_ge(id("subtotal"), litu(10_000_000, 2, terms(&[("USD", 1)]))),
            vec![ret(lit(10, 2))],
            vec![if3(
                cmp_ge(id("subtotal"), litu(1_000_000, 2, terms(&[("USD", 1)]))),
                vec![ret(lit(12, 2))],
                vec![ret(lit(16, 2))],
            )],
        )],
    );

    // ---- convertir_eur_a_usd (export): procedencia + cancelación dimensional ----
    let convertir = fndecl(
        true,
        "convertir_eur_a_usd",
        vec![],
        vec![("monto", named("MontoEUR")), ("fx", fuente(named("TipoCambioUSDperEUR")))],
        dec(12, 2, Some(terms(&[("USD", 1)])), None),
        vec![
            let_("bruto", bin_mul(id("monto"), method(id("fx"), "valor"))),
            ret(round_attr(id("bruto"), 2, "half_even")),
        ],
    );

    // ---- cobro_total (export): composición con Result ----
    let cobro_total = fndecl(
        true,
        "cobro_total",
        vec![genp("C", Some((1, 1000)))],
        vec![
            ("precios", matrix(kp("C"), kc(1), named("PrecioUSD"))),
            ("cantidades", matrix(kp("C"), kc(1), named("Cantidad"))),
        ],
        res(named("PrecioUSD")),
        vec![
            let_("sub", calln("subtotal_cobrado", vec![id("precios"), id("cantidades")])),
            ret(calln("aplicar_iva", vec![id("sub"), calln("tasa_por_volumen", vec![id("sub")])])),
        ],
    );

    module("facturacion", units, types, consts, vec![subtotal_cobrado, aplicar_iva, tasa_por_volumen, convertir, cobro_total])
}
