/* ============================================================
 * demo_real.c — primer módulo real de Ábaco (hito M3)
 *
 * Un solo programa C que enlaza DOS módulos generados por el
 * compilador Ábaco a través de su frontera ABI v1:
 *
 *   1. física   : 8 partículas (dinamica.aba) bajo aceleración
 *                 en x → fuerzas exactas F = m·a (calcular_dinamica)
 *   2. trabajo  : columna F_x × distancias de 100.000 m
 *                 (trabajo_total, Result<Trabajo>)
 *   3. factura  : la obra se cobra con IVA
 *                 (cobro_total, Result<PrecioUSD>)
 *
 * Compilar:
 *   cc -std=c11 gen/demo_real.c gen/dinamica.c gen/facturacion.c \
 *      -I gen -o demo_real
 *
 * Los tres pasos son llamadas `export` — la ÚNICA frontera FFI —
 * con un check en la frontera: si el llamador miente sobre las
 * dimensiones (o sale de una cota declarada), el runtime aborta
 * con "frontera: ...". La memoria de los buffers la aporta el
 * llamador (cero heap en el código generado).
 * ============================================================ */
#include <stdio.h>
#include <stdint.h>
#include "dinamica.h"
#include "facturacion.h"

/* Impresión local en el formato canónico (los binarios generados
 * traen aba_print_* como helpers estáticos no exportados). */
static void p_i128(aba_i128 v) {
    if (v < 0) putchar('-');
    unsigned __int128 u = v < 0 ? (unsigned __int128)(-(v + 1)) + 1 : (unsigned __int128)v;
    char b[64]; int i = 0;
    if (u == 0) b[i++] = '0';
    while (u > 0) { b[i++] = (char)('0' + (int)(u % 10)); u /= 10; }
    while (i > 0) putchar(b[--i]);
}
static void p_dec(aba_i128 m, int s) {
    if (s == 0) { p_i128(m); return; }
    if (m < 0) putchar('-');
    unsigned __int128 u = m < 0 ? (unsigned __int128)(-(m + 1)) + 1 : (unsigned __int128)m;
    char b[64]; int i = 0;
    if (u == 0) b[i++] = '0';
    while (u > 0) { b[i++] = (char)('0' + (int)(u % 10)); u /= 10; }
    int total = i > s + 1 ? i : s + 1;
    while (i < total) b[i++] = '0';
    int k;
    for (k = i - 1; k >= s; k--) putchar(b[k]);
    putchar('.');
    for (k = s - 1; k >= 0; k--) putchar(b[k]);
}
static void p_res(const aba_res *r, int s) {
    if (r->ok) { fputs("Ok(", stdout); p_dec(r->m, s); putchar(')'); }
    else { printf("Err(E%04d)", r->err); }
}

int main(void) {
    /* 1. Física exacta: masas en kg (escala 3), aceleración 0.050 y
     *    gravedad -9.807 m/s^2 (escala 3). El generador deriva N de
     *    masas_rows — el llamador no puede mentir sobre N por omisión. */
    static const aba_i128 masas[8] = { 1000, 2500, 800, 12750, 3300, 150, 45000, 7125 };
    static const aba_i128 acel[3]  = { 50, 0, -9807 };
    static aba_i128 fuerzas[24]; /* 8×3, escala 4 (N) */

    abaco_dinamica_calcular_dinamica(masas, 8, 1, acel, 1, 3, fuerzas);
    fputs("F[1][x] = ", stdout); p_dec(fuerzas[0], 4); putchar('\n');

    /* 2. Trabajo: columna F_x (extracción del llamador) × 100.000 m.
     *    La cota N ∈ 1..1024 se valida en la frontera. */
    static const aba_i128 distancias[8] = { 100000, 100000, 100000, 100000, 100000, 100000, 100000, 100000 };
    static aba_i128 colx[8];
    for (int i = 0; i < 8; i++) colx[i] = fuerzas[i * 3 + 0];

    aba_res t = abaco_dinamica_trabajo_total(colx, 8, 1, distancias, 8, 1);
    fputs("trabajo = ", stdout); p_res(&t, 7); putchar('\n');

    /* 3. Factura con IVA: la obra se cobra una vez a 363.12 USD.
     *    Cota C ∈ 1..1000 validada en la frontera. */
    static const aba_i128 precios[1]     = { 36312 }; /* escala 2: 363.12 USD */
    static const aba_i128 cantidades[1]  = { 1 };     /* escala 0 */

    aba_res f = abaco_facturacion_cobro_total(precios, 1, 1, cantidades, 1, 1);
    fputs("factura = ", stdout); p_res(&f, 2); putchar('\n');

    return 0;
}
