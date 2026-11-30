/* ABI Ábaco v1 — módulo simstat — generado por el backend M3. NO editar a mano. */
/* Escala de cada argumento: la fijó el tipo del fuente (Decimal<D,F>: el llamador */
/* pasa mantisas enteras a escala F, fila-major). Un check en la frontera valida dims. */
#ifndef ABA_ABI_SIMSTAT_H
#define ABA_ABI_SIMSTAT_H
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


/* tiempo_a_real — retorno escala 0 */
double abaco_simstat_tiempo_a_real(const aba_i128 * t, int64_t t_rows, int64_t t_cols);

/* tick_desde_real — retorno escala 6 */
aba_res abaco_simstat_tick_desde_real(double x);

/* normaliza — retorno escala 0 */
double abaco_simstat_normaliza(double x);

/* resumen — retorno escala 6 */
aba_res abaco_simstat_resumen(const aba_i128 * t, int64_t t_rows, int64_t t_cols);

#endif /* ABA_ABI_SIMSTAT_H */
