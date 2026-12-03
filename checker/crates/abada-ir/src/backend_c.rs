//! Backend C99 del universo Exact puro (M2, RFC-0002 D4/§12).
//!
//! Emite C estándar (C99) con la extensión `__int128` de gcc/clang para las
//! mantisas (documentado en el encabezado emitido: el presupuesto de 38
//! dígitos exige 128 bits; la alternativa sin extensión queda para M3).
//!
//! Invariantes contra el oráculo (`interp.rs` + `kernel.rs`):
//! * `aba_divround` es el espejo exacto de `kernel::div_round`.
//! * `aba_print_dec` es el espejo exacto de `kernel::fmt_dec`.
//! * La suma escalar alinea a la escala máxima; el matmul acumula ascendente.
//! * Las aristas de φ se materializan como asignaciones al final del
//!   predecesor (SSA → goto estándar).

use std::collections::BTreeMap;
use crate::IvOp;
use std::fmt::Write;

use abada_domain::diag::DiagCode;
use abada_domain::dims::DimExpr;

use super::{Ins, IrFn, IrModule, Kind, RetKind, Side, Term};

pub struct CErr(pub String);

type R<T> = Result<T, String>;

fn san(s: &str) -> String {
    s.chars()
        .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
        .collect()
}

fn c_name(m: &IrModule, f: &IrFn) -> String {
    format!("aba_{}_{}", san(&m.module), san(&f.name))
}

/// Literal i128 para C sin sufijo (los > i64 se componen por bloques de 9 dígitos).
fn lit(m: i128) -> String {
    if m >= -(9_000_000_000_000_000_000i128) && m <= 9_000_000_000_000_000_000i128 {
        return format!("((aba_i128){})", m);
    }
    let neg = m < 0;
    let digits = m.unsigned_abs().to_string();
    let mut chunks: Vec<&str> = Vec::new();
    let first = if digits.len() % 9 == 0 { 9 } else { digits.len() % 9 };
    chunks.push(&digits[..first]);
    let mut idx = first;
    while idx < digits.len() {
        chunks.push(&digits[idx..idx + 9]);
        idx += 9;
    }
    let mut e = format!("((aba_i128){})", chunks[0]);
    for c in &chunks[1..] {
        e = format!("({}) * 1000000000 + ((aba_i128){})", e, c);
    }
    if neg {
        format!("-({})", e)
    } else {
        e
    }
}

fn dimexpr_c(e: &DimExpr, binds: &BTreeMap<String, String>) -> R<String> {
    let mut terms: Vec<String> = Vec::new();
    if e.constant != 0 || e.coeffs.is_empty() {
        terms.push(format!("((int64_t){})", e.constant));
    }
    let mut keys: Vec<&String> = e.coeffs.keys().collect();
    keys.sort();
    for k in keys {
        let c = e.coeffs[k];
        let b = binds
            .get(k)
            .ok_or_else(|| format!("dim {}: sin valor en la instanciación", k))?;
        terms.push(match c {
            1 => b.clone(),
            _ => format!("((int64_t){}) * ({})", c, b),
        });
    }
    Ok(terms.join(" + "))
}

/// Nombre C del argumento de dim genérica en la firma emitida.
fn dim_param(name: &str) -> String {
    format!("n_{}", san(name))
}

fn param_name(n: &str) -> String {
    format!("p_{}", san(n))
}

/// Tipo C del retorno (para prototipos adelantados del módulo fusionado).
fn k_of_ret(f: &IrFn) -> &'static str {
    match f.ret {
        RetKind::ScalarDec => "aba_i128",
        RetKind::ScalarBool => "int",
        RetKind::ResScalar => "aba_res",
        RetKind::ResMat => "aba_res",
        RetKind::Mat => "void",
        RetKind::ScalarF64 => "double",
        RetKind::ScalarF32 => "float",
        RetKind::ScalarStr => "const char *",
        RetKind::ScalarChar => "unsigned char",
        RetKind::ScalarIv => "aba_iv",
    }
}

fn k_of(f: &IrFn, t: u32) -> &'static str {
    match f.kind_of(t) {
        Kind::Dec => "aba_i128",
        Kind::Int => "int64_t",
        Kind::Bool => "int",
        Kind::Res => "aba_res",
        Kind::Mat => "aba_mat",
        Kind::F64 => "double",
        Kind::F32 => "float",
        Kind::MatF64 => "aba_fmat",
        Kind::Str => "const char *",
        Kind::Char => "unsigned char",
        Kind::Iv => "aba_iv",
    }
}

