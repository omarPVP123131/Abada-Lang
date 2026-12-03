/* Generado por Ábada M2 — backend C99 del universo Exact. NO editar a mano. */
/* módulo: dinamica · semántica espejo: checker/src/ir/kernel.rs (testing diferencial M2) */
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

/* ── export calcular_dinamica ── */
static void aba_dinamica_calcular_dinamica(int64_t n_N_PARTICULAS, aba_mat p_masas, aba_mat p_acel, aba_i128 *restrict out) {
    aba_mat v0 = p_masas;
    aba_mat v1 = p_acel;
    aba_i128 b2[(v0.rows) * (v1.cols)]; aba_mat v2 = { (int64_t)(v0.rows), (int64_t)(v1.cols), b2 };
    aba_i128 b3[(v2.rows) * (v2.cols)]; aba_mat v3 = { (int64_t)(v2.rows), (int64_t)(v2.cols), b3 };
    goto L0;
L0:;
    aba_matmul(b2, &v0, &v1);
    aba_mat_round(b3, &v2, 6, 4, ABA_HALF_EVEN);
    aba_copy_mat(out, &v3);
    return;
L1:;
    aba_abort("return vacío");
    return;
}


/* ── export masa_total ── */
static aba_i128 aba_dinamica_masa_total(int64_t n_N, aba_mat p_masas) {
    aba_mat v0 = p_masas;
    aba_i128 v1;
    goto L0;
L0:;
    v1 = aba_matsum(&v0);
    return v1;
L1:;
    aba_abort("return vacío");
    return (aba_i128)0;
}


/* ── export trabajo_total ── */
static aba_res aba_dinamica_trabajo_total(int64_t n_N, aba_mat p_fuerzas, aba_mat p_distancias) {
    aba_mat v0 = p_fuerzas;
    aba_mat v1 = p_distancias;
    aba_i128 v2;
    aba_i128 v3;
    int64_t v4;
    int64_t v5;
    int64_t v6;
    aba_i128 v7;
    int v8;
    int64_t v9;
    aba_i128 v10;
    int64_t v11;
    aba_i128 v12;
    aba_i128 v13;
    aba_i128 v14;
    int64_t v15;
    int64_t v16;
    aba_res v17;
    goto L0;
L0:;
    v2 = ((aba_i128)0);
    v3 = aba_align(v2, 0, 7);
    v4 = (int64_t)1;
    v5 = n_N;
    v6 = v4;
    v7 = v3;
    goto L1;
L1:;
    v8 = (aba_align(v6, 0, 0) <= aba_align(v5, 0, 0));
    if (v8) goto L2;
    goto L4;
L2:;
    v9 = (int64_t)1;
    if (v6 < 1 || v6 > v0.rows || v9 < 1 || v9 > v0.cols) aba_abort("índice fuera de rango");
    v10 = v0.d[(v6 - 1) * v0.cols + (v9 - 1)];
    v11 = (int64_t)1;
    if (v6 < 1 || v6 > v1.rows || v11 < 1 || v11 > v1.cols) aba_abort("índice fuera de rango");
    v12 = v1.d[(v6 - 1) * v1.cols + (v11 - 1)];
    v13 = v10 * v12;
    v14 = aba_align(v7, 7, 7) + aba_align(v13, 7, 7);
    v15 = (int64_t)1;
    v16 = v6 + v15;
    goto L3;
L3:;
    v6 = v16;
    v7 = v14;
    goto L1;
L4:;
    v17.ok = (v7 >= -(((((aba_i128)99)) * 1000000000 + ((aba_i128)999999999)) * 1000000000 + ((aba_i128)999999999)) && v7 <= ((((aba_i128)99)) * 1000000000 + ((aba_i128)999999999)) * 1000000000 + ((aba_i128)999999999)); v17.err = v17.ok ? 0 : 501; v17.m = v7;
    return v17;
L5:;
    aba_abort("return vacío");
    { aba_res z = {0, 0, 0}; return z; }
}


/* ── privada demo_gravedad ── */
static void aba_dinamica_demo_gravedad(aba_mat p_masas, aba_i128 *restrict out) {
    aba_mat v0 = p_masas;
    aba_i128 v1;
    aba_i128 v2;
    aba_i128 v3;
    aba_i128 v4;
    aba_i128 b5[(1) * (3)]; aba_mat v5 = { (int64_t)(1), (int64_t)(3), b5 };
    aba_i128 b6[(8) * (((int64_t)3))]; aba_mat v6 = { (int64_t)(8), (int64_t)(((int64_t)3)), b6 };
    goto L0;
L0:;
    v1 = ((aba_i128)0);
    v2 = ((aba_i128)0);
    v3 = ((aba_i128)9807);
    v4 = -v3;
    b5[0] = v1;
    b5[1] = v2;
    b5[2] = v4;
    aba_dinamica_calcular_dinamica((int64_t)8, v0, v5, b6);
    aba_copy_mat(out, &v6);
    return;
L1:;
    aba_abort("return vacío");
    return;
}


/* ABI export: calcular_dinamica (un check en la frontera) */
void abada_dinamica_calcular_dinamica(const aba_i128 * masas, int64_t masas_rows, int64_t masas_cols, const aba_i128 * acel, int64_t acel_rows, int64_t acel_cols, aba_i128 * out) {
    int64_t g_N_PARTICULAS = masas_rows;
    aba_mat a_masas = { masas_rows, masas_cols, masas_rows > 0 ? masas : (const aba_i128 *)0 };
    aba_mat a_acel = { acel_rows, acel_cols, acel_rows > 0 ? acel : (const aba_i128 *)0 };
    aba_dinamica_calcular_dinamica(g_N_PARTICULAS, a_masas, a_acel, out);
}


/* ABI export: masa_total (un check en la frontera) */
aba_i128 abada_dinamica_masa_total(const aba_i128 * masas, int64_t masas_rows, int64_t masas_cols) {
    int64_t g_N = masas_rows;
    if (!(g_N >= 1 && g_N <= 1024)) aba_abort("frontera: la dim N sale de la cota declarada 1..1024");
    aba_mat a_masas = { masas_rows, masas_cols, masas_rows > 0 ? masas : (const aba_i128 *)0 };
    return aba_dinamica_masa_total(g_N, a_masas);
}


/* ABI export: trabajo_total (un check en la frontera) */
aba_res abada_dinamica_trabajo_total(const aba_i128 * fuerzas, int64_t fuerzas_rows, int64_t fuerzas_cols, const aba_i128 * distancias, int64_t distancias_rows, int64_t distancias_cols) {
    int64_t g_N = fuerzas_rows;
    if (!(g_N == distancias_rows)) aba_abort("frontera: la dim N está ligada a valores distintos en los argumentos");
    if (!(g_N >= 1 && g_N <= 1024)) aba_abort("frontera: la dim N sale de la cota declarada 1..1024");
    aba_mat a_fuerzas = { fuerzas_rows, fuerzas_cols, fuerzas_rows > 0 ? fuerzas : (const aba_i128 *)0 };
    aba_mat a_distancias = { distancias_rows, distancias_cols, distancias_rows > 0 ? distancias : (const aba_i128 *)0 };
    return aba_dinamica_trabajo_total(g_N, a_fuerzas, a_distancias);
}

