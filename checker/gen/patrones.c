/* Generado por Ábaco M2 — backend C99 del universo Exact. NO editar a mano. */
/* módulo: patrones · semántica espejo: checker/src/ir/kernel.rs (testing diferencial M2) */
#include <stdio.h>
#include <stdlib.h>
#include <stdint.h>
#include <inttypes.h>

/* El presupuesto de 38 dígitos (RFC-0002 §3) exige mantisas de 128 bits: */
/* se usa la extensión __int128 de gcc/clang, documentada como decisión del MVP. */
#if !defined(__SIZEOF_INT128__)
#error "Ábaco M2 requiere __int128 (gcc/clang) para mantisas de hasta 38 dígitos"
#endif
typedef __int128 aba_i128;
typedef unsigned __int128 aba_u128;

typedef struct { int64_t rows, cols; const aba_i128 *d; } aba_mat;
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

/* ── export mitad ── */
static aba_i128 aba_patrones_mitad(aba_i128 p_monto) {
    aba_i128 v0 = p_monto;
    aba_i128 v1;
    aba_i128 v2;
    goto L0;
L0:;
    v2 = ((aba_i128)200);
    v1 = aba_divround(aba_align(v0, 2, 4), v2, ABA_HALF_EVEN);
    return v1;
L1:;
    aba_abort("return vacío");
    return (aba_i128)0;
}


/* ── export mitad_cuota ── */
static aba_res aba_patrones_mitad_cuota(aba_i128 p_sub, aba_i128 p_tasa) {
    aba_i128 v0 = p_sub;
    aba_i128 v1 = p_tasa;
    aba_i128 v2;
    aba_i128 v3;
    aba_res v4;
    aba_i128 v5;
    aba_i128 v6;
    aba_i128 v7;
    aba_i128 v8;
    goto L0;
L0:;
    v2 = v0 * v1;
    v3 = aba_divround(v2, aba_p10(2), ABA_HALF_EVEN);
    v4.ok = (v3 >= ((aba_i128)0) && v3 <= ((aba_i128)500000000000)); v4.err = v4.ok ? 0 : 501; v4.m = v3;
    if (!v4.ok) { aba_res _r; _r.ok = 0; _r.err = v4.err; _r.m = 0; return _r; }
    v5 = v4.m;
    v6 = aba_abs(v5);
    v8 = ((aba_i128)200);
    v7 = aba_divround(aba_align(v6, 2, 4), v8, ABA_HALF_EVEN);
    { aba_res _r; _r.ok = 1; _r.err = 0; _r.m = v7; return _r; }
L1:;
    aba_abort("return vacío");
    { aba_res z = {0, 0, 0}; return z; }
}


/* ── export vector_columna ── */
static void aba_patrones_vector_columna(int64_t n_N, aba_mat p_fila, aba_i128 *restrict out) {
    aba_mat v0 = p_fila;
    aba_i128 b1[(v0.cols) * (v0.rows)]; aba_mat v1 = { (int64_t)(v0.cols), (int64_t)(v0.rows), b1 };
    goto L0;
L0:;
    aba_transpose(b1, &v0);
    aba_copy_mat(out, &v1);
    return;
L1:;
    aba_abort("return vacío");
    return;
}


/* ── export diferencia ── */
static aba_i128 aba_patrones_diferencia(aba_i128 p_a, aba_i128 p_b) {
    aba_i128 v0 = p_a;
    aba_i128 v1 = p_b;
    aba_i128 v2;
    aba_i128 v3;
    goto L0;
L0:;
    v2 = aba_align(v0, 2, 2) - aba_align(v1, 2, 2);
    v3 = aba_abs(v2);
    return v3;
L1:;
    aba_abort("return vacío");
    return (aba_i128)0;
}


/* ABI export: mitad (un check en la frontera) */
aba_i128 abaco_patrones_mitad(aba_i128 monto) {
    return aba_patrones_mitad(monto);
}


/* ABI export: mitad_cuota (un check en la frontera) */
aba_res abaco_patrones_mitad_cuota(aba_i128 sub, aba_i128 tasa) {
    return aba_patrones_mitad_cuota(sub, tasa);
}


/* ABI export: vector_columna (un check en la frontera) */
void abaco_patrones_vector_columna(const aba_i128 * fila, int64_t fila_rows, int64_t fila_cols, aba_i128 * out) {
    int64_t g_N = fila_cols;
    if (!(g_N >= 1 && g_N <= 100)) aba_abort("frontera: la dim N sale de la cota declarada 1..100");
    aba_mat a_fila = { fila_rows, fila_cols, fila_rows > 0 ? fila : (const aba_i128 *)0 };
    aba_patrones_vector_columna(g_N, a_fila, out);
}


/* ABI export: diferencia (un check en la frontera) */
aba_i128 abaco_patrones_diferencia(aba_i128 a, aba_i128 b) {
    return aba_patrones_diferencia(a, b);
}

