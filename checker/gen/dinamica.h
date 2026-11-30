/* ABI Ábaco v1 — módulo dinamica — generado por el backend M3. NO editar a mano. */
/* Escala de cada argumento: la fijó el tipo del fuente (Decimal<D,F>: el llamador */
/* pasa mantisas enteras a escala F, fila-major). Un check en la frontera valida dims. */
#ifndef ABA_ABI_DINAMICA_H
#define ABA_ABI_DINAMICA_H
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


/* calcular_dinamica — retorno escala 4 */
void abaco_dinamica_calcular_dinamica(const aba_i128 * masas, int64_t masas_rows, int64_t masas_cols, const aba_i128 * acel, int64_t acel_rows, int64_t acel_cols, aba_i128 * out);

/* masa_total — retorno escala 3 */
aba_i128 abaco_dinamica_masa_total(const aba_i128 * masas, int64_t masas_rows, int64_t masas_cols);

/* trabajo_total — retorno escala 7 */
aba_res abaco_dinamica_trabajo_total(const aba_i128 * fuerzas, int64_t fuerzas_rows, int64_t fuerzas_cols, const aba_i128 * distancias, int64_t distancias_rows, int64_t distancias_cols);

#endif /* ABA_ABI_DINAMICA_H */
