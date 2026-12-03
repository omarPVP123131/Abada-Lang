/* Generado por Ábada M2 — backend C99 del universo Exact. NO editar a mano. */
/* módulo: simstat · semántica espejo: checker/src/ir/kernel.rs (testing diferencial M2) */
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <inttypes.h>

/* El presupuesto de 38 dígitos (RFC-0002 §3) exige mantisas de 128 bits: */
/* se usa la extensión __int128 de gcc/clang, documentada como decisión del MVP. */
#if !defined(__SIZEOF_INT128__)
#error "Ábada M2 requiere __int128 (gcc/clang) para mantisas de hasta 38 dígitos"
#endif
typedef __int128 aba_i128;
typedef unsigned __int128 aba_u128;

typedef struct { int64_t rows, cols; const aba_i128 *d; } aba_mat;
typedef struct { int64_t rows, cols; const double *d; } aba_fmat; /* matriz Approx f64 */
typedef struct { int ok; int err; aba_i128 m; } aba_res; /* Result escalar */

enum { ABA_HALF_EVEN = 0, ABA_HALF_AWAY = 1, ABA_FLOOR = 2, ABA_CEILING = 3, ABA_TRUNCATE = 4 };

static aba_i128 aba_p10(int k) { aba_i128 r = 1; while (k-- > 0) r *= 10; return r; }
static aba_i128 aba_align(aba_i128 v, int from, int to) { int k = to - from; while (k-- > 0) v *= 10; return v; }
static aba_i128 aba_abs(aba_i128 v) { return v < 0 ? -v : v; }
static aba_i128 aba_pow(aba_i128 v, unsigned n) { aba_i128 r = 1; while (n-- > 0) r *= v; return r; }
static void aba_abort(const char *msg) { fprintf(stderr, "ÁBACO RUNTIME: %s\n", msg); exit(1); }

/* Espejo EXACTO de kernel::div_round — no cambiar sin cambiar ambos. */
static aba_i128 aba_divround(aba_i128 num, aba_i128 den, int mode) {
    if (den == 0) aba_abort("división por cero");
    int negative = (num < 0) != (den < 0);
    aba_u128 n = num < 0 ? (aba_u128)(-(num + 1)) + 1 : (aba_u128)num;
    aba_u128 d = den < 0 ? (aba_u128)(-(den + 1)) + 1 : (aba_u128)den;
    aba_i128 q = (aba_i128)(n / d);
    aba_u128 r = n % d;
    aba_u128 half = d / 2;
    int at_least_half = (r > half) || (r == half && (d % 2 == 0));
    int beyond_half = (r > half);
    switch (mode) {
        case ABA_TRUNCATE: break;
        case ABA_HALF_EVEN: if (beyond_half || (at_least_half && q % 2 == 1)) q++; break;
        case ABA_HALF_AWAY: if (at_least_half) q++; break;
        case ABA_FLOOR: if (negative && r > 0) q++; break;
        case ABA_CEILING: if (!negative && r > 0) q++; break;
    }
    return negative ? -q : q;
}

/* Espejo EXACTO de kernel::fmt_dec — mismo formato canónico que el oráculo. */
static void aba_print_i128(aba_i128 v) {
    if (v < 0) putchar('-');
    aba_u128 u = v < 0 ? (aba_u128)(-(v + 1)) + 1 : (aba_u128)v;
    char buf[64]; int i = 0;
    if (u == 0) buf[i++] = '0';
    while (u > 0) { buf[i++] = (char)('0' + (int)(u % 10)); u /= 10; }
    while (i > 0) putchar(buf[--i]);
}
static void aba_print_dec(aba_i128 m, int s) {
    if (s == 0) { aba_print_i128(m); return; }
    if (m < 0) putchar('-');
    aba_u128 u = m < 0 ? (aba_u128)(-(m + 1)) + 1 : (aba_u128)m;
    char buf[64]; int i = 0;
    if (u == 0) buf[i++] = '0';
    while (u > 0) { buf[i++] = (char)('0' + (int)(u % 10)); u /= 10; }
    int total = i > s + 1 ? i : s + 1;
    while (i < total) buf[i++] = '0';
    int k;
    for (k = i - 1; k >= s; k--) putchar(buf[k]);
    putchar('.');
    for (k = s - 1; k >= 0; k--) putchar(buf[k]);
}
static void aba_print_mat(int64_t rows, int64_t cols, const aba_i128 *d, int s) {
    putchar('[');
    for (int64_t r = 0; r < rows; r++) {
        for (int64_t c = 0; c < cols; c++) {
            if (c > 0) fputs(", ", stdout);
            aba_print_dec(d[r * cols + c], s);
        }
        if (r + 1 < rows) fputs("; ", stdout);
    }
    putchar(']');
}
static void aba_print_res(const aba_res *r, int s) {
    if (r->ok) { fputs("Ok(", stdout); aba_print_dec(r->m, s); putchar(')'); }
    else { printf("Err(E%04d)", r->err); }
}

