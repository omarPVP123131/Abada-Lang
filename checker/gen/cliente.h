/* ABI Ábaco v1 — módulo cliente — generado por el backend M3. NO editar a mano. */
/* Escala de cada argumento: la fijó el tipo del fuente (Decimal<D,F>: el llamador */
/* pasa mantisas enteras a escala F, fila-major). Un check en la frontera valida dims. */
#ifndef ABA_ABI_CLIENTE_H
#define ABA_ABI_CLIENTE_H
#include <stdint.h>
#if !defined(__SIZEOF_INT128__)
#error "Ábaco ABI requiere __int128 (gcc/clang) para mantisas de hasta 38 dígitos"
#endif
#ifndef ABA_ABI_TYPES
#define ABA_ABI_TYPES
typedef __int128 aba_i128;
typedef struct { int ok; int err; aba_i128 m; } aba_res;
#define ABA_ABI_VERSION 1
#endif /* ABA_ABI_TYPES */


/* pipeline — retorno escala 0 */
double abaco_cliente_pipeline(double a, double b);

/* cierra — retorno escala 3 */
aba_res abaco_cliente_cierra(aba_i128 x, aba_i128 y);

/* total — retorno escala 0 */
double abaco_cliente_total(const double * t, int64_t t_rows, int64_t t_cols);

/* totalN — retorno escala 0 */
double abaco_cliente_totalN(const double * v, int64_t v_rows, int64_t v_cols);

/* totalE — retorno escala 3 */
aba_i128 abaco_cliente_totalE(const aba_i128 * v, int64_t v_rows, int64_t v_cols);

/* triplica — retorno escala 0 */
double abaco_cliente_triplica(double a);

/* statslib.duplica — retorno escala 0 */
double abaco_cliente_statslib_duplica(double x);

/* statslib.media — retorno escala 0 */
double abaco_cliente_statslib_media(double a, double b);

/* statslib.redondeo3 — retorno escala 3 */
aba_i128 abaco_cliente_statslib_redondeo3(aba_i128 x);

/* statslib.suma4 — retorno escala 0 */
double abaco_cliente_statslib_suma4(const double * t, int64_t t_rows, int64_t t_cols);

/* statslib.sumaN — retorno escala 0 */
double abaco_cliente_statslib_sumaN(const double * v, int64_t v_rows, int64_t v_cols);

/* statslib.suma_exacta — retorno escala 3 */
aba_i128 abaco_cliente_statslib_suma_exacta(const aba_i128 * v, int64_t v_rows, int64_t v_cols);

#endif /* ABA_ABI_CLIENTE_H */
