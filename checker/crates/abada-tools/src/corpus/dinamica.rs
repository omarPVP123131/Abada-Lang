//! `examples/dinamica.aba` (v0.3) como AST manual + mutaciones de rechazo.

use super::*;

pub enum Mut {
    Base,
    /// Quita `(masas * acel)'round(4, half_even)` → E0203.
    SinRound,
    /// `acel * masas` → E0401.
    Operandos,
    /// `Aceleracion = Decimal<6,3>[m / s]` (pierde el s^-2) → E0301.
    UnidadAcel,
    /// `fuerzas[0, 1]` → E0403.
    IndiceCero,
    /// Añade `let doble = trabajo_i^2;` → E0102 (40 dígitos > 38).
    Potencia,
}

pub fn build(m: Mut) -> Module {
    let acel_unit = match m {
        Mut::UnidadAcel => terms(&[("m", 1), ("s", -1)]), // mutación: pierde s^-2
        _ => terms(&[("m", 1), ("s", -2)]),
    };

    let units = vec![
        unit_base("kg"),
        unit_base("m"),
        unit_base("s"),
        unit_def("N", terms(&[("kg", 1), ("m", 1), ("s", -2)])),
        unit_def("J", terms(&[("N", 1), ("m", 1)])),
    ];

    let types = vec![
        tdecl("Masa", dec(8, 3, Some(terms(&[("kg", 1)])), Some((lnum(1, 3), lnum(10_000_000, 3))))),
        tdecl("Aceleracion", dec(6, 3, Some(acel_unit), Some((lnum(-100_000, 3), lnum(100_000, 3))))),
        tdecl("Fuerza", dec(12, 4, Some(terms(&[("kg", 1), ("m", 1), ("s", -2)])), None)),
        tdecl("Distancia", dec(8, 3, Some(terms(&[("m", 1)])), Some((lnum(0, 3), lnum(100_000_000, 3))))),
        tdecl("Trabajo", dec(20, 7, Some(terms(&[("kg", 1), ("m", 2), ("s", -2)])), None)),
        tdecl("MasaTotal", dec(12, 3, Some(terms(&[("kg", 1)])), Some((lnum(0, 3), lnum(20_000_000_000, 3))))),
    ];

    // ---- calcular_dinamica: matmul verificado + 'round explícito ----
    let producto = match m {
        Mut::Operandos => bin_mul(id("acel"), id("masas")),
        _ => bin_mul(id("masas"), id("acel")),
    };
    let ret_expr = match m {
        Mut::SinRound => producto,
        _ => round_attr(producto, 4, "half_even"),
    };
    let calcular_dinamica = fndecl(
        true,
        "calcular_dinamica",
        vec![genp("N_PARTICULAS", None)],
        vec![
            ("masas", matrix(kp("N_PARTICULAS"), kc(1), named("Masa"))),
            ("acel", matrix(kc(1), kc(3), named("Aceleracion"))),
        ],
        matrix(kp("N_PARTICULAS"), kc(3), named("Fuerza")),
        vec![ret(ret_expr)],
    );

    // ---- masa_total: suma con cota demostrada (sin anotación: inferencia) ----
    let masa_total = fndecl(
        true,
        "masa_total",
        vec![genp("N", Some((1, 1024)))],
        vec![("masas", matrix(kp("N"), kc(1), named("Masa")))],
        named("MasaTotal"),
        vec![let_("suma", call1("sum", id("masas"))), ret(id("suma"))],
    );

    // ---- trabajo_total: var acumulador + checked final ----
    let idx_row = match m {
        Mut::IndiceCero => lit(0, 0), // mutación: índice base 0 → E0403
        _ => id("i"),
    };
    let mut loop_body = vec![
        let_("trabajo_i", bin_mul(idx(id("fuerzas"), idx_row, lit(1, 0)), idx(id("distancias"), id("i"), lit(1, 0)))),
    ];
    if let Mut::Potencia = m {
        loop_body.push(let_("doble", pow_e(id("trabajo_i"), 2))); // D=40 > 38 → E0102
    }
    loop_body.push(assign_("acc", bin_add(id("acc"), id("trabajo_i"))));

    let trabajo_total = fndecl(
        true,
        "trabajo_total",
        vec![genp("N", Some((1, 1024)))],
        vec![
            ("fuerzas", matrix(kp("N"), kc(1), named("Fuerza"))),
            ("distancias", matrix(kp("N"), kc(1), named("Distancia"))),
        ],
        res(named("Trabajo")),
        vec![
            var_("acc", dec(26, 7, Some(terms(&[("kg", 1), ("m", 2), ("s", -2)])), None), litu(0, 0, terms(&[("kg", 1), ("m", 2), ("s", -2)]))),
            for_("i", 1, ForBound::Param("N".to_string()), loop_body),
            ret(checked(id("acc"))),
        ],
    );

    // ---- demo_gravedad (privada): literales de matriz con sufijo ----
    let demo_gravedad = fndecl(
        false,
        "demo_gravedad",
        vec![],
        vec![("masas", matrix(kc(8), kc(1), named("Masa")))],
        matrix(kc(8), kc(3), named("Fuerza")),
        vec![
            let_(
                "gravedad",
                mlit(vec![vec![
                    lit(0, 3),
                    lit(0, 3),
                    litu(-9807, 3, terms(&[("m", 1), ("s", -2)])),
                ]]),
            ),
            ret(callg("calcular_dinamica", vec![8], vec![id("masas"), id("gravedad")])),
        ],
    );

    module("dinamica", units, types, vec![], vec![calcular_dinamica, masa_total, trabajo_total, demo_gravedad])
}