static void aba_matmul(aba_i128 *restrict out, const aba_mat *a, const aba_mat *b) {
    if (a->cols != b->rows) aba_abort("matmul: cols(A) != rows(B)");
    for (int64_t i = 0; i < a->rows; i++)
        for (int64_t j = 0; j < b->cols; j++) {
            aba_i128 acc = 0;
            for (int64_t k = 0; k < a->cols; k++) acc += a->d[i * a->cols + k] * b->d[k * b->cols + j];
            out[i * b->cols + j] = acc;
        }
}
static void aba_hadamard(aba_i128 *restrict out, const aba_mat *a, const aba_mat *b) {
    if (a->rows != b->rows || a->cols != b->cols) aba_abort("hadamard: dimensiones distintas");
    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = a->d[i] * b->d[i];
}
static void aba_matadd(aba_i128 *restrict out, const aba_mat *a, const aba_mat *b, int sa, int sb, int sm) {
    if (a->rows != b->rows || a->cols != b->cols) aba_abort("suma: dimensiones distintas");
    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = aba_align(a->d[i], sa, sm) + aba_align(b->d[i], sb, sm);
}
static void aba_matsub(aba_i128 *restrict out, const aba_mat *a, const aba_mat *b, int sa, int sb, int sm) {
    if (a->rows != b->rows || a->cols != b->cols) aba_abort("resta: dimensiones distintas");
    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = aba_align(a->d[i], sa, sm) - aba_align(b->d[i], sb, sm);
}
static void aba_transpose(aba_i128 *restrict out, const aba_mat *a) {
    for (int64_t i = 0; i < a->rows; i++)
        for (int64_t j = 0; j < a->cols; j++) out[j * a->rows + i] = a->d[i * a->cols + j];
}
static aba_i128 aba_matsum(const aba_mat *a) { aba_i128 acc = 0; for (int64_t i = 0; i < a->rows * a->cols; i++) acc += a->d[i]; return acc; }
static void aba_copy_mat(aba_i128 *restrict out, const aba_mat *a) { for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = a->d[i]; }

/* Universo Approx (M4): conversiones en la frontera Exact↔Approx. */
/* Espejo EXACTO de interp::exact_checked — no cambiar sin cambiar ambos. */
static double aba_p10f(int k) { double r = 1.0; while (k-- > 0) r *= 10.0; return r; }
static double aba_dec_to_double(aba_i128 m, int s) {
    /* decimal exacto → double: redondeo AL MÁS CERCANO del decimal (§2.6). */
    /* Se construye la cadena decimal y la parsea strtod (correctamente redondeado). */
    char buf[64]; int i = 0;
    aba_i128 a = m < 0 ? -m : m;
    char digs[48]; int n = 0;
    if (a == 0) digs[n++] = '0';
    while (a > 0) { digs[n++] = (char)('0' + (int)(a % 10)); a /= 10; }
    if (m < 0) buf[i++] = '-';
    if (s == 0) { for (int k = n - 1; k >= 0; k--) buf[i++] = digs[k]; }
    else {
        int total = n > s ? n : s + 1;
        for (int k = total - 1; k >= 0; k--) {
            if (k == s - 1) buf[i++] = '.';
            buf[i++] = (k < n) ? digs[k] : '0';
        }
    }
    buf[i] = 0;
    return strtod(buf, 0);
}
static aba_res aba_exact_checked(double v, int p, int f) {
    /* Espejo de interp::exact_checked — aritmética pura, sin libm. */
    aba_res r;
    if (v != v || v > 1.7976931348623157e308 || v < -1.7976931348623157e308) {
        r.ok = 0; r.err = 702; r.m = 0; return r; /* NaN/Inf → E0702 */
    }
    double scale = 1.0; for (int k = 0; k < f; k++) scale *= 10.0;
    double d = v * scale;
    /* trunc sin math.h: |d| < 2^63 → cast (long long); si no, ya es entero. */
    double t;
    if (d == 0.0 || d >= 9.2233720368547758e18 || d <= -9.2233720368547758e18) t = d;
    else t = (double)(long long)d;
    double fr = d - t; if (fr < 0.0) fr = -fr;
    double m = t;
    /* half-even: fr == 0.5 implica |t| < 2^53 → el cast es seguro. */
    if (fr > 0.5 || (fr == 0.5 && (((long long)t) % 2) != 0)) m += (d > 0.0) ? 1.0 : -1.0;
    aba_i128 max = 1;
    if (p <= 38) { for (int k = 0; k < p; k++) max *= 10; }
    else max = (((aba_i128)0x7fffffffffffffff) << 64) | (aba_i128)0xffffffffffffffffULL;
    double am = m < 0.0 ? -m : m;
    if (!(am < (double)max)) { r.ok = 0; r.err = 702; r.m = 0; return r; }
    r.ok = 1; r.err = 0; r.m = (aba_i128)m; return r;
}
static void aba_print_real(double v) { printf("%.17g", v); }

