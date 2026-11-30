/* ABI Ábaco v1 — módulo facturacion — generado por el backend M3. NO editar a mano. */
/* Escala de cada argumento: la fijó el tipo del fuente (Decimal<D,F>: el llamador */
/* pasa mantisas enteras a escala F, fila-major). Un check en la frontera valida dims. */
#ifndef ABA_ABI_FACTURACION_H
#define ABA_ABI_FACTURACION_H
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


/* aplicar_iva — retorno escala 2 */
aba_res abaco_facturacion_aplicar_iva(aba_i128 subtotal, aba_i128 tasa);

/* convertir_eur_a_usd — retorno escala 2 */
aba_i128 abaco_facturacion_convertir_eur_a_usd(aba_i128 monto, aba_i128 fx);

/* cobro_total — retorno escala 2 */
aba_res abaco_facturacion_cobro_total(const aba_i128 * precios, int64_t precios_rows, int64_t precios_cols, const aba_i128 * cantidades, int64_t cantidades_rows, int64_t cantidades_cols);

#endif /* ABA_ABI_FACTURACION_H */