/// Encabezado con los helpers runtime (espejo de kernel.rs).
pub fn preamble(module: &str) -> String {
    let mut s = String::new();
    let _ = writeln!(s, "/* Generado por Ábada M2 — backend C99 del universo Exact. NO editar a mano. */");
    let _ = writeln!(s, "/* módulo: {} · semántica espejo: checker/src/ir/kernel.rs (testing diferencial M2) */", module);
    let _ = writeln!(s, "#include <stdio.h>");
    let _ = writeln!(s, "#include <stdlib.h>");
    let _ = writeln!(s, "#include <stdint.h>");
    let _ = writeln!(s, "#include <inttypes.h>");
    let _ = writeln!(s, "#include <math.h>");
    let _ = writeln!(s, "#include <string.h>");
    let _ = writeln!(s);
    let _ = writeln!(s, "/* El presupuesto de 38 dígitos (RFC-0002 §3) exige mantisas de 128 bits: */");
    let _ = writeln!(s, "/* se usa la extensión __int128 de gcc/clang, documentada como decisión del MVP. */");
    let _ = writeln!(s, "#if !defined(__SIZEOF_INT128__)");
    let _ = writeln!(s, "#error \"Ábada M2 requiere __int128 (gcc/clang) para mantisas de hasta 38 dígitos\"");
    let _ = writeln!(s, "#endif");
    let _ = writeln!(s, "typedef __int128 aba_i128;");
    let _ = writeln!(s, "typedef unsigned __int128 aba_u128;");
    let _ = writeln!(s);
    let _ = writeln!(s, "typedef struct {{ int64_t rows, cols; const aba_i128 *d; }} aba_mat;");
    let _ = writeln!(s, "typedef struct {{ int64_t rows, cols; const double *d; }} aba_fmat; /* matriz Approx f64 */");
    let _ = writeln!(s, "typedef struct {{ int ok; int err; aba_i128 m; }} aba_res; /* Result escalar */");
    let _ = writeln!(s, "typedef struct {{ aba_i128 lo, hi; int s; }} aba_iv; /* M43: intervalo exacto */");
    let _ = writeln!(s);
    let _ = writeln!(s, "enum {{ ABA_HALF_EVEN = 0, ABA_HALF_AWAY = 1, ABA_FLOOR = 2, ABA_CEILING = 3, ABA_TRUNCATE = 4 }};");
    let _ = writeln!(s);
    let _ = writeln!(s, "static aba_i128 aba_p10(int k) {{ aba_i128 r = 1; while (k-- > 0) r *= 10; return r; }}");
    let _ = writeln!(s, "static aba_i128 aba_align(aba_i128 v, int from, int to) {{ int k = to - from; while (k-- > 0) v *= 10; return v; }}");
    let _ = writeln!(s, "static aba_i128 aba_abs(aba_i128 v) {{ return v < 0 ? -v : v; }}");
    /* M13 (O-4): módulo Ada — r = x − m·⌊x/m⌋, signo del divisor, |r| < |m|. */
    let _ = writeln!(s, "static aba_i128 aba_imod(aba_i128 x, aba_i128 m) {{");
    let _ = writeln!(s, "    aba_i128 q = x / m;");
    let _ = writeln!(s, "    aba_i128 r = x - m * q;");
    let _ = writeln!(s, "    if (r != 0 && ((r < 0) != (m < 0))) r += m;");
    let _ = writeln!(s, "    return r;");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static aba_i128 aba_pow(aba_i128 v, unsigned n) {{ aba_i128 r = 1; while (n-- > 0) r *= v; return r; }}");
    /* M30 — I/O de datos estructurada: CSV EXACTO (espejo de interp::leer_csv).
       Código de retorno: 0 ok · 1 archivo ausente · 2 dims que no cuadran ·
       3 celda no decimal · 4 escala de celda excedida · 5 fuera de presupuesto. */
    let _ = writeln!(s, r#"static int aba_leer_csv(const char *path, int64_t rows, int64_t cols, int digits, int scale, aba_i128 *d) {{
    FILE *fp = fopen(path, "r");
    if (!fp) return 1;
    aba_i128 max_m = aba_p10(digits) - 1; /* presupuesto: dígitos TOTALES */
    char line[8192];
    for (int64_t r = 0; r < rows; r++) {{
        if (!fgets(line, sizeof line, fp)) {{ fclose(fp); return 2; }}
        int64_t len = (int64_t)strlen(line);
        while (len > 0 && (line[len - 1] == '\n' || line[len - 1] == '\r')) line[--len] = 0;
        char *p = line;
        for (int64_t col = 0; col < cols; col++) {{
            char *comma = strchr(p, ',');
            if (comma) *comma = 0;
            char *q = p;
            int neg = 0, seen_dot = 0, any = 0, sc = 0;
            aba_i128 m = 0;
            if (*q == '+' || *q == '-') {{ neg = (*q == '-'); q++; }}
            while (*q) {{
                if (*q == '.' && !seen_dot) {{ seen_dot = 1; q++; continue; }}
                if (*q < '0' || *q > '9') {{ fclose(fp); return 3; }}
                m = m * 10 + (*q - '0');
                if (seen_dot) sc++;
                any = 1;
                q++;
            }}
            if (!any) {{ fclose(fp); return 3; }}
            if (sc > scale) {{ fclose(fp); return 4; }}
            while (sc < scale) {{ m *= 10; sc++; }}
            if (neg) m = -m;
            if (m > max_m || m < -max_m) {{ fclose(fp); return 5; }}
            d[r * cols + col] = m;
            if (col + 1 < cols) {{
                if (!comma) {{ fclose(fp); return 2; }}
                p = comma + 1;
            }} else if (comma) {{ fclose(fp); return 2; }}
        }}
    }}
    int ch;
    int only_ws = 1;
    while ((ch = fgetc(fp)) != EOF) {{
        if (ch != '\n' && ch != '\r' && ch != ' ' && ch != '\t') only_ws = 0;
    }}
    fclose(fp);
    if (!only_ws) return 2;
    return 0;
}}"#);
    let _ = writeln!(s, "static void aba_abort(const char *msg) {{ fprintf(stderr, \"ÁBACO RUNTIME: %s\\n\", msg); exit(1); }}");
    let _ = writeln!(s);
    let _ = writeln!(s, "/* Espejo EXACTO de kernel::div_round — no cambiar sin cambiar ambos. */");
    let _ = writeln!(s, "static aba_i128 aba_divround(aba_i128 num, aba_i128 den, int mode) {{");
    let _ = writeln!(s, "    if (den == 0) aba_abort(\"división por cero\");");
    let _ = writeln!(s, "    int negative = (num < 0) != (den < 0);");
    let _ = writeln!(s, "    aba_u128 n = num < 0 ? (aba_u128)(-(num + 1)) + 1 : (aba_u128)num;");
    let _ = writeln!(s, "    aba_u128 d = den < 0 ? (aba_u128)(-(den + 1)) + 1 : (aba_u128)den;");
    let _ = writeln!(s, "    aba_i128 q = (aba_i128)(n / d);");
    let _ = writeln!(s, "    aba_u128 r = n % d;");
    let _ = writeln!(s, "    aba_u128 half = d / 2;");
    let _ = writeln!(s, "    int at_least_half = (r > half) || (r == half && (d % 2 == 0));");
    let _ = writeln!(s, "    int beyond_half = (r > half);");
    let _ = writeln!(s, "    switch (mode) {{");
    let _ = writeln!(s, "        case ABA_TRUNCATE: break;");
    let _ = writeln!(s, "        case ABA_HALF_EVEN: if (beyond_half || (at_least_half && q % 2 == 1)) q++; break;");
    let _ = writeln!(s, "        case ABA_HALF_AWAY: if (at_least_half) q++; break;");
    let _ = writeln!(s, "        case ABA_FLOOR: if (negative && r > 0) q++; break;");
    let _ = writeln!(s, "        case ABA_CEILING: if (!negative && r > 0) q++; break;");
    let _ = writeln!(s, "    }}");
    let _ = writeln!(s, "    return negative ? -q : q;");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s);
    let _ = writeln!(s, "/* Espejo EXACTO de kernel::fmt_dec — mismo formato canónico que el oráculo. */");
    let _ = writeln!(s, "static void aba_print_i128(aba_i128 v) {{");
    let _ = writeln!(s, "    if (v < 0) putchar('-');");
    let _ = writeln!(s, "    aba_u128 u = v < 0 ? (aba_u128)(-(v + 1)) + 1 : (aba_u128)v;");
    let _ = writeln!(s, "    char buf[64]; int i = 0;");
    let _ = writeln!(s, "    if (u == 0) buf[i++] = '0';");
    let _ = writeln!(s, "    while (u > 0) {{ buf[i++] = (char)('0' + (int)(u % 10)); u /= 10; }}");
    let _ = writeln!(s, "    while (i > 0) putchar(buf[--i]);");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_print_dec(aba_i128 m, int s) {{");
    let _ = writeln!(s, "    if (s == 0) {{ aba_print_i128(m); return; }}");
    let _ = writeln!(s, "    if (m < 0) putchar('-');");
    let _ = writeln!(s, "    aba_u128 u = m < 0 ? (aba_u128)(-(m + 1)) + 1 : (aba_u128)m;");
    let _ = writeln!(s, "    char buf[64]; int i = 0;");
    let _ = writeln!(s, "    if (u == 0) buf[i++] = '0';");
    let _ = writeln!(s, "    while (u > 0) {{ buf[i++] = (char)('0' + (int)(u % 10)); u /= 10; }}");
    let _ = writeln!(s, "    int total = i > s + 1 ? i : s + 1;");
    let _ = writeln!(s, "    while (i < total) buf[i++] = '0';");
    let _ = writeln!(s, "    int k;");
    let _ = writeln!(s, "    for (k = i - 1; k >= s; k--) putchar(buf[k]);");
    let _ = writeln!(s, "    putchar('.');");
    let _ = writeln!(s, "    for (k = s - 1; k >= 0; k--) putchar(buf[k]);");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_print_mat(int64_t rows, int64_t cols, const aba_i128 *d, int s) {{");
    let _ = writeln!(s, "    putchar('[');");
    let _ = writeln!(s, "    for (int64_t r = 0; r < rows; r++) {{");
    let _ = writeln!(s, "        for (int64_t c = 0; c < cols; c++) {{");
    let _ = writeln!(s, "            if (c > 0) fputs(\", \", stdout);");
    let _ = writeln!(s, "            aba_print_dec(d[r * cols + c], s);");
    let _ = writeln!(s, "        }}");
    let _ = writeln!(s, "        if (r + 1 < rows) fputs(\"; \", stdout);");
    let _ = writeln!(s, "    }}");
    let _ = writeln!(s, "    putchar(']');");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_print_res(const aba_res *r, int s) {{");
    let _ = writeln!(s, "    if (r->ok) {{ fputs(\"Ok(\", stdout); aba_print_dec(r->m, s); putchar(')'); }}");
    let _ = writeln!(s, "    else {{ printf(\"Err(E%04d)\", r->err); }}");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_print_bool(int v) {{ fputs(v ? \"true\" : \"false\", stdout); }}");
    let _ = writeln!(s, "static void aba_print_char(unsigned char c) {{ putchar(c); }}");
    let _ = writeln!(s, "static void aba_print_iv(aba_iv v) {{ aba_print_dec(v.lo, v.s); fputs(\"..\", stdout); aba_print_dec(v.hi, v.s); }}");
    let _ = writeln!(s);
    let _ = writeln!(s, "/* M48: constructores de texto — el MISMO render de aba_print_* pero");
    let _ = writeln!(s, " * anexando a un buffer estático (la composición texto(…) es");
    let _ = writeln!(s, " * secuencial: el resultado vale hasta la siguiente llamada). */");
    let _ = writeln!(s, "static char aba_txt_buf[256][1024];");
    let _ = writeln!(s, "static int aba_txt_len[256];");
    let _ = writeln!(s, "static int aba_txt_slot = 0;");
    let _ = writeln!(s, "/* el reset AVANZA el anillo: el resultado de un texto() anidado");
    let _ = writeln!(s, " * (256 llamadas de profundidad de margen) sigue vivo en su slot */");
    let _ = writeln!(s, "static void aba_txt_reset(void) {{ aba_txt_slot = (aba_txt_slot + 1) % 256; aba_txt_len[aba_txt_slot] = 0; aba_txt_buf[aba_txt_slot][0] = 0; }}");
    let _ = writeln!(s, "static const char *aba_txt_take(void) {{ return aba_txt_buf[aba_txt_slot]; }}");
    let _ = writeln!(s, "static void aba_txt_putc(char c) {{ char *b = aba_txt_buf[aba_txt_slot]; if (aba_txt_len[aba_txt_slot] < 1023) {{ b[aba_txt_len[aba_txt_slot]++] = c; b[aba_txt_len[aba_txt_slot]] = 0; }} }}");
    let _ = writeln!(s, "static void aba_txt_put(const char *x) {{ while (*x) aba_txt_putc(*x++); }}");
    let _ = writeln!(s, "static void aba_txt_str(const char *x) {{ aba_txt_put(x); }}");
    let _ = writeln!(s, "static void aba_txt_bool(int v) {{ aba_txt_put(v ? \"true\" : \"false\"); }}");
    let _ = writeln!(s, "static void aba_txt_i128(aba_i128 v) {{");
    let _ = writeln!(s, "    if (v < 0) aba_txt_putc('-');");
    let _ = writeln!(s, "    aba_u128 u = v < 0 ? (aba_u128)(-(v + 1)) + 1 : (aba_u128)v;");
    let _ = writeln!(s, "    char buf[64]; int i = 0;");
    let _ = writeln!(s, "    if (u == 0) buf[i++] = '0';");
    let _ = writeln!(s, "    while (u > 0) {{ buf[i++] = (char)('0' + (int)(u % 10)); u /= 10; }}");
    let _ = writeln!(s, "    while (i > 0) aba_txt_putc(buf[--i]);");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_txt_int(int64_t v) {{ aba_txt_i128((aba_i128)v); }}");
    let _ = writeln!(s, "static void aba_txt_dec(aba_i128 m, int s) {{");
    let _ = writeln!(s, "    if (s == 0) {{ aba_txt_i128(m); return; }}");
    let _ = writeln!(s, "    if (m < 0) aba_txt_putc('-');");
    let _ = writeln!(s, "    aba_u128 u = m < 0 ? (aba_u128)(-(m + 1)) + 1 : (aba_u128)m;");
    let _ = writeln!(s, "    char buf[64]; int i = 0;");
    let _ = writeln!(s, "    if (u == 0) buf[i++] = '0';");
    let _ = writeln!(s, "    while (u > 0) {{ buf[i++] = (char)('0' + (int)(u % 10)); u /= 10; }}");
    let _ = writeln!(s, "    int total = i > s + 1 ? i : s + 1;");
    let _ = writeln!(s, "    while (i < total) buf[i++] = '0';");
    let _ = writeln!(s, "    int k;");
    let _ = writeln!(s, "    for (k = i - 1; k >= s; k--) aba_txt_putc(buf[k]);");
    let _ = writeln!(s, "    aba_txt_putc('.');");
    let _ = writeln!(s, "    for (k = s - 1; k >= 0; k--) aba_txt_putc(buf[k]);");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_txt_mat(aba_mat m, int s) {{");
    let _ = writeln!(s, "    aba_txt_putc('[');");
    let _ = writeln!(s, "    for (int64_t r = 0; r < m.rows; r++) {{");
    let _ = writeln!(s, "        for (int64_t c = 0; c < m.cols; c++) {{");
    let _ = writeln!(s, "            if (c > 0) aba_txt_put(\", \");");
    let _ = writeln!(s, "            aba_txt_dec(m.d[r * m.cols + c], s);");
    let _ = writeln!(s, "        }}");
    let _ = writeln!(s, "        if (r + 1 < m.rows) aba_txt_put(\"; \");");
    let _ = writeln!(s, "    }}");
    let _ = writeln!(s, "    aba_txt_putc(']');");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_txt_res(const aba_res *r, int s) {{");
    let _ = writeln!(s, "    if (r->ok) {{ aba_txt_put(\"Ok(\"); aba_txt_dec(r->m, s); aba_txt_putc(')'); }}");
    let _ = writeln!(s, "    else {{ char tmp[16]; snprintf(tmp, sizeof(tmp), \"Err(E%04d)\", r->err); aba_txt_put(tmp); }}");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_txt_iv(aba_iv v) {{ aba_txt_dec(v.lo, v.s); aba_txt_put(\"..\"); aba_txt_dec(v.hi, v.s); }}");
    let _ = writeln!(s);
    /* M12 (O-5): la frontera HABLA el catálogo — error_message traduce el
     * número de E-code de aba_res al título canónico en español (misma
     * fuente que el checker: RFC-0002 Apéndice B). El nombre va CALIFICADO
     * por módulo: varios .aba enlazados juntos no colisionan. */
    let em = format!("abada_{}_error_message", san(module));
    let _ = writeln!(s, "const char *{}(int err) {{", em);
    let _ = writeln!(s, "    switch (err) {{");
    for (num, title) in DiagCode::catalog() {
        let _ = writeln!(s, "        case {}: return \"{}\";", num, c_escape(title));
    }
    let _ = writeln!(s, "        default: return \"error desconocido\";");
    let _ = writeln!(s, "    }}");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s);
    let _ = writeln!(s, "static void aba_matmul(aba_i128 *restrict out, const aba_mat *a, const aba_mat *b) {{");
    let _ = writeln!(s, "    if (a->cols != b->rows) aba_abort(\"matmul: cols(A) != rows(B)\");");
    let _ = writeln!(s, "    for (int64_t i = 0; i < a->rows; i++)");
    let _ = writeln!(s, "        for (int64_t j = 0; j < b->cols; j++) {{");
    let _ = writeln!(s, "            aba_i128 acc = 0;");
    let _ = writeln!(s, "            for (int64_t k = 0; k < a->cols; k++) acc += a->d[i * a->cols + k] * b->d[k * b->cols + j];");
    let _ = writeln!(s, "            out[i * b->cols + j] = acc;");
    let _ = writeln!(s, "        }}");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_hadamard(aba_i128 *restrict out, const aba_mat *a, const aba_mat *b) {{");
    let _ = writeln!(s, "    if (a->rows != b->rows || a->cols != b->cols) aba_abort(\"hadamard: dimensiones distintas\");");
    let _ = writeln!(s, "    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = a->d[i] * b->d[i];");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_matadd(aba_i128 *restrict out, const aba_mat *a, const aba_mat *b, int sa, int sb, int sm) {{");
    let _ = writeln!(s, "    if (a->rows != b->rows || a->cols != b->cols) aba_abort(\"suma: dimensiones distintas\");");
    let _ = writeln!(s, "    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = aba_align(a->d[i], sa, sm) + aba_align(b->d[i], sb, sm);");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_matsub(aba_i128 *restrict out, const aba_mat *a, const aba_mat *b, int sa, int sb, int sm) {{");
    let _ = writeln!(s, "    if (a->rows != b->rows || a->cols != b->cols) aba_abort(\"resta: dimensiones distintas\");");
    let _ = writeln!(s, "    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = aba_align(a->d[i], sa, sm) - aba_align(b->d[i], sb, sm);");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_transpose(aba_i128 *restrict out, const aba_mat *a) {{");
    let _ = writeln!(s, "    for (int64_t i = 0; i < a->rows; i++)");
    let _ = writeln!(s, "        for (int64_t j = 0; j < a->cols; j++) out[j * a->rows + i] = a->d[i * a->cols + j];");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static aba_i128 aba_matsum(const aba_mat *a) {{ aba_i128 acc = 0; for (int64_t i = 0; i < a->rows * a->cols; i++) acc += a->d[i]; return acc; }}");
    let _ = writeln!(s, "static void aba_matsumaxis(aba_i128 *restrict out, const aba_mat *a, int axis) {{");
    let _ = writeln!(s, "    if (axis == 0) {{ for (int64_t j = 0; j < a->cols; j++) {{ aba_i128 s = 0; for (int64_t i = 0; i < a->rows; i++) s += a->d[i * a->cols + j]; out[j] = s; }} }}");
    let _ = writeln!(s, "    else {{ for (int64_t i = 0; i < a->rows; i++) {{ aba_i128 s = 0; for (int64_t j = 0; j < a->cols; j++) s += a->d[i * a->cols + j]; out[i] = s; }} }}");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_matsumaxis_f(double *restrict out, const aba_fmat *a, int axis) {{");
    let _ = writeln!(s, "    if (axis == 0) {{ for (int64_t j = 0; j < a->cols; j++) {{ double s = 0.0; for (int64_t i = 0; i < a->rows; i++) s += a->d[i * a->cols + j]; out[j] = s; }} }}");
    let _ = writeln!(s, "    else {{ for (int64_t i = 0; i < a->rows; i++) {{ double s = 0.0; for (int64_t j = 0; j < a->cols; j++) s += a->d[i * a->cols + j]; out[i] = s; }} }}");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_copy_mat(aba_i128 *restrict out, const aba_mat *a) {{ for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = a->d[i]; }}
static void aba_copy_buf(aba_i128 *restrict out, const aba_i128 *src, int64_t n) {{ for (int64_t i = 0; i < n; i++) out[i] = src[i]; }}");
    let _ = writeln!(s);
    let _ = writeln!(s, "/* Universo Approx (M4): conversiones en la frontera Exact↔Approx. */");
    let _ = writeln!(s, "/* Espejo EXACTO de interp::exact_checked — no cambiar sin cambiar ambos. */");
    let _ = writeln!(s, "static double aba_p10f(int k) {{ double r = 1.0; while (k-- > 0) r *= 10.0; return r; }}");
    /* M43 — aritmética de intervalos hacia afuera (espejo de interval.rs). */
    let _ = writeln!(s, "static aba_iv aba_ivmk(aba_i128 lo, aba_i128 hi, int s) {{ aba_iv r; r.lo = lo; r.hi = hi; r.s = s; return r; }}");
    let _ = writeln!(s, "static aba_i128 aba_fdiv(aba_i128 a, aba_i128 b) {{ aba_i128 q = a / b; if ((a % b != 0) && ((a < 0) != (b < 0))) q -= 1; return q; }}");
    let _ = writeln!(s, "static aba_i128 aba_cdiv(aba_i128 a, aba_i128 b) {{ return -aba_fdiv(-a, b); }}");
    let _ = writeln!(s, "static aba_iv aba_ivadd(aba_iv a, aba_iv b) {{ if (a.s < b.s) {{ a.lo = aba_align(a.lo, a.s, b.s); a.hi = aba_align(a.hi, a.s, b.s); a.s = b.s; }} else if (b.s < a.s) {{ b.lo = aba_align(b.lo, b.s, a.s); b.hi = aba_align(b.hi, b.s, a.s); b.s = a.s; }} return aba_ivmk(a.lo + b.lo, a.hi + b.hi, a.s); }}");
    let _ = writeln!(s, "static aba_iv aba_ivsub(aba_iv a, aba_iv b) {{ if (a.s < b.s) {{ a.lo = aba_align(a.lo, a.s, b.s); a.hi = aba_align(a.hi, a.s, b.s); a.s = b.s; }} else if (b.s < a.s) {{ b.lo = aba_align(b.lo, b.s, a.s); b.hi = aba_align(b.hi, b.s, a.s); b.s = a.s; }} return aba_ivmk(a.lo - b.hi, a.hi - b.lo, a.s); }}");
    let _ = writeln!(s, "static aba_iv aba_ivmul(aba_iv a, aba_iv b) {{ aba_i128 c[4] = {{ a.lo * b.lo, a.lo * b.hi, a.hi * b.lo, a.hi * b.hi }}; aba_i128 lo = c[0], hi = c[0]; for (int i = 1; i < 4; i++) {{ if (c[i] < lo) lo = c[i]; if (c[i] > hi) hi = c[i]; }} return aba_ivmk(lo, hi, a.s + b.s); }}");
    let _ = writeln!(s, "static aba_iv aba_ivneg(aba_iv a) {{ return aba_ivmk(-a.hi, -a.lo, a.s); }}");
    let _ = writeln!(s, "static aba_iv aba_ivdiv(aba_iv a, aba_iv b, int f) {{");
    let _ = writeln!(s, "    if (b.lo <= 0 && 0 <= b.hi) aba_abort(\"E0804: el denominador del intervalo contiene al cero\");");
    let _ = writeln!(s, "    int shift = b.s - a.s + f;");
    let _ = writeln!(s, "    aba_i128 as_[2] = {{ a.lo, a.hi }}, bs[2] = {{ b.lo, b.hi }};");
    let _ = writeln!(s, "    aba_i128 lo = 0, hi = 0; int first = 1;");
    let _ = writeln!(s, "    for (int i = 0; i < 2; i++) for (int j = 0; j < 2; j++) {{");
    let _ = writeln!(s, "        aba_i128 qf, qc;");
    let _ = writeln!(s, "        if (shift >= 0) {{ aba_i128 num = as_[i] * aba_p10(shift); qf = aba_fdiv(num, bs[j]); qc = aba_cdiv(num, bs[j]); }}");
    let _ = writeln!(s, "        else {{ aba_i128 den = bs[j] * aba_p10(-shift); qf = aba_fdiv(as_[i], den); qc = aba_cdiv(as_[i], den); }}");
    let _ = writeln!(s, "        if (first) {{ lo = qf; hi = qc; first = 0; }} else {{ if (qf < lo) lo = qf; if (qc > hi) hi = qc; }}");
    let _ = writeln!(s, "    }}");
    let _ = writeln!(s, "    return aba_ivmk(lo, hi, f); }}");
    let _ = writeln!(s, "static aba_i128 aba_ivwidth(aba_iv a) {{ return a.hi - a.lo; }}");
    let _ = writeln!(s, "static int aba_ivin_dec(aba_i128 m, int ms, aba_iv a) {{ if (a.s < ms) {{ a.lo = aba_align(a.lo, a.s, ms); a.hi = aba_align(a.hi, a.s, ms); a.s = ms; }} else {{ m = aba_align(m, ms, a.s); }} return (a.lo <= m) && (m <= a.hi); }}");
    let _ = writeln!(s, "static int aba_ivin(aba_iv a, aba_iv b) {{ if (a.s < b.s) {{ a.lo = aba_align(a.lo, a.s, b.s); a.hi = aba_align(a.hi, a.s, b.s); a.s = b.s; }} else if (b.s < a.s) {{ b.lo = aba_align(b.lo, b.s, a.s); b.hi = aba_align(b.hi, b.s, a.s); b.s = a.s; }} return (b.lo <= a.lo) && (a.hi <= b.hi); }}");
    let _ = writeln!(s, "static double aba_dec_to_double(aba_i128 m, int s) {{");
    let _ = writeln!(s, "    /* decimal exacto → double: redondeo AL MÁS CERCANO del decimal (§2.6). */");
    let _ = writeln!(s, "    /* Se construye la cadena decimal y la parsea strtod (correctamente redondeado). */");
    let _ = writeln!(s, "    char buf[64]; int i = 0;");
    let _ = writeln!(s, "    aba_i128 a = m < 0 ? -m : m;");
    let _ = writeln!(s, "    char digs[48]; int n = 0;");
    let _ = writeln!(s, "    if (a == 0) digs[n++] = '0';");
    let _ = writeln!(s, "    while (a > 0) {{ digs[n++] = (char)('0' + (int)(a % 10)); a /= 10; }}");
    let _ = writeln!(s, "    if (m < 0) buf[i++] = '-';");
    let _ = writeln!(s, "    if (s == 0) {{ for (int k = n - 1; k >= 0; k--) buf[i++] = digs[k]; }}");
    let _ = writeln!(s, "    else {{");
    let _ = writeln!(s, "        int total = n > s ? n : s + 1;");
    let _ = writeln!(s, "        for (int k = total - 1; k >= 0; k--) {{");
    let _ = writeln!(s, "            if (k == s - 1) buf[i++] = '.';");
    let _ = writeln!(s, "            buf[i++] = (k < n) ? digs[k] : '0';");
    let _ = writeln!(s, "        }}");
    let _ = writeln!(s, "    }}");
    let _ = writeln!(s, "    buf[i] = 0;");
    let _ = writeln!(s, "    return strtod(buf, 0);");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static aba_res aba_exact_checked(double v, int p, int f) {{");
    let _ = writeln!(s, "    /* Espejo de interp::exact_checked — aritmética pura, sin libm. */");
    let _ = writeln!(s, "    aba_res r;");
    let _ = writeln!(s, "    if (v != v || v > 1.7976931348623157e308 || v < -1.7976931348623157e308) {{");
    let _ = writeln!(s, "        r.ok = 0; r.err = 702; r.m = 0; return r; /* NaN/Inf → E0702 */");
    let _ = writeln!(s, "    }}");
    let _ = writeln!(s, "    double scale = 1.0; for (int k = 0; k < f; k++) scale *= 10.0;");
    let _ = writeln!(s, "    double d = v * scale;");
    let _ = writeln!(s, "    /* trunc sin math.h: |d| < 2^63 → cast (long long); si no, ya es entero. */");
    let _ = writeln!(s, "    double t;");
    let _ = writeln!(s, "    if (d == 0.0 || d >= 9.2233720368547758e18 || d <= -9.2233720368547758e18) t = d;");
    let _ = writeln!(s, "    else t = (double)(long long)d;");
    let _ = writeln!(s, "    double fr = d - t; if (fr < 0.0) fr = -fr;");
    let _ = writeln!(s, "    double m = t;");
    let _ = writeln!(s, "    /* half-even: fr == 0.5 implica |t| < 2^53 → el cast es seguro. */");
    let _ = writeln!(s, "    if (fr > 0.5 || (fr == 0.5 && (((long long)t) % 2) != 0)) m += (d > 0.0) ? 1.0 : -1.0;");
    let _ = writeln!(s, "    aba_i128 max = 1;");
    let _ = writeln!(s, "    if (p <= 38) {{ for (int k = 0; k < p; k++) max *= 10; }}");
    let _ = writeln!(s, "    else max = (((aba_i128)0x7fffffffffffffff) << 64) | (aba_i128)0xffffffffffffffffULL;");
    let _ = writeln!(s, "    double am = m < 0.0 ? -m : m;");
    let _ = writeln!(s, "    if (!(am < (double)max)) {{ r.ok = 0; r.err = 702; r.m = 0; return r; }}");
    let _ = writeln!(s, "    r.ok = 1; r.err = 0; r.m = (aba_i128)m; return r;");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_print_real(double v) {{ printf(\"%.17g\", v); }}");
    let _ = writeln!(s);
    let _ = writeln!(s, "/* Matrices flotantes (universo Approx): mismo orden de reducción que el oráculo. */");
    let _ = writeln!(s, "static void aba_matmul_f(double *restrict out, const aba_fmat *a, const aba_fmat *b) {{");
    let _ = writeln!(s, "    if (a->cols != b->rows) aba_abort(\"matmul: cols(A) != rows(B)\");");
    let _ = writeln!(s, "    for (int64_t i = 0; i < a->rows; i++)");
    let _ = writeln!(s, "        for (int64_t j = 0; j < b->cols; j++) {{");
    let _ = writeln!(s, "            double acc = 0.0;");
    let _ = writeln!(s, "            for (int64_t k = 0; k < a->cols; k++) acc += a->d[i * a->cols + k] * b->d[k * b->cols + j];");
    let _ = writeln!(s, "            out[i * b->cols + j] = acc;");
    let _ = writeln!(s, "        }}");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_hadamard_f(double *restrict out, const aba_fmat *a, const aba_fmat *b) {{");
    let _ = writeln!(s, "    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = a->d[i] * b->d[i];");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_matadd_f(double *restrict out, const aba_fmat *a, const aba_fmat *b) {{");
    let _ = writeln!(s, "    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = a->d[i] + b->d[i];");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_matsub_f(double *restrict out, const aba_fmat *a, const aba_fmat *b) {{");
    let _ = writeln!(s, "    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = a->d[i] - b->d[i];");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_transpose_f(double *restrict out, const aba_fmat *a) {{");
    let _ = writeln!(s, "    for (int64_t i = 0; i < a->rows; i++)");
    let _ = writeln!(s, "        for (int64_t j = 0; j < a->cols; j++) out[j * a->rows + i] = a->d[i * a->cols + j];");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static double aba_matsum_f(const aba_fmat *a) {{ double acc = 0.0; for (int64_t i = 0; i < a->rows * a->cols; i++) acc += a->d[i]; return acc; }}");
    let _ = writeln!(s);
    let _ = writeln!(s, "/* Elementales sobre matrices (espejo de map_mat en el oráculo). */");
    let _ = writeln!(s, "static void aba_mat_round(aba_i128 *restrict out, const aba_mat *a, int from, int to, int mode) {{");
    let _ = writeln!(s, "    for (int64_t i = 0; i < a->rows * a->cols; i++) {{");
    let _ = writeln!(s, "        aba_i128 x = a->d[i];");
    let _ = writeln!(s, "        if (to > from) {{ int k = to - from; while (k-- > 0) x *= 10; }}");
    let _ = writeln!(s, "        else if (to < from) x = aba_divround(x, aba_p10(from - to), mode);");
    let _ = writeln!(s, "        out[i] = x;");
    let _ = writeln!(s, "    }}");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "/* M17: raíz EXACTA correctamente redondeada — isqrt por búsqueda binaria");
    let _ = writeln!(s, "   en u128 y umbral entero n ≥ r²+r+1 (sin empates; la demostración del");
    let _ = writeln!(s, "   intervalo que ENCIERRA: r² ≤ n < (r+1)²). */");
    let _ = writeln!(s, "static aba_i128 aba_isqrt(aba_i128 n) {{");
    let _ = writeln!(s, "    if (n < 2) return n;");
    let _ = writeln!(s, "    aba_u128 nu = (aba_u128)n, lo = 1, hi = nu >> 1;");
    let _ = writeln!(s, "    /* el presupuesto de compila garantiza n < 10^38 → r < 10^19;");
    let _ = writeln!(s, "       con hi acotado, mid² ≤ 10^38 cabe en u128 sin overflow */");
    let _ = writeln!(s, "    if (hi > 10000000000000000000ULL) hi = 10000000000000000000ULL;");
    let _ = writeln!(s, "    while (lo < hi) {{");
    let _ = writeln!(s, "        aba_u128 mid = lo + (hi - lo + 1) / 2;");
    let _ = writeln!(s, "        if (mid * mid <= nu) lo = mid; else hi = mid - 1;");
    let _ = writeln!(s, "    }}");
    let _ = writeln!(s, "    return (aba_i128)lo;");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static aba_i128 aba_sqrt_round(aba_i128 v, int sa, int f, int mode) {{");
    let _ = writeln!(s, "    aba_i128 n = v * aba_p10(2 * f - sa);");
    let _ = writeln!(s, "    aba_i128 r = aba_isqrt(n);");
    let _ = writeln!(s, "    aba_u128 nu = (aba_u128)n, r2 = (aba_u128)r * (aba_u128)r;");
    let _ = writeln!(s, "    switch (mode) {{");
    let _ = writeln!(s, "        case ABA_FLOOR: case ABA_TRUNCATE: return r;");
    let _ = writeln!(s, "        case ABA_CEILING: return (nu == r2) ? r : r + 1;");
    let _ = writeln!(s, "        default: return (nu >= r2 + (aba_u128)r + 1) ? r + 1 : r;");
    let _ = writeln!(s, "    }}");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_mat_sqrt(aba_i128 *restrict out, const aba_mat *a, int sa, int f, int mode) {{");
    let _ = writeln!(s, "    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = aba_sqrt_round(a->d[i], sa, f, mode);");
    let _ = writeln!(s, "}}");
    /* M19: b^e con detección de overflow (0 = desbordaría) — el caller
       trata el desborde como "demasiado grande", correcto para la búsqueda
       binaria y para el umbral de paridad. */
    let _ = writeln!(s, "static int aba_powfits(aba_u128 b, int e, aba_u128 *out) {{");
    let _ = writeln!(s, "    aba_u128 r = 1;");
    let _ = writeln!(s, "    for (int i = 0; i < e; i++) {{");
    let _ = writeln!(s, "        if (r > (aba_u128)-1 / b) return 0;");
    let _ = writeln!(s, "        r *= b;");
    let _ = writeln!(s, "    }}");
    let _ = writeln!(s, "    *out = r;");
    let _ = writeln!(s, "    return 1;");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static aba_i128 aba_nroot(aba_i128 n, int deg) {{");
    let _ = writeln!(s, "    if (n < 2) return n;");
    let _ = writeln!(s, "    aba_u128 nu = (aba_u128)n, lo = 1, hi = nu, q;");
    let _ = writeln!(s, "    while (lo < hi) {{");
    let _ = writeln!(s, "        aba_u128 mid = lo + (hi - lo + 1) / 2;");
    let _ = writeln!(s, "        if (aba_powfits(mid, deg, &q) && q <= nu) lo = mid; else hi = mid - 1;");
    let _ = writeln!(s, "    }}");
    let _ = writeln!(s, "    return (aba_i128)lo;");
    let _ = writeln!(s, "}}");
    /* M19: raíz N-ésima correctamente redondeada — umbral 2N ≥ rⁿ+(r+1)ⁿ SIN
       empates por paridad (rⁿ y (r+1)ⁿ consecutivos → suma impar; 2N par).
       Si (r+1)ⁿ o la suma desbordan aba_u128, son > 2N seguro → piso.
       El presupuesto garantiza N < 10^38 < 2^127 → 2N cabe. */
    let _ = writeln!(s, "static aba_i128 aba_nroot_round(aba_i128 v, int deg, int sa, int f, int mode) {{");
    let _ = writeln!(s, "    aba_i128 n = v * aba_p10(deg * f - sa);");
    let _ = writeln!(s, "    aba_i128 r = aba_nroot(n, deg);");
    let _ = writeln!(s, "    aba_u128 nu = (aba_u128)n, rp;");
    let _ = writeln!(s, "    int okp = aba_powfits((aba_u128)r, deg, &rp);");
    let _ = writeln!(s, "    switch (mode) {{");
    let _ = writeln!(s, "        case ABA_FLOOR: case ABA_TRUNCATE: return r;");
    let _ = writeln!(s, "        case ABA_CEILING: return (okp && rp == nu) ? r : r + 1;");
    let _ = writeln!(s, "        default: {{");
    let _ = writeln!(s, "            aba_u128 rp1;");
    let _ = writeln!(s, "            if (!aba_powfits((aba_u128)r + 1, deg, &rp1)) return r;");
    let _ = writeln!(s, "            if (rp > (aba_u128)-1 - rp1) return r;");
    let _ = writeln!(s, "            aba_u128 dosn = nu * 2; /* N < 2^127 → cabe */");
    let _ = writeln!(s, "            return (dosn >= rp + rp1) ? r + 1 : r;");
    let _ = writeln!(s, "        }}");
    let _ = writeln!(s, "    }}");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_mat_nroot(aba_i128 *restrict out, const aba_mat *a, int deg, int sa, int f, int mode) {{");
    let _ = writeln!(s, "    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = aba_nroot_round(a->d[i], deg, sa, f, mode);");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_mat_div(aba_i128 *restrict out, const aba_mat *a, aba_i128 y, int sa, int sy, int f, int mode) {{");
    let _ = writeln!(s, "    int e = f + sy - sa;");
    let _ = writeln!(s, "    for (int64_t i = 0; i < a->rows * a->cols; i++) {{");
    let _ = writeln!(s, "        aba_i128 num, den;");
    let _ = writeln!(s, "        if (e >= 0) {{ num = aba_align(a->d[i], sa, sa + e); den = y; }}");
    let _ = writeln!(s, "        else {{ num = a->d[i]; den = aba_align(y, sy, sy - e); }}");
    let _ = writeln!(s, "        out[i] = aba_divround(num, den, mode);");
    let _ = writeln!(s, "    }}");
    let _ = writeln!(s, "}}");
    let _ = writeln!(s, "static void aba_mat_abs(aba_i128 *restrict out, const aba_mat *a) {{");
    let _ = writeln!(s, "    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = aba_abs(a->d[i]);");
    let _ = writeln!(s, "}}");
    s
}

fn c_mode(m: super::RMode) -> &'static str {
    match m {
        super::RMode::HalfEven => "ABA_HALF_EVEN",
        super::RMode::HalfAway => "ABA_HALF_AWAY",
        super::RMode::Floor => "ABA_FLOOR",
        super::RMode::Ceiling => "ABA_CEILING",
        super::RMode::Truncate => "ABA_TRUNCATE",
    }
}

fn c_op(op: abada_lang::ast::CmpOp) -> &'static str {
    use abada_lang::ast::CmpOp::*;
    match op {
        Eq => "==",
        Ne => "!=",
        Lt => "<",
        Le => "<=",
        Gt => ">",
        Ge => ">=",
        In => unreachable!("`in` se emite como IvIn (M43), nunca como comparación C"),
    }
}

/// Emite el módulo completo (helpers + funciones). Devuelve C99.
pub fn emit_module(m: &IrModule) -> String {
    let mut s = preamble(&m.module);
    // Prototipos adelantados (M6): el módulo fusionado puede llamar funciones
    // definidas más abajo (el principal se emite antes que sus deps).
    if m.fns.len() > 1 {
        for f in &m.fns {
            // Dims genéricas primero (mismo orden que la definición).
            let mut ps: Vec<String> = f
                .generic_names
                .iter()
                .map(|g| format!("int64_t {}", dim_param(g)))
                .collect();
            ps.extend(f
                .params
                .iter()
                .map(|(pn, shape)| match shape {
                    super::Shape::Mat => format!("aba_mat {}", param_name(pn)),
                    super::Shape::MatF64 => format!("aba_fmat {}", param_name(pn)),
                    super::Shape::F64 => format!("double {}", param_name(pn)),
                    super::Shape::F32 => format!("float {}", param_name(pn)),
                    super::Shape::Fuente => format!("aba_i128 {}", param_name(pn)),
                    super::Shape::Str => format!("const char * {}", param_name(pn)),
                    // M50: el byte de frontera entra como `unsigned char`.
                    super::Shape::Char => format!("unsigned char {}", param_name(pn)),
                    _ => format!("aba_i128 {}", param_name(pn)),
                }));
            let extra = match f.ret {
                RetKind::Mat | RetKind::ResMat => ", aba_i128 *restrict out",
                _ => "",
            };
            // M16: ResMat también entrega por `out`; sin params → sin coma
            // colgante (igual que la firma de la definición).
            let mut inner = ps.join(", ");
            if inner.is_empty() {
                inner = extra.trim_start_matches(',').trim_start().to_string();
            } else {
                inner.push_str(extra);
            }
            let _ = writeln!(s, "static {} {}({});", k_of_ret(f), c_name(m, f), inner);
        }
        let _ = writeln!(s);
    }
    for f in &m.fns {
        let _ = writeln!(s);
        let _ = writeln!(s, "/* ── {} {} ── */", if f.export { "export" } else { "privada" }, f.name);
        let code = match emit_fn(m, f) {
            Ok(c) => c,
            Err(e) => format!("/* ERROR de emisión en {}: {} */", f.name, e),
        };
        let _ = writeln!(s, "{}", code);
    }
    // Frontera FFI: wrappers públicos con guardas one-check-at-the-border.
    for f in m.fns.iter().filter(|f| f.export) {
        let _ = writeln!(s);
        let _ = writeln!(s, "/* ABI export: {} (un check en la frontera) */", f.name);
        let code = match emit_abi_def(m, f) {
            Ok(c) => c,
            Err(e) => format!("/* ERROR de ABI en {}: {} */", f.name, e),
        };
        let _ = writeln!(s, "{}", code);
    }
    s
}

fn emit_fn(m: &IrModule, f: &IrFn) -> R<String> {
    let mut s = String::new();
    // Firma: dims genéricas primero, luego parámetros, luego out si Mat.
    let mut sig: Vec<String> = Vec::new();
    for g in &f.generic_names {
        sig.push(format!("int64_t {}", dim_param(g)));
    }
    for (pn, shape) in &f.params {
        sig.push(match shape {
            super::Shape::Scalar | super::Shape::Fuente => format!("aba_i128 {}", param_name(pn)),
            super::Shape::Mat => format!("aba_mat {}", param_name(pn)),
            super::Shape::F64 => format!("double {}", param_name(pn)),
            super::Shape::F32 => format!("float {}", param_name(pn)),
            super::Shape::MatF64 => format!("aba_fmat {}", param_name(pn)),
            super::Shape::Iv => format!("aba_iv {}", param_name(pn)),
            super::Shape::Str => format!("const char * {}", param_name(pn)),
            super::Shape::Char => format!("unsigned char {}", param_name(pn)),
        });
    }
    let (ret_ty, out_param) = match f.ret {
        RetKind::ScalarDec => ("aba_i128".to_string(), ""),
        RetKind::ScalarBool => ("int".to_string(), ""),
        RetKind::ResScalar => ("aba_res".to_string(), ""),
        RetKind::ResMat => ("aba_res".to_string(), ", aba_i128 *restrict out"),
        RetKind::Mat => ("void".to_string(), ", aba_i128 *restrict out"),
        RetKind::ScalarF64 => ("double".to_string(), ""),
        RetKind::ScalarF32 => ("float".to_string(), ""),
        RetKind::ScalarStr => ("const char *".to_string(), ""),
        RetKind::ScalarChar => ("unsigned char".to_string(), ""),
        RetKind::ScalarIv => ("aba_iv".to_string(), ""),
    };
    let mut full_sig = sig.join(", ");
    if full_sig.is_empty() {
        full_sig = out_param.trim_start_matches(',').trim_start().to_string();
    } else {
        full_sig.push_str(out_param);
    }
    let _ = writeln!(s, "static {} {}({}) {{", ret_ty, c_name(m, f), full_sig);

    // Alias de parámetros: el cuerpo usa los temporales SSA v0..vn.
    for (i, (pn, shape)) in f.params.iter().enumerate() {
        let _ = writeln!(
            s,
            "    {} v{} = {};",
            match shape {
                super::Shape::Mat => "aba_mat",
                super::Shape::F64 => "double",
                super::Shape::F32 => "float",
                super::Shape::MatF64 => "aba_fmat",
                // M49: la cadena de frontera entra como `const char *`.
                super::Shape::Str => "const char *",
                // M50: el byte de frontera entra como `unsigned char`.
                super::Shape::Char => "unsigned char",
                _ => "aba_i128",
            },
            i,
            param_name(pn)
        );
    }

    // Declaraciones de temporales en orden (los operandos ya declarados).
    for t in f.params.len() as u32..f.ntmps {
        let k = f.kind_of(t);
        match k {
            Kind::Mat => {
                let (rows_e, cols_e) = mat_dims_expr(m, f, t)?;
                let _ = writeln!(s, "    aba_i128 b{}[({}) * ({})]; aba_mat v{} = {{ (int64_t)({}), (int64_t)({}), b{} }};", t, rows_e, cols_e, t, rows_e, cols_e, t);
            }
            Kind::MatF64 => {
                let (rows_e, cols_e) = mat_dims_expr(m, f, t)?;
                let _ = writeln!(s, "    double b{}[({}) * ({})]; aba_fmat v{} = {{ (int64_t)({}), (int64_t)({}), b{} }};", t, rows_e, cols_e, t, rows_e, cols_e, t);
            }
            Kind::Res => {
                // M16: un Result con carga de MATRIZ necesita buffer propio.
                if let Some((r, c)) = res_payload_dims(m, f, t) {
                    let _ = writeln!(s, "    aba_i128 b{}[({}) * ({})]; aba_res v{};", t, r, c, t);
                } else {
                    let _ = writeln!(s, "    {} v{};", k_of(f, t), t);
                }
            }
            _ => {
                let _ = writeln!(s, "    {} v{};", k_of(f, t), t);
            }
        }
    }

    // Asignaciones de φ por arista: al final del bloque predecesor.
    let mut edge_writes: BTreeMap<u32, Vec<(u32, u32)>> = BTreeMap::new();
    for b in &f.blocks {
        for phi in &b.phis {
            for (pred, val) in &phi.inputs {
                edge_writes.entry(*pred).or_default().push((phi.dst, *val));
            }
        }
    }

    // Bloques con etiquetas y gotos.
    let _ = writeln!(s, "    goto L0;");
    for (bi, b) in f.blocks.iter().enumerate() {
        let _ = writeln!(s, "L{}:;", bi);
        for ins in &b.ins {
            let line = emit_ins(m, f, ins).unwrap_or_else(|e| format!("aba_abort(\"error de emisión: {}\");", e));
            for l in line.lines() {
                let _ = writeln!(s, "    {}", l);
            }
        }
        if let Some(writes) = edge_writes.get(&(bi as u32)) {
            for (dst, val) in writes {
                let _ = writeln!(s, "    v{} = v{};", dst, val);
            }
        }
        match &b.term {
            Some(Term::Ret(Some(t))) => match f.kind_of(*t) {
                Kind::Mat => {
                    let _ = writeln!(s, "    aba_copy_mat(out, &v{});", t);
                    if f.ret == RetKind::ResMat {
                        // M16: en una fn ResMat el retorno sigue siendo aba_res
                        // (Ok tras el `?` o checked sobre matriz).
                        let _ = writeln!(s, "    {{ aba_res _r; _r.ok = 1; _r.err = 0; _r.m = 0; return _r; }}");
                    } else {
                        let _ = writeln!(s, "    return;");
                    }
                }
                Kind::Res if f.ret == RetKind::ResMat => {
                    // M16: el payload (matriz) sale por `out`; el canal Ok/Err
                    // por el retorno aba_res. Fuente: la Checked (copia &v{src})
                    // o una llamada ResMat (el payload ya vive en b{t}).
                    let mut payload = t;
                    let mut from_call = false;
                    'outer: for bb in &f.blocks {
                        for ins in &bb.ins {
                            match ins {
                                Ins::Checked { dst, src, .. } if *dst == *t => {
                                    payload = src;
                                    break 'outer;
                                }
                                Ins::Call { dst: Some(cd), .. } if *cd == *t => {
                                    from_call = true;
                                    break 'outer;
                                }
                                _ => {}
                            }
                        }
                    }
                    // Err → el aba_res completo viaja intacto (sin payload).
                    let _ = writeln!(s, "    if (!v{}.ok) {{ return v{}; }}", t, t);
                    if from_call {
                        match res_payload_dims(m, f, *t) {
                            Some((r, c)) => {
                                let _ = writeln!(s, "    aba_copy_buf(out, b{}, ({}) * ({}));", t, r, c);
                            }
                            None => {
                                let _ = writeln!(s, "    aba_abort(\"dims del payload ResMat desconocidas\");");
                            }
                        }
                    } else {
                        let _ = writeln!(s, "    aba_copy_mat(out, &v{});", payload);
                    }
                    let _ = writeln!(s, "    {{ aba_res _r; _r.ok = 1; _r.err = 0; _r.m = 0; return _r; }}");
                }
                Kind::Res => {
                    let _ = writeln!(s, "    return v{};", t);
                }
                _ if f.ret == RetKind::ResScalar => {
                    // Un valor directo devuelto desde una función Result ya
                    // demostró su rango en compila: se envuelve como Ok.
                    let _ = writeln!(s, "    {{ aba_res _r; _r.ok = 1; _r.err = 0; _r.m = v{}; return _r; }}", t);
                }
                _ => {
                    let _ = writeln!(s, "    return v{};", t);
                }
            },
            Some(Term::Ret(None)) => {
                let _ = writeln!(s, "    aba_abort(\"return vacío\");");
                match f.ret {
                    RetKind::Mat => {
                        let _ = writeln!(s, "    return;");
                    }
                    RetKind::ScalarBool => {
                        let _ = writeln!(s, "    return 0;");
                    }
                    RetKind::ResScalar | RetKind::ResMat => {
                        let _ = writeln!(s, "    {{ aba_res z = {{0, 0, 0}}; return z; }}");
                    }
                    _ => {
                        let _ = writeln!(s, "    return (aba_i128)0;");
                    }
                }
            }
            Some(Term::Jmp(t)) => {
                let _ = writeln!(s, "    goto L{};", t);
            }
            Some(Term::Br { cond, t, f: fb }) => {
                let _ = writeln!(s, "    if (v{}) goto L{};", cond, t);
                let _ = writeln!(s, "    goto L{};", fb);
            }
            None => {
                let _ = writeln!(s, "    aba_abort(\"bloque sin terminador\");");
            }
        }
    }
    let _ = writeln!(s, "}}");
    Ok(s)
}

/// Dims C del buffer de un temporal matriz (declaración VLA).
fn mat_dims_expr(m: &IrModule, f: &IrFn, t: u32) -> R<(String, String)> {
    let mut seen: Vec<u32> = vec![t];
    mat_dims_inner(m, f, t, &mut seen)
}

fn mat_dims_inner(m: &IrModule, f: &IrFn, t: u32, seen: &mut Vec<u32>) -> R<(String, String)> {
    // M16: los parámetros son alias `aba_mat v{t} = p_{…}` — sus dims son
    // campos del struct, legibles en C.
    if (t as usize) < f.params.len() {
        return Ok((format!("v{}.rows", t), format!("v{}.cols", t)));
    }
    for b in &f.blocks {
        for ins in &b.ins {
            if ins.dst() == Some(t) {
                return match ins {
                    Ins::MatLit { rows, cols, .. } => Ok((format!("{}", rows), format!("{}", cols))),
                    Ins::Mul { lhs, rhs, .. } => Ok((format!("v{}.rows", lhs), format!("v{}.cols", rhs))),
                    Ins::Hadamard { lhs, .. } | Ins::Add { lhs, .. } | Ins::Sub { lhs, .. } => {
                        Ok((format!("v{}.rows", lhs), format!("v{}.cols", lhs)))
                    }
                    Ins::Transpose { src, .. } => Ok((format!("v{}.cols", src), format!("v{}.rows", src))),
                    Ins::RoundMode { src, .. } | Ins::Abs { src, .. } | Ins::SqrtMode { src, .. } | Ins::NrootMode { src, .. } => {
                        Ok((format!("v{}.rows", src), format!("v{}.cols", src)))
                    }
                    Ins::DivMode { lhs, .. } => Ok((format!("v{}.rows", lhs), format!("v{}.cols", lhs))),
                    // M14: sum_axis colapsa un eje — 0 → fila 1×C, 1 → columna R×1.
                    Ins::SumAxis { src, axis, .. } => {
                        if *axis == 0 {
                            Ok(("1".to_string(), format!("v{}.cols", src)))
                        } else {
                            Ok((format!("v{}.rows", src), "1".to_string()))
                        }
                    }
                    // M30: dims CONSTANTES del payload (el checker solo
                    // acepta literales — el buffer es de tamaño exacto).
                    Ins::LeerCsv { rows, cols, .. } => {
                        Ok((format!("{}", rows), format!("{}", cols)))
                    }
                    Ins::Call { func, args, generics, .. } => {
                        let callee = m
                            .find(func)
                            .ok_or_else(|| format!("dims de llamada: {} ausente", func))?;
                        let mut binds: BTreeMap<String, String> = BTreeMap::new();
                        for (gi, g) in callee.generic_names.iter().enumerate() {
                            if let Some(v) = generics.get(gi) {
                                binds.insert(g.clone(), format!("{}", v));
                                continue;
                            }
                            let ds = callee
                                .dim_sources
                                .iter()
                                .find(|d| &d.name == g)
                                .ok_or_else(|| format!("dim {} sin fuente en la llamada", g))?;
                            binds.insert(
                                g.clone(),
                                format!(
                                    "v{}.{}",
                                    args[ds.param as usize],
                                    if ds.side == Side::Rows { "rows" } else { "cols" }
                                ),
                            );
                        }
                        let rows = callee
                            .ret_rows
                            .as_ref()
                            .ok_or_else(|| "llamada matricial sin dims declaradas".to_string())?;
                        let cols = callee
                            .ret_cols
                            .as_ref()
                            .ok_or_else(|| "llamada matricial sin dims declaradas".to_string())?;
                        Ok((dimexpr_c(rows, &binds)?, dimexpr_c(cols, &binds)?))
                    }
                    Ins::CopyMat { src, .. } => Ok((format!("v{}.rows", src), format!("v{}.cols", src))),
                    Ins::Checked { src, .. } if f.kind_of(*src) == Kind::Mat => {
                        Ok((format!("v{}.rows", src), format!("v{}.cols", src)))
                    }
                    Ins::Propagate { src, .. } => mat_dims_expr(m, f, *src),
                    _ => Err(format!("temporal matriz v{} con dims desconocidas", t)),
                };
            }
        }
        // M16: las φ viven aparte (b.phis), no como Ins — dims de la primera
        // entrada que las resuelva (guarda anti-ciclo: la arista del bucle se
        // refiere a la propia φ).
        for phi in &b.phis {
            if phi.dst == t {
                for (_, v) in &phi.inputs {
                    if seen.contains(v) {
                        continue;
                    }
                    seen.push(*v);
                    if let Ok(d) = mat_dims_inner(m, f, *v, seen) {
                        return Ok(d);
                    }
                }
                return Err(format!("temporal matriz v{}: φ sin entrada con dims conocidas", t));
            }
        }
    }
    Err(format!("temporal matriz v{} sin instrucción definitoria", t))
}

/// M16: dims del PAYLOAD matricial de un registro `Result` (Kind::Res):
/// `Checked` sobre matriz (payload = el registro fuente) o llamada a
/// función `ResMat` (dims del retorno del callee). None = Result escalar.
fn res_payload_dims(m: &IrModule, f: &IrFn, t: u32) -> Option<(String, String)> {
    for b in &f.blocks {
        for ins in &b.ins {
            if ins.dst() == Some(t) {
                return match ins {
                    Ins::Checked { src, .. } if f.kind_of(*src) == Kind::Mat => {
                        Some((format!("v{}.rows", src), format!("v{}.cols", src)))
                    }
                    Ins::Call { func, .. } => {
                        let callee = m.find(func)?;
                        if callee.ret != RetKind::ResMat {
                            return None;
                        }
                        mat_dims_expr(m, f, t).ok()
                    }
                    _ => None,
                };
            }
        }
    }
    None
}

fn mat_c(_f: &IrFn, t: u32) -> String {
    format!("&v{}", t)
}

/// Escapa un texto para un literal C `"…"` (M12, O-5).
/// Nombre C de la función matemática Approx (M14) — `ln` es `log` en C.
fn c_math_name(which: u8) -> &'static str {
    match which {
        0 => "sqrt",
        1 => "exp",
        2 => "log",
        3 => "sin",
        4 => "cos",
        5 => "fabs",
        6 => "tan",
        7 => "asin",
        8 => "acos",
        9 => "atan2",
        10 => "pow",
        _ => "hypot",
    }
}

fn c_escape(s: &str) -> String {

    let mut out = String::new();
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out
}

fn emit_ins(m: &IrModule, f: &IrFn, ins: &Ins) -> R<String> {
    let t = |x: u32| format!("v{}", x);
    match ins {
        Ins::Const { dst, m: mm, .. } => Ok(format!("{} = {};", t(*dst), lit(*mm))),
        Ins::IntConst { dst, v } => Ok(format!("{} = (int64_t){};", t(*dst), v)),
        Ins::StrLit { dst, text } => Ok(format!("{} = \"{}\";", t(*dst), c_escape(text))),
        // M50: el texto exacto se mide — cada builtin es UNA línea espejo
        // del intérprete (sin NUL ⇒ strlen/strcmp son EXACTOS).
        Ins::CharLit { dst, byte } => Ok(format!("{} = (unsigned char){};", t(*dst), byte)),
        Ins::Largo { dst, src } => Ok(format!("{} = (aba_i128)strlen({});", t(*dst), t(*src))),
        Ins::ByteAt { dst, src, idx } => Ok(format!(
            "if (({i}) < 1 || ({i}) > (aba_i128)strlen({s})) aba_abort(\"E0403: byte(…): índice fuera de 1..largo\"); {d} = (unsigned char)({s})[(size_t)(({i}) - 1)];",
            d = t(*dst), s = t(*src), i = t(*idx)
        )),
        Ins::CharOf { dst, src } => Ok(format!(
            "if (({s}) < 0 || ({s}) > 255) aba_abort(\"E0903: char(…): el byte es 0..255\"); {d} = (unsigned char)({s});",
            d = t(*dst), s = t(*src)
        )),
        Ins::Codigo { dst, src } => Ok(format!("{} = (aba_i128)({});", t(*dst), t(*src))),
        Ins::BoolConst { dst, v } => Ok(format!("{} = {};", t(*dst), if *v { 1 } else { 0 })),
        Ins::IvNew { dst, lo, hi, s } => Ok(format!(
            "v{dst} = aba_ivmk(aba_align(v{lo}, {0}, {s}), aba_align(v{hi}, {1}, {s}), {s}); if (v{dst}.lo > v{dst}.hi) aba_abort(\"E0803: intervalo imposible (lo > hi)\");",
            f.scale_of(*lo),
            f.scale_of(*hi)
        )),
        Ins::IvBin { dst, op, lhs, rhs } => {
            let name = match op {
                IvOp::Add => "add",
                IvOp::Sub => "sub",
                IvOp::Mul => "mul",
            };
            Ok(format!("v{dst} = aba_iv{name}(v{lhs}, v{rhs});"))
        }
        Ins::IvNeg { dst, src } => Ok(format!("v{dst} = aba_ivneg(v{src});")),
        Ins::IvDiv { dst, lhs, rhs, f } => Ok(format!("v{dst} = aba_ivdiv(v{lhs}, v{rhs}, {f});")),
        Ins::IvProj { dst, src, hi_bound } => Ok(format!(
            "v{dst} = v{src}.{bnd};",
            bnd = if *hi_bound { "hi" } else { "lo" }
        )),
        Ins::IvWidth { dst, src } => Ok(format!("v{dst} = aba_ivwidth(v{src});")),
        Ins::IvIn { dst, lhs, rhs } => {
            if f.kind_of(*lhs) == Kind::Iv {
                Ok(format!("v{dst} = aba_ivin(v{lhs}, v{rhs});"))
            } else {
                Ok(format!(
                    "v{dst} = aba_ivin_dec(v{lhs}, {0}, v{rhs});",
                    f.scale_of(*lhs)
                ))
            }
        }
        Ins::Add { dst, lhs, rhs } => {
            if f.kind_of(*lhs) == Kind::MatF64 {
                Ok(format!("aba_matadd_f(b{}, {}, {});", dst, mat_c(f, *lhs), mat_c(f, *rhs)))
            } else if f.kind_of(*lhs) == Kind::Mat {
                let sm = f.scale_of(*dst);
                Ok(format!(
                    "aba_matadd(b{}, {}, {}, {}, {}, {});",
                    dst,
                    mat_c(f, *lhs),
                    mat_c(f, *rhs),
                    f.scale_of(*lhs),
                    f.scale_of(*rhs),
                    sm
                ))
            } else if f.kind_of(*lhs) == Kind::Int {
                Ok(format!("{} = {} + {};", t(*dst), t(*lhs), t(*rhs)))
            } else if f.kind_of(*lhs) == Kind::F64 || f.kind_of(*lhs) == Kind::F32 {
                Ok(format!("{} = {} + {};", t(*dst), t(*lhs), t(*rhs)))
            } else {
                let sm = f.scale_of(*dst).max(f.scale_of(*lhs)).max(f.scale_of(*rhs));
                Ok(format!(
                    "{} = aba_align({}, {}, {}) + aba_align({}, {}, {});",
                    t(*dst), t(*lhs), f.scale_of(*lhs), sm, t(*rhs), f.scale_of(*rhs), sm
                ))
            }
        }
        Ins::Sub { dst, lhs, rhs } => {
            if f.kind_of(*lhs) == Kind::MatF64 {
                Ok(format!("aba_matsub_f(b{}, {}, {});", dst, mat_c(f, *lhs), mat_c(f, *rhs)))
            } else if f.kind_of(*lhs) == Kind::Mat {
                let sm = f.scale_of(*dst);
                Ok(format!(
                    "aba_matsub(b{}, {}, {}, {}, {}, {});",
                    dst,
                    mat_c(f, *lhs),
                    mat_c(f, *rhs),
                    f.scale_of(*lhs),
                    f.scale_of(*rhs),
                    sm
                ))
            } else if f.kind_of(*lhs) == Kind::Int || f.kind_of(*lhs) == Kind::F64 || f.kind_of(*lhs) == Kind::F32 {
                Ok(format!("{} = {} - {};", t(*dst), t(*lhs), t(*rhs)))
            } else {
                let sm = f.scale_of(*dst).max(f.scale_of(*lhs)).max(f.scale_of(*rhs));
                Ok(format!(
                    "{} = aba_align({}, {}, {}) - aba_align({}, {}, {});",
                    t(*dst), t(*lhs), f.scale_of(*lhs), sm, t(*rhs), f.scale_of(*rhs), sm
                ))
            }
        }
        Ins::Mul { dst, lhs, rhs } => {
            if f.kind_of(*lhs) == Kind::MatF64 {
                Ok(format!("aba_matmul_f(b{}, {}, {});", dst, mat_c(f, *lhs), mat_c(f, *rhs)))
            } else if f.kind_of(*lhs) == Kind::Mat {
                Ok(format!("aba_matmul(b{}, {}, {});", dst, mat_c(f, *lhs), mat_c(f, *rhs)))
            } else {
                Ok(format!("{} = {} * {};", t(*dst), t(*lhs), t(*rhs)))
            }
        }
        Ins::Hadamard { dst, lhs, rhs } => {
            if f.kind_of(*lhs) == Kind::MatF64 {
                Ok(format!("aba_hadamard_f(b{}, {}, {});", dst, mat_c(f, *lhs), mat_c(f, *rhs)))
            } else {
                Ok(format!("aba_hadamard(b{}, {}, {});", dst, mat_c(f, *lhs), mat_c(f, *rhs)))
            }
        }
        Ins::Neg { dst, src } => Ok(format!("{} = -{};", t(*dst), t(*src))),
        Ins::Pow { dst, base, exp } => Ok(format!("{} = aba_pow({}, {});", t(*dst), t(*base), exp)),
        Ins::DivMode { dst, lhs, rhs, f: fout, mode } => {
            // M16: si el resultado alimenta DIRECTAMENTE a un `checked`, la
            // emisión del Checked ya computa la división con el divisor
            // guardado (err 601 en vez de abort) — no emitir el div pelado.
            let consumido = f.blocks.iter().any(|b| {
                b.ins.iter().any(|ci| {
                    matches!(ci, Ins::Checked { src, .. } if *src == *dst)
                })
            });
            if consumido {
                return Ok(String::new());
            }
            // espejo de kernel::div_to: num = a·10^(F+sy−sa), den = y
            if f.kind_of(*lhs) == Kind::Mat {
                Ok(format!(
                    "aba_mat_div(b{}, {}, {}, {}, {}, {}, {});",
                    dst,
                    mat_c(f, *lhs),
                    t(*rhs),
                    f.scale_of(*lhs),
                    f.scale_of(*rhs),
                    fout,
                    c_mode(*mode)
                ))
            } else {
                let e = *fout as i64 + f.scale_of(*rhs) as i64 - f.scale_of(*lhs) as i64;
                let (num, den) = if e >= 0 {
                    (
                        format!("aba_align({}, {}, {})", t(*lhs), f.scale_of(*lhs), *fout as i64 + f.scale_of(*rhs) as i64),
                        t(*rhs),
                    )
                } else {
                    (
                        t(*lhs),
                        format!("aba_align({}, {}, {})", t(*rhs), f.scale_of(*rhs), f.scale_of(*lhs) as i64 - *fout as i64),
                    )
                };
                Ok(format!("{} = aba_divround({}, {}, {});", t(*dst), num, den, c_mode(*mode)))
            }
        }
        Ins::Mod { dst, lhs, rhs } => {
            let sa = f.scale_of(*lhs);
            let sb = f.scale_of(*rhs);
            let sm = sa.max(sb);
            let xa = if sa == sm { t(*lhs) } else { format!("aba_align({}, {}, {})", t(*lhs), sa, sm) };
            let yb = if sb == sm { t(*rhs) } else { format!("aba_align({}, {}, {})", t(*rhs), sb, sm) };
            Ok(format!("{} = aba_imod({}, {});", t(*dst), xa, yb))
        }
        Ins::SqrtMode { dst, src, f: fout, mode } => {
            // M17: raíz exacta correctamente redondeada (escalar o elemento
            // a elemento). La precondición x ≥ 0 la demostró el checker.
            let sa = f.scale_of(*src);
            if f.kind_of(*src) == Kind::Mat {
                Ok(format!("aba_mat_sqrt(b{}, {}, {}, {}, {});", dst, mat_c(f, *src), sa, fout, c_mode(*mode)))
            } else {
                Ok(format!("{} = aba_sqrt_round({}, {}, {}, {});", t(*dst), t(*src), sa, fout, c_mode(*mode)))
            }
        }
        Ins::NrootMode { dst, src, n, f: fout, mode } => {
            // M19: raíz N-ésima exacta (escalar o elemento a elemento).
            // x ≥ 0 y nF ≥ escala(x) las demostró el checker.
            let sa = f.scale_of(*src);
            if f.kind_of(*src) == Kind::Mat {
                Ok(format!("aba_mat_nroot(b{}, {}, {}, {}, {}, {});", dst, mat_c(f, *src), n, sa, fout, c_mode(*mode)))
            } else {
                Ok(format!("{} = aba_nroot_round({}, {}, {}, {}, {});", t(*dst), t(*src), n, sa, fout, c_mode(*mode)))
            }
        }
        Ins::RoundMode { dst, src, f: fout, mode } => {
            let sa = f.scale_of(*src);
            if f.kind_of(*src) == Kind::Mat {
                Ok(format!("aba_mat_round(b{}, {}, {}, {}, {});", dst, mat_c(f, *src), sa, fout, c_mode(*mode)))
            } else if *fout > sa {
                Ok(format!("{} = aba_align({}, {}, {});", t(*dst), t(*src), sa, fout))
            } else if *fout == sa {
                Ok(format!("{} = {};", t(*dst), t(*src)))
            } else {
                Ok(format!(
                    "{} = aba_divround({}, aba_p10({}), {});",
                    t(*dst),
                    t(*src),
                    sa - fout,
                    c_mode(*mode)
                ))
            }
        }
        Ins::Widen { dst, src, to } => Ok(format!(
            "{} = aba_align({}, {}, {});",
            t(*dst),
            t(*src),
            f.scale_of(*src),
            to
        )),
        Ins::Abs { dst, src } => {
            if f.kind_of(*src) == Kind::Mat {
                Ok(format!("aba_mat_abs(b{}, {});", dst, mat_c(f, *src)))
            } else {
                Ok(format!("{} = aba_abs({});", t(*dst), t(*src)))
            }
        }
        Ins::Cmp { dst, op, lhs, rhs } => {
            if f.kind_of(*lhs) == Kind::Char {
                // M50: el byte se compara por su código (unsigned char → int).
                Ok(format!("{} = ((int){} {} (int){});", t(*dst), t(*lhs), c_op(*op), t(*rhs)))
            } else if f.kind_of(*lhs) == Kind::Str {
                // M50: byte-lexicográfico — strcmp espejo (sin NUL ⇒ mismo
                // orden que la comparación de bytes del intérprete).
                Ok(format!("{} = (strcmp({}, {}) {} 0);", t(*dst), t(*lhs), t(*rhs), c_op(*op)))
            } else if f.kind_of(*lhs) == Kind::Bool || f.kind_of(*lhs) == Kind::F64 || f.kind_of(*lhs) == Kind::F32 {
                Ok(format!("{} = ({} {} {});", t(*dst), t(*lhs), c_op(*op), t(*rhs)))
            } else {
                let sm = f.scale_of(*lhs).max(f.scale_of(*rhs));
                Ok(format!(
                    "{} = (aba_align({}, {}, {}) {} aba_align({}, {}, {}));",
                    t(*dst), t(*lhs), f.scale_of(*lhs), sm, c_op(*op), t(*rhs), f.scale_of(*rhs), sm
                ))
            }
        }
        Ins::Checked { dst, src, lo, hi, s_t } => {
            // M16: checked sobre una DIVISIÓN — el divisor-cero se convierte
            // en Err(E0601) (singular → Err) en lugar de abortar.
            for bb in &f.blocks {
                for di in &bb.ins {
                    if let Ins::DivMode { dst: dd, lhs, rhs, f: df, mode } = di {
                        if *dd == *src && f.kind_of(*lhs) != Kind::Mat {
                            let sa = f.scale_of(*lhs);
                            let sb = f.scale_of(*rhs);
                            let e = *df as i64 + sb as i64 - sa as i64;
                            let (num, den) = if e >= 0 {
                                (
                                    format!("aba_align({}, {}, {})", t(*lhs), sa, *df as i64 + sb as i64),
                                    t(*rhs),
                                )
                            } else {
                                (
                                    t(*lhs),
                                    format!("aba_align({}, {}, {})", t(*rhs), sb, sa as i64 - *df as i64),
                                )
                            };
                            return Ok(format!(
                                "if ({den} == 0) {{ {d}.ok = 0; {d}.err = 601; }} else {{ aba_i128 _q = aba_divround({num}, {den}, {m}); {d}.ok = (_q >= {lo} && _q <= {hi}); {d}.err = {d}.ok ? 0 : 501; {d}.m = _q; }}",
                                den = den, d = t(*dst), num = num, m = c_mode(*mode), lo = lit(*lo), hi = lit(*hi),
                            ));
                        }
                    }
                }
            }
            // M16: checked sobre 'div de MATRIZ — divisor guardado (err 601
            // en vez de abort) y cálculo directo al buffer del Result.
            for bb in &f.blocks {
                for di in &bb.ins {
                    if let Ins::DivMode { dst: dd, lhs, rhs, f: df, mode } = di {
                        if *dd == *src && f.kind_of(*lhs) == Kind::Mat {
                            let cnt = format!("v{}.rows * v{}.cols", lhs, lhs);
                            let align = if *df == *s_t {
                                String::new()
                            } else {
                                format!(
                                    "for (int64_t _ci = 0; _ci < {cnt}; _ci++) {{ b{d}[_ci] = aba_align(b{d}[_ci], {df}, {st}); }}",
                                    cnt = cnt, d = dst, df = df, st = s_t,
                                )
                            };
                            return Ok(format!(
                                "if ({y} == 0) {{ {d}.ok = 0; {d}.err = 601; }} else {{ aba_mat_div(b{d}, {a}, {y}, {sa}, {sb}, {ff}, {m}); {align} v{d}.ok = 1; v{d}.err = 0; for (int64_t _ci = 0; _ci < {cnt}; _ci++) {{ if (!(b{d}[_ci] >= {lo} && b{d}[_ci] <= {hi})) {{ v{d}.ok = 0; v{d}.err = 501; break; }} }} }}",
                                y = t(*rhs), d = t(*dst), a = mat_c(f, *lhs), sa = f.scale_of(*lhs),
                                sb = f.scale_of(*rhs), ff = df, m = c_mode(*mode), align = align,
                                lo = lit(*lo), hi = lit(*hi),
                            ));
                        }
                    }
                }
            }
            if f.kind_of(*src) == Kind::Mat {
                // M16: checked sobre matriz — copia el payload al buffer del
                // Result, alinea si hace falta y verifica celda a celda.
                let sa = f.scale_of(*src);
                let align = if sa == *s_t {
                    String::new()
                } else {
                    format!(
                        "for (int64_t _ci = 0; _ci < v{s_}.rows * v{s_}.cols; _ci++) {{ b{d}[_ci] = aba_align(b{d}[_ci], {sa}, {st}); }}",
                        s_ = src, d = dst, sa = sa, st = s_t,
                    )
                };
                return Ok(format!(
                    "aba_copy_mat(b{d}, &v{s_}); {align} v{d}.ok = 1; v{d}.err = 0; for (int64_t _ci = 0; _ci < v{s_}.rows * v{s_}.cols; _ci++) {{ if (!(b{d}[_ci] >= {lo} && b{d}[_ci] <= {hi})) {{ v{d}.ok = 0; v{d}.err = 501; break; }} }}",
                    d = dst, s_ = src, align = align, lo = lit(*lo), hi = lit(*hi),
                ));
            }
            let sa = f.scale_of(*src);
            if sa > *s_t {
                return Err(format!("checked con escala {} > destino {}: orden normativo violado", sa, s_t));
            }
            let aligned = if sa == *s_t { t(*src) } else { format!("aba_align({}, {}, {})", t(*src), sa, s_t) };
            Ok(format!(
                "{d}.ok = ({a} >= {lo} && {a} <= {hi}); {d}.err = {d}.ok ? 0 : 501; {d}.m = {a};",
                d = t(*dst),
                a = aligned,
                lo = lit(*lo),
                hi = lit(*hi),
            ))
        }
        Ins::Saturate { dst, src, lo, hi, s_t } => {
            let sa = f.scale_of(*src);
            let aligned = if sa == *s_t { t(*src) } else { format!("aba_align({}, {}, {})", t(*src), sa, s_t) };
            Ok(format!(
                "{d} = {a}; if ({d} > {hi}) {d} = {hi}; if ({d} < {lo}) {d} = {lo};",
                d = t(*dst),
                a = aligned,
                lo = lit(*lo),
                hi = lit(*hi),
            ))
        }
        Ins::CopyMat { dst, src } => Ok(format!("aba_copy_mat(b{}, &v{});", dst, src)),
        Ins::Propagate { dst, src } => {
            if res_payload_dims(m, f, *src).is_some() {
                let (r, c) = mat_dims_expr(m, f, *dst)?;
                Ok(format!(
                    "if (!v{src}.ok) {{ aba_res _r; _r.ok = 0; _r.err = v{src}.err; _r.m = 0; return _r; }}\naba_copy_buf(b{dst}, b{src}, ({r}) * ({c}));",
                    src = src,
                    dst = dst,
                    r = r,
                    c = c,
                ))
            } else {
                Ok(format!(
                    "if (!v{src}.ok) {{ aba_res _r; _r.ok = 0; _r.err = v{src}.err; _r.m = 0; return _r; }}\nv{dst} = v{src}.m;",
                    src = src,
                    dst = dst,
                ))
            }
        }
        Ins::MatLit { dst, elems, .. } => {
            let mut lines = String::new();
            for (i, e) in elems.iter().enumerate() {
                let _ = writeln!(lines, "b{}[{}] = {};", dst, i, t(*e));
            }
            Ok(lines.trim_end().to_string())
        }
        Ins::Transpose { dst, src } => {
            if f.kind_of(*src) == Kind::MatF64 {
                Ok(format!("aba_transpose_f(b{}, {});", dst, mat_c(f, *src)))
            } else {
                Ok(format!("aba_transpose(b{}, {});", dst, mat_c(f, *src)))
            }
        }
        Ins::Sum { dst, src } => {
            if f.kind_of(*src) == Kind::MatF64 {
                Ok(format!("{} = aba_matsum_f({});", t(*dst), mat_c(f, *src)))
            } else {
                Ok(format!("{} = aba_matsum({});", t(*dst), mat_c(f, *src)))
            }
        }
        Ins::LeerCsv { dst, path, rows, cols, digits, scale } => Ok(format!(
            "if (aba_leer_csv(\"{}\", {}, {}, {}, {}, b{})) aba_abort(\"E0802: datos externos incompatibles\");",
            c_escape(path), rows, cols, digits, scale, dst
        )),
        Ins::SumAxis { dst, src, axis } => {
            if f.kind_of(*src) == Kind::MatF64 {
                Ok(format!("aba_matsumaxis_f(b{}, {}, {});", dst, mat_c(f, *src), axis))
            } else {
                Ok(format!("aba_matsumaxis(b{}, {}, {});", dst, mat_c(f, *src), axis))
            }
        }
        Ins::MathFn { dst, src, which } => {
            let nm = if f.kind_of(*src) == Kind::F32 {
                format!("{}f", c_math_name(*which))
            } else {
                c_math_name(*which).to_string()
            };
            Ok(format!("{} = {}({});", t(*dst), nm, t(*src)))
        }
        Ins::MathFn2 { dst, a, b, which } => {
            // F32 solo si AMBOS argumentos son F32 (espejo del ancho de la
            // bajada); en la mezcla, las versiones double de libm con la
            // conversión implícita float→double de C.
            let ambos_f32 = f.kind_of(*a) == Kind::F32 && f.kind_of(*b) == Kind::F32;
            let nm = if ambos_f32 {
                format!("{}f", c_math_name(*which))
            } else {
                c_math_name(*which).to_string()
            };
            Ok(format!("{} = {}({}, {});", t(*dst), nm, t(*a), t(*b)))
        }
        Ins::SetIndex { src, row, col, val } => Ok(format!(
            "if (v{r} < 1 || v{r} > v{s}.rows || v{c} < 1 || v{c} > v{s}.cols) aba_abort(\"índice fuera de rango\");\n((aba_i128 *)v{s}.d)[(v{r} - 1) * v{s}.cols + (v{c} - 1)] = {x};",
            r = row, c = col, s = src, x = t(*val)
        )),
        Ins::Index { dst, src, row, col } => Ok(format!(
            "if (v{r} < 1 || v{r} > v{s}.rows || v{c} < 1 || v{c} > v{s}.cols) aba_abort(\"índice fuera de rango\");\n{d} = v{s}.d[(v{r} - 1) * v{s}.cols + (v{c} - 1)];",
            r = row, c = col, s = src, d = t(*dst),
        )),
        Ins::FLit { dst, bits, width } => {
            let v = if *width == 32 { f32::from_bits(*bits as u32) as f64 } else { f64::from_bits(*bits) };
            let cv = format!("{:e}", v);
            if *width == 32 {
                Ok(format!("{} = (float)({});", t(*dst), cv))
            } else {
                Ok(format!("{} = (double)({});", t(*dst), cv))
            }
        }
        Ins::ToF { dst, src, width } => {
            // En C el exacto es (aba_i128 m, escala estática del temporal).
            let cast = if *width == 32 { "(float)" } else { "" };
            Ok(format!("{} = {}aba_dec_to_double({}, {});", t(*dst), cast, t(*src), f.scale_of(*src)))
        }
        Ins::ToExact { dst, src, p, f: ff } => Ok(format!("{} = aba_exact_checked({}, {}, {});", t(*dst), t(*src), p, ff)),
        Ins::ToInt { dst, src } => {
            // M17: Dec escala-0 → int64 (coordenada de índice demostrada).
            Ok(format!("{} = (int64_t){};", t(*dst), t(*src)))
        }
        Ins::Assert { cond } => Ok(format!(
            "if (!v{}) aba_abort(\"assume: obligación incumplida en runtime\");",
            cond
        )),
        Ins::Print { args } => {
            // M44: render EXACTO espejo del intérprete, por kind del temporal.
            let mut parts: Vec<String> = Vec::new();
            for a in args {
                parts.push(match f.kind_of(*a) {
                    Kind::Str => format!("fputs({}, stdout);", t(*a)),
                    Kind::Bool => format!("aba_print_bool({});", t(*a)),
                    Kind::Char => format!("aba_print_char({});", t(*a)),
                    Kind::Int => format!("aba_print_i128((aba_i128){});", t(*a)),
                    Kind::Dec => format!("aba_print_dec({}, {});", t(*a), f.scale_of(*a)),
                    Kind::Mat => format!(
                        "aba_print_mat({0}.rows, {0}.cols, {0}.d, {1});",
                        t(*a),
                        f.scale_of(*a)
                    ),
                    Kind::Res => format!("aba_print_res(&{}, {});", t(*a), f.scale_of(*a)),
                    Kind::Iv => format!("aba_print_iv({});", t(*a)),
                    Kind::F64 | Kind::F32 | Kind::MatF64 => {
                        return Err(
                            "print de flotante: el checker debió rechazarlo (E9990)".to_string()
                        )
                    }
                });
            }
            parts.push("putchar('\\n');".to_string());
            Ok(parts.join(" "))
        }
        Ins::Texto { dst, args } => {
            // M48: composición de texto EXACTA — el MISMO render de print
            // por kind del temporal, anexado al buffer aba_txt_* (espejo
            // del intérprete byte a byte).
            let mut parts: Vec<String> = vec!["aba_txt_reset();".to_string()];
            for a in args {
                parts.push(match f.kind_of(*a) {
                    Kind::Str => format!("aba_txt_str({});", t(*a)),
                    Kind::Bool => format!("aba_txt_bool({});", t(*a)),
                    Kind::Char => format!("aba_txt_putc((char)({}));", t(*a)),
                    Kind::Int => format!("aba_txt_int({});", t(*a)),
                    Kind::Dec => format!("aba_txt_dec({}, {});", t(*a), f.scale_of(*a)),
                    Kind::Mat => format!("aba_txt_mat({}, {});", t(*a), f.scale_of(*a)),
                    Kind::Res => format!("aba_txt_res(&{}, {});", t(*a), f.scale_of(*a)),
                    Kind::Iv => format!("aba_txt_iv({});", t(*a)),
                    Kind::F64 | Kind::F32 | Kind::MatF64 => {
                        return Err(
                            "texto de flotante: el checker debió rechazarlo (E9990)".to_string()
                        )
                    }
                });
            }
            parts.push(format!("{} = aba_txt_take();", t(*dst)));
            Ok(parts.join(" "))
        }
        Ins::FDiv { dst, lhs, rhs } => Ok(format!("{} = {} / {};", t(*dst), t(*lhs), t(*rhs))),
        Ins::DimParam { dst, name } => Ok(format!("{} = {};", t(*dst), dim_param(name))),
        Ins::RowsOf { dst, src } => Ok(format!("{} = {}.rows;", t(*dst), t(*src))),
        Ins::ColsOf { dst, src } => Ok(format!("{} = {}.cols;", t(*dst), t(*src))),
        Ins::FuenteVal { dst, src } => Ok(format!("{} = {};", t(*dst), t(*src))),
        Ins::Call { dst, func, args, generics } => {
            let callee = m
                .find(func)
                .ok_or_else(|| format!("llamada a función ausente en el IR: {}", func))?;
            // Args de dims del callee: de sus dim_sources o genéricos explícitos.
            let mut dim_args: Vec<String> = Vec::new();
            for (gi, g) in callee.generic_names.iter().enumerate() {
                if let Some(v) = generics.get(gi) {
                    dim_args.push(format!("(int64_t){}", v));
                    continue;
                }
                let ds = callee
                    .dim_sources
                    .iter()
                    .find(|d| &d.name == g)
                    .ok_or_else(|| format!("dim {} del callee sin fuente en la llamada", g))?;
                let a = t(args[ds.param as usize]);
                dim_args.push(format!("{}.{}", a, if ds.side == Side::Rows { "rows" } else { "cols" }));
            }
            let mut all_args = dim_args;
            for a in args {
                all_args.push(t(*a));
            }
            let call = format!("{}({})", c_name(m, callee), all_args.join(", "));
            match callee.ret {
                RetKind::Mat => {
                    let d = dst.ok_or_else(|| "llamada matricial sin destino".to_string())?;
                    // el buffer va como ÚLTIMO argumento (como ResMat) —
                    // con 0 args del callee la llamada es `fn(b{d})` SIN
                    // coma (gcc lo cazó por simstat/uniformes16, M32)
                    all_args.push(format!("b{}", d));
                    Ok(format!("{}({});", c_name(m, callee), all_args.join(", ")))
                }
                RetKind::ResMat => {
                    // M16: el canal Err vuelve en aba_res; la matriz por el
                    // buffer `out` (último argumento, como RetKind::Mat).
                    let d = dst.ok_or_else(|| "llamada ResMat sin destino".to_string())?;
                    all_args.push(format!("b{}", d));
                    Ok(format!("{} = {}({});", t(d), c_name(m, callee), all_args.join(", ")))
                }
                _ => {
                    let d = dst.ok_or_else(|| "llamada sin destino".to_string())?;
                    Ok(format!("{} = {};", t(d), call))
                }
            }
        }
    }
}

// ─── frontera FFI: wrappers ABI C públicos (one check at the border) ───────

fn abi_name(m: &IrModule, f: &IrFn) -> String {
    format!("abada_{}_{}", san(&m.module), san(&f.name))
}

/// Prototipo ABI: los genéricos se derivan de los datos (o llega `n_<g>` si
/// nadie los liga); cada matriz se aplana a (datos, filas, cols); la escala
/// de cada argumento está fijada por el tipo y se documenta en el header.
fn abi_params(m: &IrModule, f: &IrFn) -> R<Vec<(String, String)>> {
    let mut ps: Vec<(String, String)> = Vec::new();
    for g in &f.generic_names {
        let bound = f.dim_sources.iter().any(|d| &d.name == g);
        if !bound {
            ps.push((format!("n_{}", san(g)), "int64_t".to_string()));
        }
    }
    let _ = m;
    for (pn, shape) in &f.params {
        match shape {
            super::Shape::Mat => {
                ps.push((san(pn), "const aba_i128 *".to_string()));
                ps.push((format!("{}_rows", san(pn)), "int64_t".to_string()));
                ps.push((format!("{}_cols", san(pn)), "int64_t".to_string()));
            }
            super::Shape::MatF64 => {
                ps.push((san(pn), "const double *".to_string()));
                ps.push((format!("{}_rows", san(pn)), "int64_t".to_string()));
                ps.push((format!("{}_cols", san(pn)), "int64_t".to_string()));
            }
            super::Shape::F64 => ps.push((san(pn), "double".to_string())),
            super::Shape::F32 => ps.push((san(pn), "float".to_string())),
            super::Shape::Iv => ps.push((san(pn), "aba_iv".to_string())),
            super::Shape::Str => ps.push((san(pn), "const char *".to_string())),
            super::Shape::Char => ps.push((san(pn), "unsigned char".to_string())),
            _ => ps.push((san(pn), "aba_i128".to_string())),
        }
    }
    if f.ret == RetKind::Mat || f.ret == RetKind::ResMat {
        // M16: ResMat también recibe el buffer del payload por `out`; el canal
        // Err viaja en el retorno aba_res.
        ps.push(("out".to_string(), "aba_i128 *".to_string()));
    }
    Ok(ps)
}

fn abi_ret_ty(f: &IrFn) -> &'static str {
    match f.ret {
        RetKind::ScalarDec => "aba_i128",
        RetKind::ScalarBool => "int",
        RetKind::ResScalar => "aba_res",
        RetKind::ResMat => "aba_res",
        RetKind::Mat => "void",
        RetKind::ScalarF64 => "double",
        RetKind::ScalarF32 => "float",
        RetKind::ScalarStr => "const char *",
        RetKind::ScalarChar => "unsigned char",
        RetKind::ScalarIv => "aba_iv",
    }
}

fn emit_abi_def(m: &IrModule, f: &IrFn) -> R<String> {
    let mut s = String::new();
    let ps = abi_params(m, f)?;
    let sig = ps
        .iter()
        .map(|(n, t)| format!("{} {}", t, n))
        .collect::<Vec<_>>()
        .join(", ");
    let _ = writeln!(s, "{} {}({}) {{", abi_ret_ty(f), abi_name(m, f), sig);

    // 1. Deriva las dims genéricas de los datos y aplica las guardas.
    for g in &f.generic_names {
        let srcs: Vec<String> = f
            .dim_sources
            .iter()
            .filter(|d| &d.name == g)
            .map(|d| {
                let p = san(&f.params[d.param as usize].0);
                format!("{}_{}", p, if d.side == Side::Rows { "rows" } else { "cols" })
            })
            .collect();
        let var = format!("g_{}", san(g));
        if srcs.is_empty() {
            let _ = writeln!(s, "    int64_t {} = n_{};", var, san(g));
        } else {
            let _ = writeln!(s, "    int64_t {} = {};", var, srcs[0]);
            let conds: Vec<String> = srcs[1..].iter().map(|e| format!("{} == {}", var, e)).collect();
            if !conds.is_empty() {
                let _ = writeln!(
                    s,
                    "    if (!({})) aba_abort(\"frontera: la dim {} está ligada a valores distintos en los argumentos\");",
                    conds.join(" && "),
                    g
                );
            }
        }
        if let Some((_, Some((lo, hi)))) = f.generic_bounds.iter().find(|(n, _)| n == g) {
            let _ = writeln!(
                s,
                "    if (!({v} >= {lo} && {v} <= {hi})) aba_abort(\"frontera: la dim {g} sale de la cota declarada {lo}..{hi}\");",
                v = var,
                lo = lo,
                hi = hi,
                g = g
            );
        }
    }

    // 2. Vistas aba_mat de los argumentos y llamada interna.
    for (pn, shape) in &f.params {
        match shape {
            super::Shape::Mat => {
                let _ = writeln!(
                    s,
                    "    aba_mat a_{} = {{ {}_rows, {}_cols, {}_rows > 0 ? {} : (const aba_i128 *)0 }};",
                    san(pn), san(pn), san(pn), san(pn), san(pn)
                );
            }
            super::Shape::MatF64 => {
                let _ = writeln!(
                    s,
                    "    aba_fmat a_{} = {{ {}_rows, {}_cols, {}_rows > 0 ? {} : (const double *)0 }};",
                    san(pn), san(pn), san(pn), san(pn), san(pn)
                );
            }
            _ => {}
        }
    }
    let mut call_args: Vec<String> = Vec::new();
    for g in &f.generic_names {
        let bound = f.dim_sources.iter().any(|d| &d.name == g);
        if !bound {
            call_args.push(format!("n_{}", san(g)));
        } else {
            call_args.push(format!("g_{}", san(g)));
        }
    }
    for (pn, shape) in &f.params {
        call_args.push(match shape {
            super::Shape::Mat | super::Shape::MatF64 => format!("a_{}", san(pn)),
            _ => san(pn),
        });
    }
    if f.ret == RetKind::Mat || f.ret == RetKind::ResMat {
        // M16: ResMat también entrega la matriz por `out` (el canal Err por
        // el retorno aba_res).
        call_args.push("out".to_string());
        if f.ret == RetKind::Mat {
            let _ = writeln!(s, "    {}({});", c_name(m, f), call_args.join(", "));
        } else {
            let _ = writeln!(s, "    return {}({});", c_name(m, f), call_args.join(", "));
        }
    } else {
        let _ = writeln!(s, "    return {}({});", c_name(m, f), call_args.join(", "));
    }
    let _ = writeln!(s, "}}");
    Ok(s)
}

pub fn emit_abi_decl(m: &IrModule, f: &IrFn) -> R<String> {
    let ps = abi_params(m, f)?;
    let sig = ps
        .iter()
        .map(|(n, t)| format!("{} {}", t, n))
        .collect::<Vec<_>>()
        .join(", ");
    Ok(format!("{} {}({});", abi_ret_ty(f), abi_name(m, f), sig))
}

/// Header ABI C del módulo (solo funciones `export`, RFC-0003 §frontera).
pub fn emit_header(m: &IrModule) -> R<String> {
    let mut s = String::new();
    let guard = format!("ABA_ABI_{}_H", san(&m.module).to_uppercase());
    let _ = writeln!(s, "/* ABI Ábada v1 — módulo {} — generado por el backend M3. NO editar a mano. */", m.module);
    let _ = writeln!(s, "/* Escala de cada argumento: la fijó el tipo del fuente (Decimal<D,F>: el llamador */");
    let _ = writeln!(s, "/* pasa mantisas enteras a escala F, fila-major). Un check en la frontera valida dims. */");
    let _ = writeln!(s, "#ifndef {}", guard);
    let _ = writeln!(s, "#define {}", guard);
    let _ = writeln!(s, "#include <stdint.h>");
    let _ = writeln!(s, "#if !defined(__SIZEOF_INT128__)");
    let _ = writeln!(s, "#error \"Ábada ABI requiere __int128 (gcc/clang) para mantisas de hasta 38 dígitos\"");
    let _ = writeln!(s, "#endif");
    /* Tipos comunes a todo header Ábada: guarda propia para poder incluir
     * varios headers de módulos distintos en la misma unidad de traducción. */
    let _ = writeln!(s, "#ifndef ABA_ABI_TYPES");
    let _ = writeln!(s, "#define ABA_ABI_TYPES");
    let _ = writeln!(s, "typedef __int128 aba_i128;");
    let _ = writeln!(s, "typedef struct {{ int ok; int err; aba_i128 m; }} aba_res;");
    let _ = writeln!(s, "#define ABA_ABI_VERSION 1");
    let _ = writeln!(s, "#endif /* ABA_ABI_TYPES */");
    /* M12 (O-5): el catálogo viaja con el módulo — el anfitrión traduce
     * el err de cualquier aba_res sin leer la RFC. */
    let _ = writeln!(s);
    let _ = writeln!(s, "const char *abada_{}_error_message(int err);", san(&m.module).to_lowercase());
    let _ = writeln!(s);
    let _ = writeln!(s);
    let exports: Vec<&IrFn> = m.fns.iter().filter(|f| f.export).collect();
    if exports.is_empty() {
        let _ = writeln!(s, "/* este módulo no exporta funciones */");
    }
    for f in exports {
        let _ = writeln!(s, "/* {} — retorno escala {} */", f.name, f.ret_scale);
        let _ = writeln!(s, "{}", emit_abi_decl(m, f)?);
        let _ = writeln!(s);
    }
    let _ = writeln!(s, "#endif /* {} */", guard);
    Ok(s)
}

// ─── harness de prueba (golden corpus) ──────────────────────────────────────

/// Argumento concreto para el harness generado.
#[derive(Clone, Debug)]
pub enum HArg {
    Scalar(DVal),
    Mat { rows: i64, cols: i64, s: u8, data: Vec<i128> },
    Fuente(DVal),
    /// Escalar flotante (universo Approx).
    Real64(f64),
    Real32(f32),
    /// Matriz flotante.
    RealMat { rows: i64, cols: i64, data: Vec<f64> },
}

use super::kernel::DVal;

/// Emite un `main()` que llama `fn_name` con `args` e imprime el resultado en
/// el formato canónico del oráculo.
pub fn emit_harness(m: &IrModule, fn_name: &str, args: &[HArg]) -> R<String> {
    let f = m
        .find(fn_name)
        .ok_or_else(|| format!("harness: función {} no está en el IR", fn_name))?;
    if args.len() != f.params.len() {
        return Err(format!("harness: {} espera {} args, recibe {}", fn_name, f.params.len(), args.len()));
    }
    let mut s = String::new();
    let _ = writeln!(s, "int main(void) {{");

    // Arrays y structs de matrices.
    let mut array_idx = 0usize;
    let mut arg_c: Vec<String> = Vec::new();
    for (i, (pn, shape)) in f.params.iter().enumerate() {
        match (&args[i], shape) {
            (HArg::Mat { rows, cols, s: sc, data }, super::Shape::Mat) => {
                if data.len() != (rows * cols) as usize {
                    return Err(format!("harness: datos de {} no cuadran con {}×{}", pn, rows, cols));
                }
                let name = format!("d{}", array_idx);
                array_idx += 1;
                let items: Vec<String> = data.iter().map(|v| lit(*v)).collect();
                let _ = writeln!(s, "    static aba_i128 {}[] = {{{}}};", name, items.join(", "));
                let _ = writeln!(s, "    aba_mat {} = {{ {}LL, {}LL, {} }};", param_name(pn), rows, cols, name);
                arg_c.push(param_name(pn));
                let _ = sc;
            }
            (HArg::Fuente(d), super::Shape::Fuente) | (HArg::Fuente(d), super::Shape::Scalar) => {
                let _ = writeln!(s, "    aba_i128 {} = {};", param_name(pn), lit(d.m));
                arg_c.push(param_name(pn));
            }
            (HArg::Scalar(d), super::Shape::Scalar) => {
                let _ = writeln!(s, "    aba_i128 {} = {};", param_name(pn), lit(d.m));
                arg_c.push(param_name(pn));
            }
            (HArg::Real64(v), super::Shape::F64) => {
                let _ = writeln!(s, "    double {} = {};", param_name(pn), fmt_c_double(*v));
                arg_c.push(param_name(pn));
            }
            (HArg::Real32(v), super::Shape::F32) => {
                let _ = writeln!(s, "    float {} = (float)({});", param_name(pn), fmt_c_double(*v as f64));
                arg_c.push(param_name(pn));
            }
            (HArg::RealMat { rows, cols, data }, super::Shape::MatF64) => {
                if data.len() != (rows * cols) as usize {
                    return Err(format!("harness: datos de {} no cuadran con {}×{}", pn, rows, cols));
                }
                let name = format!("d{}", array_idx);
                array_idx += 1;
                let items: Vec<String> = data.iter().map(|v| fmt_c_double(*v)).collect();
                let _ = writeln!(s, "    static double {}[] = {{{}}};", name, items.join(", "));
                let _ = writeln!(s, "    aba_fmat {} = {{ {}LL, {}LL, {} }};", param_name(pn), rows, cols, name);
                arg_c.push(param_name(pn));
            }
            (other, want) => {
                return Err(format!(
                    "harness: arg {} {:?} no cuadra con {:?}",
                    pn, other, want
                ))
            }
        }
    }

    // Dims genéricas derivadas de los argumentos matriciales.
    let mut dims: BTreeMap<String, i64> = BTreeMap::new();
    for ds in &f.dim_sources {
        let rc = match &args[ds.param as usize] {
            HArg::Mat { rows, cols, .. } => Some((*rows, *cols)),
            HArg::RealMat { rows, cols, .. } => Some((*rows, *cols)),
            _ => None,
        };
        if let Some((rows, cols)) = rc {
            dims.insert(ds.name.clone(), if ds.side == Side::Rows { rows } else { cols });
        }
    }
    for g in &f.generic_names {
        let v = dims
            .get(g)
            .ok_or_else(|| format!("harness: dim {} sin fuente en los argumentos", g))?;
        let _ = writeln!(s, "    int64_t {} = {}LL;", dim_param(g), v);
    }

    // Llamada + impresión según ret (dims genéricas primero, como en la firma).
    let mut call_list: Vec<String> = f.generic_names.iter().map(|g| dim_param(g)).collect();
    call_list.extend(arg_c.iter().cloned());
    let call_args = call_list.join(", ");
    match f.ret {
        RetKind::ScalarDec => {
            let _ = writeln!(s, "    aba_i128 r = {}({});", c_name(m, f), call_args);
            let _ = writeln!(s, "    aba_print_dec(r, {}); putchar('\\n');", f.ret_scale);
        }
        RetKind::ScalarBool => {
            let _ = writeln!(s, "    int r = {}({});", c_name(m, f), call_args);
            let _ = writeln!(s, "    fputs(r ? \"true\" : \"false\", stdout); putchar('\\n');");
        }
        RetKind::ResScalar => {
            let _ = writeln!(s, "    aba_res r = {}({});", c_name(m, f), call_args);
            let _ = writeln!(s, "    aba_print_res(&r, {}); putchar('\\n');", f.ret_scale);
        }
        RetKind::ScalarIv => {
            let _ = writeln!(s, "    aba_iv r = {}({});", c_name(m, f), call_args);
            let _ = writeln!(
                s,
                "    aba_print_dec(r.lo, r.s); fputs(\"..\", stdout); aba_print_dec(r.hi, r.s); putchar('\\n');"
            );
        }
        RetKind::ScalarF64 => {
            let _ = writeln!(s, "    double r = {}({});", c_name(m, f), call_args);
            let _ = writeln!(s, "    aba_print_real(r); putchar('\\n');");
        }
        RetKind::ScalarF32 => {
            let _ = writeln!(s, "    float r = {}({});", c_name(m, f), call_args);
            let _ = writeln!(s, "    aba_print_real((double)r); putchar('\\n');");
        }
        RetKind::ScalarStr => {
            let _ = writeln!(s, "    const char *r = {}({});", c_name(m, f), call_args);
            let _ = writeln!(s, "    fputs(r, stdout); putchar('\\n');");
        }
        RetKind::ScalarChar => {
            let _ = writeln!(s, "    unsigned char r = {}({});", c_name(m, f), call_args);
            let _ = writeln!(s, "    aba_print_char(r); putchar('\\n');");
        }
        RetKind::Mat => {
            let rows = f
                .ret_rows
                .as_ref()
                .ok_or("harness: ret matricial sin dims")?
                .eval_with(&dims)
                .ok_or("harness: dims de retorno no evaluables")?;
            let cols = f
                .ret_cols
                .as_ref()
                .ok_or("harness: ret matricial sin dims")?
                .eval_with(&dims)
                .ok_or("harness: dims de retorno no evaluables")?;
            let _ = writeln!(s, "    static aba_i128 out[{}];", (rows * cols) as usize);
            let _ = writeln!(s, "    {}({}, out);", c_name(m, f), call_args);
            let _ = writeln!(s, "    aba_print_mat({}LL, {}LL, out, {}); putchar('\\n');", rows, cols, f.ret_scale);
        }
        RetKind::ResMat => {
            let rows = f
                .ret_rows
                .as_ref()
                .ok_or("harness: ret matricial sin dims")?
                .eval_with(&dims)
                .ok_or("harness: dims de retorno no evaluables")?;
            let cols = f
                .ret_cols
                .as_ref()
                .ok_or("harness: ret matricial sin dims")?
                .eval_with(&dims)
                .ok_or("harness: dims de retorno no evaluables")?;
            let _ = writeln!(s, "    static aba_i128 out[{}];", (rows * cols) as usize);
            let _ = writeln!(s, "    aba_res r = {}({}, out);", c_name(m, f), call_args);
            let _ = writeln!(
                s,
                "    if (r.ok) {{ aba_print_mat({}LL, {}LL, out, {}); putchar('\\n'); }} else {{ fputs(\"Err(E0501)\\n\", stdout); }}",
                rows, cols, f.ret_scale
            );
        }
    }
    let _ = writeln!(s, "    return 0;");
    let _ = writeln!(s, "}}");
    Ok(s)
}

/// Literal C double con round-trip exacto (Rust {:e} es más corto round-trip).
fn fmt_c_double(v: f64) -> String {
    format!("{:e}", v)
}

/// Programa completo listo para compilar: módulo + harness.
pub fn emit_program(m: &IrModule, fn_name: &str, args: &[HArg]) -> R<String> {
    let mut s = emit_module(m);
    s.push('\n');
    s.push_str(&emit_harness(m, fn_name, args)?);
    Ok(s)
}