/* Matrices flotantes (universo Approx): mismo orden de reducción que el oráculo. */
static void aba_matmul_f(double *restrict out, const aba_fmat *a, const aba_fmat *b) {
    if (a->cols != b->rows) aba_abort("matmul: cols(A) != rows(B)");
    for (int64_t i = 0; i < a->rows; i++)
        for (int64_t j = 0; j < b->cols; j++) {
            double acc = 0.0;
            for (int64_t k = 0; k < a->cols; k++) acc += a->d[i * a->cols + k] * b->d[k * b->cols + j];
            out[i * b->cols + j] = acc;
        }
}
static void aba_hadamard_f(double *restrict out, const aba_fmat *a, const aba_fmat *b) {
    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = a->d[i] * b->d[i];
}
static void aba_matadd_f(double *restrict out, const aba_fmat *a, const aba_fmat *b) {
    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = a->d[i] + b->d[i];
}
static void aba_matsub_f(double *restrict out, const aba_fmat *a, const aba_fmat *b) {
    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = a->d[i] - b->d[i];
}
static void aba_transpose_f(double *restrict out, const aba_fmat *a) {
    for (int64_t i = 0; i < a->rows; i++)
        for (int64_t j = 0; j < a->cols; j++) out[j * a->rows + i] = a->d[i * a->cols + j];
}
static double aba_matsum_f(const aba_fmat *a) { double acc = 0.0; for (int64_t i = 0; i < a->rows * a->cols; i++) acc += a->d[i]; return acc; }

/* Elementales sobre matrices (espejo de map_mat en el oráculo). */
static void aba_mat_round(aba_i128 *restrict out, const aba_mat *a, int from, int to, int mode) {
    for (int64_t i = 0; i < a->rows * a->cols; i++) {
        aba_i128 x = a->d[i];
        if (to > from) { int k = to - from; while (k-- > 0) x *= 10; }
        else if (to < from) x = aba_divround(x, aba_p10(from - to), mode);
        out[i] = x;
    }
}
static void aba_mat_div(aba_i128 *restrict out, const aba_mat *a, aba_i128 y, int sa, int sy, int f, int mode) {
    int e = f + sy - sa;
    for (int64_t i = 0; i < a->rows * a->cols; i++) {
        aba_i128 num, den;
        if (e >= 0) { num = aba_align(a->d[i], sa, sa + e); den = y; }
        else { num = a->d[i]; den = aba_align(y, sy, sy - e); }
        out[i] = aba_divround(num, den, mode);
    }
}
static void aba_mat_abs(aba_i128 *restrict out, const aba_mat *a) {
    for (int64_t i = 0; i < a->rows * a->cols; i++) out[i] = aba_abs(a->d[i]);
}

/* ── privada media ── */
static double aba_simstat_media(aba_fmat p_t) {
    aba_fmat v0 = p_t;
    double v1;
    double v2;
    double v3;
    goto L0;
L0:;
    v1 = aba_matsum_f(&v0);
    v2 = (double)(8e0);
    v3 = v1 / v2;
    return v3;
L1:;
    aba_abort("return vacío");
    return (aba_i128)0;
}


/* ── privada media_f32 ── */
static float aba_simstat_media_f32(float p_a, float p_b) {
    float v0 = p_a;
    float v1 = p_b;
    float v2;
    float v3;
    float v4;
    goto L0;
L0:;
    v2 = v0 + v1;
    v3 = (float)(2e0);
    v4 = v2 / v3;
    return v4;
L1:;
    aba_abort("return vacío");
    return (aba_i128)0;
}


