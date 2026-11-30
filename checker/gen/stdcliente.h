/* ABI Ábaco v1 — módulo stdcliente — generado por el backend M3. NO editar a mano. */
/* Escala de cada argumento: la fijó el tipo del fuente (Decimal<D,F>: el llamador */
/* pasa mantisas enteras a escala F, fila-major). Un check en la frontera valida dims. */
#ifndef ABA_ABI_STDCLIENTE_H
#define ABA_ABI_STDCLIENTE_H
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


/* compra — retorno escala 2 */
aba_i128 abaco_stdcliente_compra(aba_i128 base, aba_i128 tasa);

/* a_mitades — retorno escala 2 */
aba_i128 abaco_stdcliente_a_mitades(aba_i128 monto);

/* cierra_precio — retorno escala 2 */
aba_i128 abaco_stdcliente_cierra_precio(aba_i128 x);

/* desglose — retorno escala 2 */
aba_i128 abaco_stdcliente_desglose(aba_i128 x);

/* mitad — retorno escala 2 */
aba_i128 abaco_stdcliente_mitad(aba_i128 monto);

/* escinde — retorno escala 2 */
aba_i128 abaco_stdcliente_escinde(aba_i128 monto);

/* std.money.centavos — retorno escala 2 */
aba_i128 abaco_stdcliente_std_money_centavos(aba_i128 x);

/* std.money.trunca — retorno escala 2 */
aba_i128 abaco_stdcliente_std_money_trunca(aba_i128 x);

/* std.money.aplica_tasa — retorno escala 2 */
aba_i128 abaco_stdcliente_std_money_aplica_tasa(aba_i128 base, aba_i128 tasa);

/* std.money.mitad — retorno escala 2 */
aba_i128 abaco_stdcliente_std_money_mitad(aba_i128 monto);

#endif /* ABA_ABI_STDCLIENTE_H */
