//! M18 — emisión del IR como JSON (`--emit-json`).
//!
//! Espejo del listing humano (`ir::listing`): la MISMA información —
//! funciones con params/ret/dims, bloques con φ/instrucciones/término —
//! pero en formato máquina para tooling externo (diffs, analizadores,
//! pipelines CI). Cada instrucción viaja como su TEXTO de listing
//! (`fmt_ins`) y el término con el mismo render del listing: el JSON
//! ESTRUCTURA el módulo, no reinterpreta el SSA — sin semántica nueva.
//! JSON escrito a mano (el crate es sin dependencias): escape de cadenas
//! con controles \uXXXX y UTF-8 transparente.

use super::{IrModule, RetKind, Shape};

fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 8);
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

pub fn emit_json(m: &IrModule) -> String {
    use std::fmt::Write;
    let mut out = String::new();
    let _ = writeln!(out, "{{");
    let _ = writeln!(out, "  \"module\": \"{}\",", esc(&m.module));
    let _ = writeln!(out, "  \"functions\": [");
    for (fi, f) in m.fns.iter().enumerate() {
        let _ = writeln!(out, "    {{");
        let _ = writeln!(out, "      \"name\": \"{}\",", esc(&f.name));
        let _ = writeln!(out, "      \"export\": {},", f.export);
        let params = f
            .params
            .iter()
            .map(|(n, s)| {
                let sh = match s {
                    Shape::Scalar => "esc",
                    Shape::Mat => "mat",
                    Shape::Fuente => "fuente",
                    Shape::F64 => "f64",
                    Shape::F32 => "f32",
                    Shape::MatF64 => "fmat",
                    Shape::Iv => "iv",
                    Shape::Str => "str",
                    Shape::Char => "char",
                };
                format!("{{\"name\": \"{}\", \"shape\": \"{}\"}}", esc(n), sh)
            })
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(out, "      \"params\": [{}],", params);
        let ret = match f.ret {
            RetKind::ScalarChar => "char".to_string(),
            RetKind::ScalarDec => format!("esc(s={})", f.ret_scale),
            RetKind::ScalarBool => "bool".to_string(),
            RetKind::Mat => format!("mat(s={})", f.ret_scale),
            RetKind::ResScalar => format!("res(s={})", f.ret_scale),
            RetKind::ResMat => format!("resmat(s={})", f.ret_scale),
            RetKind::ScalarF64 => "f64".to_string(),
            RetKind::ScalarF32 => "f32".to_string(),
            RetKind::ScalarStr => "cstr".to_string(),
            RetKind::ScalarIv => format!("iv(s={})", f.ret_scale),
        };
        let _ = writeln!(out, "      \"ret\": \"{}\",", esc(&ret));
        let dims = f
            .dim_sources
            .iter()
            .map(|d| {
                format!(
                    "{{\"name\": \"{}\", \"param\": \"{}\", \"side\": \"{}\"}}",
                    esc(&d.name),
                    esc(&f.params[d.param as usize].0),
                    if d.side == super::Side::Rows { "filas" } else { "cols" }
                )
            })
            .collect::<Vec<_>>()
            .join(", ");
        let _ = writeln!(out, "      \"dims\": [{}],", dims);
        let _ = writeln!(out, "      \"blocks\": [");
        for (bi, b) in f.blocks.iter().enumerate() {
            let _ = writeln!(out, "        {{");
            let phis = b
                .phis
                .iter()
                .map(|phi| {
                    let ins = phi
                        .inputs
                        .iter()
                        .map(|(p, t)| format!("[{}, {}]", p, t))
                        .collect::<Vec<_>>()
                        .join(", ");
                    format!("{{\"dst\": {}, \"inputs\": [{}]}}", phi.dst, ins)
                })
                .collect::<Vec<_>>()
                .join(", ");
            let _ = writeln!(out, "          \"phis\": [{}],", phis);
            let _ = writeln!(out, "          \"ins\": [");
            for (ii, i) in b.ins.iter().enumerate() {
                let comma = if ii + 1 < b.ins.len() { "," } else { "" };
                let _ = writeln!(out, "            \"{}\"{}", esc(&super::fmt_ins(f, i)), comma);
            }
            let _ = writeln!(out, "          ],");
            let term = match &b.term {
                Some(super::Term::Ret(None)) => "ret vacío".to_string(),
                Some(super::Term::Ret(Some(t))) => format!("ret v{}", t),
                Some(super::Term::Br { cond, t, f: ft }) => {
                    format!("br v{} → bb{}, bb{}", cond, t, ft)
                }
                Some(super::Term::Jmp(b)) => format!("jump bb{}", b),
                None => "??".to_string(),
            };
            let _ = writeln!(out, "          \"term\": \"{}\"", esc(&term));
            let bcomma = if bi + 1 < f.blocks.len() { "," } else { "" };
            let _ = writeln!(out, "        }}{}", bcomma);
        }
        let _ = writeln!(out, "      ]");
        let fcomma = if fi + 1 < m.fns.len() { "," } else { "" };
        let _ = writeln!(out, "    }}{}", fcomma);
    }
    let _ = writeln!(out, "  ]");
    let _ = writeln!(out, "}}");
    out
}