/* ── privada energia ── */
static double aba_simstat_energia(int64_t n_N, aba_fmat p_v) {
    aba_fmat v0 = p_v;
    double b1[(v0.cols) * (v0.rows)]; aba_fmat v1 = { (int64_t)(v0.cols), (int64_t)(v0.rows), b1 };
    double b2[(v1.rows) * (v0.cols)]; aba_fmat v2 = { (int64_t)(v1.rows), (int64_t)(v0.cols), b2 };
    int64_t v3;
    int64_t v4;
    double v5;
    goto L0;
L0:;
    aba_transpose_f(b1, &v0);
    aba_matmul_f(b2, &v1, &v0);
    v3 = (int64_t)1;
    v4 = (int64_t)1;
    if (v3 < 1 || v3 > v2.rows || v4 < 1 || v4 > v2.cols) aba_abort("índice fuera de rango");
    v5 = v2.d[(v3 - 1) * v2.cols + (v4 - 1)];
    return v5;
L1:;
    aba_abort("return vacío");
    return (aba_i128)0;
}


/* ── export tiempo_a_real ── */
static double aba_simstat_tiempo_a_real(aba_mat p_t) {
    aba_mat v0 = p_t;
    int64_t v1;
    int64_t v2;
    aba_i128 v3;
    double v4;
    goto L0;
L0:;
    v1 = (int64_t)1;
    v2 = (int64_t)1;
    if (v1 < 1 || v1 > v0.rows || v2 < 1 || v2 > v0.cols) aba_abort("índice fuera de rango");
    v3 = v0.d[(v1 - 1) * v0.cols + (v2 - 1)];
    v4 = aba_dec_to_double(v3, 6);
    return v4;
L1:;
    aba_abort("return vacío");
    return (aba_i128)0;
}


/* ── export tick_desde_real ── */
static aba_res aba_simstat_tick_desde_real(double p_x) {
    double v0 = p_x;
    aba_res v1;
    goto L0;
L0:;
    v1 = aba_exact_checked(v0, 12, 6);
    return v1;
L1:;
    aba_abort("return vacío");
    { aba_res z = {0, 0, 0}; return z; }
}


/* ── export normaliza ── */
static double aba_simstat_normaliza(double p_x) {
    double v0 = p_x;
    double v1;
    double v2;
    int v3;
    double v4;
    int v5;
    goto L0;
L0:;
    v1 = (double)(0e0);
    v3 = 1;
    if (!v3) aba_abort("assume: obligación incumplida en runtime");
    v5 = (v0 >= v1);
    if (!v5) aba_abort("assume: obligación incumplida en runtime");
    return v0;
L1:;
    aba_abort("return vacío");
    return (aba_i128)0;
}


/* ── export resumen ── */
static aba_res aba_simstat_resumen(aba_mat p_t) {
    aba_mat v0 = p_t;
    int64_t v1;
    int64_t v2;
    aba_i128 v3;
    double v4;
    double v5;
    aba_res v6;
    goto L0;
L0:;
    v1 = (int64_t)1;
    v2 = (int64_t)1;
    if (v1 < 1 || v1 > v0.rows || v2 < 1 || v2 > v0.cols) aba_abort("índice fuera de rango");
    v3 = v0.d[(v1 - 1) * v0.cols + (v2 - 1)];
    v4 = aba_dec_to_double(v3, 6);
    v5 = v4 + v4;
    v6 = aba_exact_checked(v5, 12, 6);
    return v6;
L1:;
    aba_abort("return vacío");
    { aba_res z = {0, 0, 0}; return z; }
}


/* ABI export: tiempo_a_real (un check en la frontera) */
double abada_simstat_tiempo_a_real(const aba_i128 * t, int64_t t_rows, int64_t t_cols) {
    aba_mat a_t = { t_rows, t_cols, t_rows > 0 ? t : (const aba_i128 *)0 };
    return aba_simstat_tiempo_a_real(a_t);
}


/* ABI export: tick_desde_real (un check en la frontera) */
aba_res abada_simstat_tick_desde_real(double x) {
    return aba_simstat_tick_desde_real(x);
}


/* ABI export: normaliza (un check en la frontera) */
double abada_simstat_normaliza(double x) {
    return aba_simstat_normaliza(x);
}


/* ABI export: resumen (un check en la frontera) */
aba_res abada_simstat_resumen(const aba_i128 * t, int64_t t_rows, int64_t t_cols) {
    aba_mat a_t = { t_rows, t_cols, t_rows > 0 ? t : (const aba_i128 *)0 };
    return aba_simstat_resumen(a_t);
}

