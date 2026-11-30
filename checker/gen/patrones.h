/* ABI Ábaco v1 — módulo patrones — generado por el backend M3. NO editar a mano. */
/* Escala de cada argumento: la fijó el tipo del fuente (Decimal<D,F>: el llamador */
/* pasa mantisas enteras a escala F, fila-major). Un check en la frontera valida dims. */
#ifndef ABA_ABI_PATRONES_H
#define ABA_ABI_PATRONES_H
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


/* mitad — retorno escala 2 */
aba_i128 abaco_patrones_mitad(aba_i128 monto);

/* mitad_cuota — retorno escala 2 */
aba_res abaco_patrones_mitad_cuota(aba_i128 sub, aba_i128 tasa);

/* vector_columna — retorno escala 2 */
void abaco_patrones_vector_columna(const aba_i128 * fila, int64_t fila_rows, int64_t fila_cols, aba_i128 * out);

/* diferencia — retorno escala 2 */
aba_i128 abaco_patrones_diferencia(aba_i128 a, aba_i128 b);

#endif /* ABA_ABI_PATRONES_H */
