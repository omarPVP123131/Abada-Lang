# Golden Corpus v1 — Ábada M2

> **Entregable del hito M2** (RFC-0002 §12): vectores concretos con valor
> esperado EXACTO para las funciones del corpus canónico. Cada caso se
> ejecuta **dos veces** — en el intérprete de referencia (oráculo SSA) y en
> el C99 emitido y compilado con `cc` — y ambas salidas deben coincidir
> **bit a bit** en el formato canónico (§ formato más abajo).
>
> Automatizado en `checker/tests/m2.rs` (`m2_golden_oracle_reproduce_corpus_v1`
> y `m2_golden_c99_coincide_bit_a_bit_con_el_oraculo`). Fuentes: `examples/*.aba`.

## Formato canónico de resultados

* Escalar: mantisa con punto según escala — `58.00`, `-0.005`, `0.005`, `42`.
* Matriz: `[fila; fila]` con columnas `, ` — `[2.0000, 0.0000; 1.6000, 0.0000]`.
* `Result`: `Ok(valor)` / `Err(E0501)` (código del catálogo RFC-0002).
* `Boolean`: `true` / `false`.

## 1. `dinamica.aba` — física exacta (F = m·a, trabajo J = N·m)

| # | Función | Entradas | Esperado | Por qué |
|---|---|---|---|---|
| 1 | `calcular_dinamica` | masas `[1.000; 2.500; 0.800]`, acel `[2.000, 0.000, -9.807]` | `[2.0000, 0.0000, -9.8070; 5.0000, 0.0000, -24.5175; 1.6000, 0.0000, -7.8456]` | matmul (N×1)·(1×3) + `'round(4, half_even)` sobre matriz |
| 2 | `calcular_dinamica` | masas `[24.691]`, acel `[0.050, 0.000, 0.000]` | `[1.2346, 0.0000, 0.0000]` | **Empate exacto** `1.234550` → `half_even` a par |
| 3 | `masa_total` | `[1000.000, 0.150, 2.500, 45.000]` | `1047.650` | `sum` acotado por cota genérica demostrada |
| 4 | `trabajo_total` | F `[10.0000; -2.5000]`, d `[3.000; 4.000]` | `Ok(20.0000000)` | acumulador `var` con φ; 30−10 cabe en Trabajo |
| 5 | `trabajo_total` | F 8× `99999999.9999`, d 8× `99999.999` | `Err(E0501)` | 8·10²⁰ excede `Decimal<20,7>` → `checked` falla |
| 6 | `demo_gravedad` | 8 masas concretas (comentario del fuente) | 8×3 fila `-9.807·m` | tres empates a par (`-125.0392`, `-1.4710`) y una subida (`-69.8749`) |

## 2. `facturacion.aba` — dinero exacto con IVA y divisas

| # | Función | Entradas | Esperado | Por qué |
|---|---|---|---|---|
| 7 | `aplicar_iva` | `1000.00`, tasa `0.16` | `Ok(1160.00)` | `'round(2)` **antes** de `checked` (orden normativo) |
| 8 | `aplicar_iva` | `999999999999.99`, tasa `1.00` | `Err(E0501)` | excede `PrecioUSD` → Result en frontera |
| 9 | `tasa_por_volumen` | `150000.00` | `0.10` | rama ≥ 100000.00[USD] |
| 10 | `tasa_por_volumen` | `100000.00` | `0.10` | **frontera exacta**: `>=` incluye |
| 11 | `tasa_por_volumen` | `50000.00` | `0.12` | rama elsif ≥ 10000.00[USD] |
| 12 | `tasa_por_volumen` | `42.00` | `0.16` | rama else |
| 13 | `convertir_eur_a_usd` | `2500.00`, fx `Fuente(0.912345)` | `2280.86` | `Fuente<T>.valor()` + cancelación `[EUR]·[USD/EUR]` |
| 14 | `convertir_eur_a_usd` | `1.00`, fx `Fuente(0.000005)` | `0.00` | **empate** `0.005` → `half_even` a par (baja) |
| 15 | `cobro_total` | precios `[19.99, 5.00, 0.75]`, cant `[2, 1, 4]` | `Ok(55.66)` | Hadamard+sum = 47.98; bruto `55.6568` → `55.66` |

## 3. `patrones.aba` — patrones de precisión

| # | Función | Entradas | Esperado | Por qué |
|---|---|---|---|---|
| 16 | `mitad` | `101.00` | `50.50` | `'div(2.00, 2, half_even)`, divisor demostrado ≠ 0 |
| 17 | `mitad` | `0.03` | `0.02` | `0.03/2 = 0.015` → empate, mantisa impar **sube** |
| 18 | `mitad_cuota` | `500.00`, tasa `0.16` | `Ok(40.00)` | `checked` + `?` + `'abs` + `'div` en cadena |
| 19 | `mitad_cuota` | `-50.00`, tasa `0.16` | `Err(E0501)` | el `checked` ocurre ANTES de `'abs`: negativo fuera de `MontoUSD`, `?` propaga |
| 20 | `mitad_cuota` | `9999999999.99`, tasa `1.00` | `Err(E0501)` | `BaseUSD` sin cota desborda `MontoUSD` |
| 21 | `vector_columna` | `[1.50, -2.25, 0.00]` | `[1.50; -2.25; 0.00]` | `'transpose` (1×N)→(N×1), escala intacta |
| 22 | `diferencia` | `3.30`, `-1.20` | `4.50` | resta exacta + `'abs` |

## 4. `presupuesto.aba` — supuestos y recorte (M3)

| # | Función | Entradas | Esperado | Por qué |
|---|---|---|---|---|
| 23 | `techo_de_gasto` | `3000000000.00`, `8000000000.00` | `9999999999.99` | `saturate` recorta al rango del destino (registrado con advertencia) |
| 24 | `techo_de_gasto` | `100.00`, `200.00` | `300.00` | sin recorte |
| 25 | `excedente` | `500.00`, `300.00` | `Ok(200.00)` | `assume(delta)`: obligación declarada y cumplida |
| 26 | `excedente` | `100.00`, `300.00` | `Ok(-200.00)` | obligación **incumplida**: `assume` NO chequea en runtime — su descarga es de prueba (`--prove`, M4) |

## 5. Primer módulo real — física + factura en un programa C (M3)

`gen/demo_real.c` enlaza los C de `dinamica` y `facturacion` por la ABI v1
(frontera `export`, un check en la frontera, buffers aportados por el llamador):

| Paso | Llamada ABI | Salida exacta |
|---|---|---|
| fuerzas | `abada_dinamica_calcular_dinamica(masas, 8, 1, acel, 1, 3, out)` | `F[1][x] = 0.0500` |
| trabajo | `abada_dinamica_trabajo_total(colx, 8, 1, distancias, 8, 1)` | `Ok(363.1200000)` |
| factura | `abada_facturacion_cobro_total(precios, 1, 1, cantidades, 1, 1)` | `Ok(421.22)` |

Notas del pipeline: `7.125×0.050 = 0.356250` → empate `half_even` a par →
`0.3562`; el trabajo acumulado `363.1200000` (no `363.125`: el empate anterior
perdió exactamente `0.005`); la factura `421.2192 → 421.22`.

## Cómo reproducir a mano

```bash
cd checker
cargo run --release -- --exec ../examples/facturacion.aba cobro_total '[[19.99, 5.00, 0.75], [2, 1, 4]]'
# → Ok(55.66)

cargo run --release -- --emit-c ../examples/patrones.aba gen
cc -std=c99 gen/patrones.c tu_harness.c -o prueba && ./prueba
```

## Decisiones de semántica runtime fijadas por este corpus (M2)

1. **`checked(x)`**: el rango contra el que se evalúa es el del *tipo destino*
   (interior del `Result<T>` del retorno de la función envolvente); cabe →
   `Ok` con el valor a la escala del destino; no cabe → `Err(E0501)`.
2. **Función `Result` que devuelve valor directo**: ya demostró su rango en
   compila → se reporta como `Ok(valor)` (el checker lo exige por la regla
   §3.7 con `wrapped=false`).
3. **`'round`/`'div`/`'abs` sobre matrices**: elemento a elemento (el checker
   preserva dims; el runtime mapea).
4. **Asignación a `var` con escala declarada mayor**: widening exacto
   materializado como instrucción `Widen` (§3.7) — sin él, el backend C
   re-padearía en cada iteración del bucle (bug cazado por el caso 4/5).
5. **Dims genéricas en runtime**: se ligan de las dimensiones REALES de los
   argumentos matriciales (`DimSource`, *one check at the border*) y pueden
   sobrescribirse con genéricos explícitos de llamada (`f<8>(…)`).
6. **Unidades**: borradas en runtime — el checker las demostró en compila;
   el valor es `(mantisa, escala)` y nada más.


## Golden M4 — universo Approx (tolerancia documentada, RFC-0002 §11)

Módulo: `examples/simstat.aba` (estadística de simulación). Criterio §11:
el tramo EXACTO es bit a bit; el tramo APPROX compara con tolerancia
documentada (los mismos operandos en el mismo orden dan idéntico en la
práctica — el orden de reducción ascendente está espejado — pero el
criterio normativo es la tolerancia).

| # | función | args | oráculo | C99 | criterio |
|---|---------|------|---------|-----|----------|
| 27 | `media` | 8×1 f64 `[1..8]` | `Real64(4.5)` | `4.5` | |Δ| ≤ 1e-12 |
| 28 | `media_f32` | f32 `1.5, 2.5` | `Real32(2.0)` | `2` | |Δ| ≤ 1e-5 |
| 29 | `energia` | 2×1 f64 `[3,4]` (m/s) | `Real64(25)` (v'·v) | `25` | |Δ| ≤ 1e-12 |
| 30 | `normaliza` | f64 `2.5` | `Real64(2.5)` | `2.5` | |Δ| ≤ 1e-12 |
| 31 | `tiempo_a_real` | 8×1 exact `[0.05]` escala 6 | `Real64(0.05)` | `0.05` | |Δ| ≤ 1e-15 |

Vectores de rechazo/fallo documentados (mismo módulo):

| # | función | args | resultado |
|---|---------|------|-----------|
| 32 | `tick_desde_real` | f64 `0.0000005` | `Ok(0.000000)` — half-even al par (0.5 → 0) |
| 33 | `tick_desde_real` | f64 `1e10` | `Err(E0702)` — 14 dígitos > Decimal<12,6> |
| 34 | `resumen` | 1×1 exact `3.141592` | `Ok(6.283184)` — **bit a bit** (tramo Exact) |
| 35 | `resumen` | 1×1 exact `123456789.123456` | `Err(E0702)` — el doble excede 12 dígitos |
| 36 | `normaliza` | f64 `-1.0` | oráculo: `E0710` (dev); C99: `abort()` con "assume: …" |

Notas del corpus M4:

- **Orden de reducción ascendente** (§2.6): `sum` y matmul acumulan desde
  el índice 0; el C espejo (`aba_matsum_f`, `aba_matmul_f`) usa el mismo
  orden — el golden se mantiene idéntico en la práctica y la tolerancia
  cubre el resto.
- **half-even en `exact_checked`**: trunc + half_even espejo exacto entre
  `interp::exact_checked` y `aba_exact_checked` (sin libm: cast `(long
  long)` hacia cero, paridad con `% 2`); E0702 si NaN/Inf o \|m\| ≥ 10^P.
- **--prove**: `assume(0.0f64[s] <= 1.0f64[s])` se DESCARGA (nota
  "assume DESCARGADO por --prove (intervalos exactos)"); `assume(x >=
  0.0f64[s])` queda como obligación kind "cond" (1 de 2 en simstat).
- **Frontera FFI flotante**: `double abada_simstat_tiempo_a_real(const
  aba_i128 *t, int64_t t_rows, int64_t t_cols)`; matrices flotantes como
  `(const double *datos, int64_t rows, int64_t cols)` — misma forma
  aplanada que las exactas.


## M5 — el golden como contrato de optimización (2026-11-27)

A partir de M5, el corpus de aceptación juega un segundo papel: **contrato
de las optimizaciones del IR** (`checker/src/ir/opt.rs`, flag `--opt`).

| # | verificación | criterio |
|---|---|---|
| 37 | diferencial oráculo opt vs no-opt | `show()` idéntico sobre los 5 módulos del corpus (incl. códigos de error) |
| 38 | diferencial C99 opt vs no-opt | salida **bit a bit** idéntica (techo_de_gasto, excedente, aplicar_iva, media) |
| 39 | idempotencia | `listing(optimize(optimize(m))) == listing(optimize(m))` |
| 40 | conservación de trampas | `Call`, `FDiv`, `Assert` jamás eliminados aunque su dst esté muerto |

Los tres bugs cazados por este diferencial en su primera pasada: producto
plegado con escala de suma (750.00 ≠ 7.5000), producto re-alineado tras
escalar (×10⁴), y `Neg` flotante ausente en el intérprete (hueco de M4).

## M6 — linking multi-módulo (2026-11-27)

El corpus crece con una biblioteca real: `examples/statslib.aba` (export:
`duplica`, `media`, `suma4`, `redondeo3`; privada: `compensa`) y su cliente
`examples/cliente.aba` (`import statslib.*;`). La aceptación ya no es un
módulo: es un PROYECTO (descubrir → inyectar firmas → verificar → fusionar).

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 41 | `cliente.pipeline` | f64 `[2.0, 4.0]` | `6` — media(2,4)=3 × duplica(3)=6, cross-module |
| 42 | `cliente.cierra` | exact `1.500, 2.500` | `Ok(2.000)` — Result exacto que llama a la lib |
| 43 | `cliente.triplica` | f64 `[2.0]` | `6` — duplica lib × 3 (el nombre local no sombra) |
| 44 | `cliente.total` | f64 4×1 `[1; 2; 3; 4]` | `10` — MATRIZ flotante cross-module (suma4), dims verificadas en la frontera |
| 45 | llamada a privada | `compensa` desde cliente | `E9990` con hint: "existe en statslib pero NO es accesible: es privada" |
| 46 | ciclo de imports | cicloa → ciclob → cicloa | `E0100` — "ciclo de imports: … ya está en la clausura" |
| 47 | import real ausente | `import fantasma.*;` | `E0100` — "no se encuentra el módulo fantasma (se buscó …/fantasma.aba)" |

Notas del corpus M6:

- **Símbolos C calificados y únicos**: el header del módulo fusionado declara
  `double abada_cliente_statslib_media(double a, double b);` y el C emitido
  enlaza tal cual con un driver externo: `emit_module` adelanta prototipos de
  TODAS las funciones del módulo fusionado (el principal se emite antes que
  sus dependencias).
- **Sombras decididas una vez**: si el principal define el nombre, el checker
  no inyecta la firma externa y el linker no redirige la llamada — resultado
  idéntico en check, IR y C.
- **--opt atraviesa la fusión**: pipeline y total producen lo mismo con y sin
  `--opt` (las llamadas calificadas `statslib.media(…)` son opacas para CSE
  pero conservadas por DCE).

## M7 — la stdlib como ROM (2026-11-27)

`std.*` deja de ser declarativo: `std.money` y `std.si` viven embebidos en
el binario (`checker/stdlib/*.aba` vía `include_str!`). El cliente de
aceptación es `examples/stdcliente.aba`; `facturacion.aba` y `dinamica.aba`
(finalmente) resuelven los imports `std.*` que el corpus M0 dejaron como
placeholders.

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 48 | `stdcliente.compra` | exact `100.00, 0.1600` | `16.00` — aplica_tasa de la ROM, UN redondeo half_even |
| 49 | `stdcliente.cierra_precio` | exact `1.2345` | `1.23` — half_even AL PAR (0.45 → abajo) |
| 50 | `stdcliente.a_mitades` | exact `10.05` | `5.03` — SOMBRA local (ceiling) gana al 5.02 de la stdlib |
| 51 | `stdcliente.desglose` | exact `1.2345` | `2.46` — la suma exige `Decimal<13,2>` DEMOSTRADO por intervalos |
| 52 | tasa sin acotar | llamador sin `where [0,1]` | `E0501` — la cláusula where ENCADENA entre módulos |
| 53 | C fusionado con la ROM | driver gcc | `123 1600` **bit a bit** (centavos y tasa) |

Notas del corpus M7:

- **E0100 para std desconocido**: `import std.futuro.*;` → "el módulo no
  existe en la stdlib embebida (registrados: std.money, std.si)".
- **La ROM viaja en el binario**: `stdlib://std.money.aba` es la etiqueta
  del módulo en los diagnósticos; añadir módulo = archivo + fila en
  `app::stdlib::lookup`.
- **Borde demostrado**: `centavos(99999999.9999) → 100000000.00` — el
  outward rounding cabe en `Decimal<12,2>` y el checker lo prueba.

## M8 — genéricos cross-módulo con cotas contrastadas (2026-11-27)

M6 escondía los exports genéricos (E9990). M8 los inyecta con su cota,
liga C por unificación con las dims reales y CONTRASTA la cota en cada
llamada — el cierre de soundness vale también intra-módulo.

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 54 | `cliente.totalN` (genérico flotante de statslib) | f64 3×1 `[1; 2; 3]` | `6` — C=3 ligado por unificación; C99: `totalN(datos, 3, 1)` → `6` |
| 55 | `cliente.totalE` (genérico EXACTO de statslib) | exact 3×1 `1.500, 2.500, 3.000` | `7.000` — acumulador `Decimal<14,3>` demostrado |
| 56 | `stdcliente.total_partes` (genérica de la ROM) | exact 3×1 `10.00, 20.00, 30.00` | `60.00` — `std.money.sumatoria` liga igual que un hermano de disco |
| 57 | ligadura que viola la cota | 20 filas vs `1..16` | `E0402` — "la ligadura C=20 viola la cota declarada 1..16 de sumaN" |

Notas del corpus M8:

- **Soundness que faltaba**: antes NADA contrastaba las cotas del callee
  con la ligadura — un llamador con cota 1..32 podía pasar C=20 a un
  callee que solo probó 1..16. Ahora: concreto → punto; simbólico →
  subsumpción de cotas (`E0402` si el llamador no acota).
- **Hueco flotante cerrado**: `assignable_fval` comparaba dims por
  igualdad y rechazaba `Matrix<3,1>` vs `Matrix<C,1>` — las matrices
  flotantes nunca habían ligado un genérico (el corpus solo pasaba
  genéricos simbólicos del mismo nombre).
- **Alias NO cruzan módulos**: `Medida` del cliente es SU alias,
  estructuralmente idéntico al de statslib — M6 inyecta firmas, no tipos.

## M9 — stdlib v2: std.stat y std.si (2026-11-27)

La ROM crece a 3 módulos. Los consumidores viven en `examples/stdcliente.aba`
(imports `std.money.*`, `std.si.*`, `std.stat.*`).

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 58 | `stdcliente.media_muestras` (genérica de la ROM) | f64 4×1 `[1; 2; 3; 4]`, n=4 | `2.5` — conteo dimensionless: `[s]/[]=[s]` por álgebra |
| 59 | `stdcliente.dispersion` (varianza `E[x²]−m²`) | f64 4×1, n=4 | `1.25` — matmul ascendente, resultado `[s^2]` |
| 60 | `stdcliente.cierra_media` (media EXACTA) | exact 4×1 `1..4.000000`, n=4 | `2.500000` — divisor demostrado POR TIPO (`where 1..999`) |
| 61 | `stdcliente.escala_kilo` / `escala_micro` | exact `12.34` | `12340.00` / `0.00001234` — ÷10⁶ con escala 8: exacto |
| 62 | n sin acotar en media_exacta | `N2 = Decimal<3,0>` sin where | `E0501` — el Conteo [1,999] ENCADENA al llamador (M7) |
| 63 | genérico de std.stat contrastado | 100 filas vs `1..64` | `E0402` — "la ligadura C=100 viola la cota declarada 1..64" |

Notas del corpus M9:

- **El retorno honesto**: `media_exacta` retorna `Decimal<13,6>` porque
  con n=1 la media ES la suma completa (8 × 10⁶/10⁶ → 13 dígitos) — el
  checker lo demostró y el tipo lo declara.
- **C enlaza la ROM v2**: `abada_stdcliente_media_muestras(datos, 4, 1,
  4.0)` → `2.5` y `abada_stdcliente_std_si_kilo(1234)` → mantisa
  `1234000` (12340.00 a escala 2), bit a bit con el oráculo.
- **Limitación documentada**: las unidades de la stdlib son CONCRETAS
  (`[s]`) — para `[m]` u otra unidad el llamador compone en su módulo;
  la generalización (params `[*]` transparentes a unidades) es candidato
  M10, igual que la conversión Dim→valor para el conteo.

## M10 — parámetros `[*]` transparentes a unidades (2026-11-27)

`Approx64[*]` (y `[*^2]`) declaran unidad comodín: el cuerpo se verifica
SIMBÓLICAMENTE con la álgebra existente y la unidad concreta del
argumento liga `*` en cada llamada. `std.stat.media/varianza` pasan de
`[s]` monomórfico a `[*]`.

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 64 | `stdcliente.media_muestras` (`[*]` ligada a `[s]`) | f64 4×1 `[1;2;3;4]`, n=4 | `2.5` — retorno `Approx64[s]` |
| 65 | `stdcliente.media_metros` (la MISMA ROM, ligada a `[m]`) | f64 3×1 `[10;20;30]`, n=3 | `20` — retorno `Approx64[m]`, función SIN copiar |
| 66 | `stdcliente.dispersion_metros` (varianza `[*^2]→[m^2]`) | f64 3×1 `[1;2;3]`, n=3 | `0.666666666666667` — la POTENCIA de la ligadura viaja |
| 67 | mezcla de unidades | callee `[*]`→ligada `[m]`, ret declarado `[s]` | `E0301` — "m ≠ s": la instanciación no esconde mezclas |

Notas del corpus M10:

- **Cuerpo simbólico ANTES de la ligadura**: media/varianza con `[*]`
  verifican en su módulo SIN unidad concreta (`[*]/[]=[*]`,
  `[*]·[*]=[*^2]`) — el comodín es un exponente más del `UnitVector`.
- **IR/ABI idénticos**: las unidades se borran tras el checker;
  `media_muestras` y `media_metros` llaman a la misma
  `std.stat.media` calificada (un símbolo C, cero monomorfización de
  código).
- **Alcance**: solo universo Approx; `media_exacta` sigue `[s]`
  (Decimal con unidad implica escala y ABI — v0.5).

## M11 — Dim→valor: rows/cols (2026-11-27)

La dimensión REAL se materializa como Decimal exacto con intervalo
`[1,hi]` demostrado por la cota. **Los vectores 58–59 y 65–66 EVOLUCIONAN:
el conteo `n` explícito desaparece de `std.stat`** (la restricción
artificial que M9 documentó).

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 68 | `stdcliente.media_muestras` (sin n) | f64 4×1 `[1;2;3;4]` | `2.5` — el conteo es `rows(v)`; C99: `(datos, 4, 1)` |
| 69 | `stdcliente.cierra_media` (sin n) | exact 4×1 `1..4.000000` | `2.500000` — `sum'div(rows(v),…)` con 0 ∉ [1,8] DEMOSTRADO |
| 70 | `stdcliente.media_metros` ([*]+rows) | f64 3×1 `[10;20;30]` | `20` — M10+M11 combinados |
| 71 | `rows`/`cols` de dim literal | `Matrix<4,1>` / `Matrix<1,4>` | `4` / `4` — intervalo puntual [4,4] |

Notas del corpus M11:

- **La demostración vive en la cota**: `Dim in 1..8` ⇒ `rows(v) ∈ [1,8]`
  ⇒ 0 ∉ intervalo ⇒ `'div` sin checked. Con dim literal, el intervalo es
  puntual (`[4,4]`).
- **Ops muertos resucitados**: `RowsOf`/`ColsOf` estaban en el IR desde
  M2 sin productor; M11 los genera y el listing muestra `rows(v0)`.
- **API v4**: `media<C in 1..64>(v)`, `varianza<C in 1..64>(v)`,
  `media_exacta<C in 1..8>(v)` — sin parámetro artificial; el tipo
  `Conteo` de la ROM desaparece.

## M12 — CStr: cadenas de frontera (2026-11-27)

`CStr` (O-5, el último punto abierto de RFC-0003): el ABI C HABLA. La
motivación original era `aba_error_message` — que la frontera reporte el
E-code con el título canónico sin que el anfitrión lea la RFC.

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 72 | `version() -> CStr` | retorno de literal | `stdcliente v0.4 (ROM: money+stat+si)` — interp `Val::Str` y C `const char *` |
| 73 | escapes del lexer | `"hola\t\"mundo\"\n"` | tab/comillas/newline intactos en el oráculo; el C emite escapado (`c_escape`) |
| 74 | literal → no-CStr | `return "hola"` a `Decimal<12,2>`; `let x : Decimal<12,2> = "hola"` | `E0301` — "solo asigna/retorna a CStr" |
| 75 | parámetro CStr | `function f(s : CStr) -> …` | `E9990` — "la cadena de frontera solo como RETORNO" (al construir la firma) |
| 76 | valor → CStr | `let s : CStr = n;` con n Decimal | `E0301` — el literal es la única fuente |
| 77 | el catálogo viaja | `abada_{mod}_error_message(501)` y `(4242)` | `intervalo fuera del rango del destino` / `error desconocido` (fallback) |
| 78 | dos módulos enlazados | moda.c + modb.c + driver | SIN colisión de símbolos — catálogo calificado `abada_{mod}_error_message` |

Notas del corpus M12:

- **Alcance honesto**: SOLO literales inmutables y SOLO hacia afuera
  (retorno y locales `let`/`var`); sin `std.text` ni concatenación — la
  alternativa de engordar la ROM queda documentada y se rechaza por ahora.
- El listing muestra `fn version() -> cstr` y el texto crudo del literal;
  cadena sin cerrar o escape desconocido → `E0900` en el lexer.
- El driver generado imprime el retorno con `fputs` (sin comillas ni
  newline añadidos).

Suite: 228 tests verdes (m12 añade 14).

## M13 — `x'mod(m)`: módulo Ada exacto (2026-11-27)

O-4 cerrado: el residuo de los tramos financieros existe, es EXACTO y
su intervalo demostrado alimenta al resto del checker. Signo del
divisor (Ada), sin redondeo ni modo; escala resultado = máx(F_x, F_m).

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 79 | `stdcliente.residuo` | exact 1234.56 (mantisa 123456) | `34.56` — 12 tramos de 100.00 y sobra 34.56; intervalo `[0, 100.00]` demuestra el retorno |
| 80 | identidades Ada | `(-7)'mod(3)`, `(-7)'mod(-3)`, `7'mod(-3)`, `7'mod(3)` | `2`, `-1`, `-2`, `1` — el signo SIEMPRE lo pone el divisor |
| 81 | escala máxima alineada | `100.05'mod(0.5000)` | `0.0500` — F_out = máx(2,4) = 4, padding exacto |
| 82 | soundness del intervalo | residuo como divisor de `'div`; divisor `where -5..5` | `E0601` ×2 — el residuo PUEDE ser 0 y la cota cruzada no demuestra; `checked` → `Ok(-0.95)` con intervalo conservador |

Notas del corpus M13:

- **El intervalo es honesto**: `[0, hi_m]` incluye al 0 porque el
  residuo puede SER 0 — exactamente lo que hace que un `'div` cuyo
  divisor es un residuo vuelva a pedir demostración.
- **Gotcha de precedencia (§5)**: `-7'mod(3)` es `-(7'mod(3))` — el
  unario (nivel 2) va detrás del postfix (nivel 1); las identidades se
  escriben `(-7)'mod(3)`.
- **DCE sin trampa**: `Ins::Mod` puede abortar (E0601 en runtime) y por
  eso NO entra a la lista blanca de puras de M5.
- El C emite `aba_imod` (cociente trunc + corrección de signo) en el
  preamble; el ABI Exact devuelve la mantisa a la escala del retorno.

Suite: 241 tests verdes (m13 añade 13).

## M14 — Biblioteca matemática mínima: dot/sum_axis/math Approx (2026-11-27)

Deuda de spec cerrada (`dot`/`sum_axis` existían SOLO en el texto de §2)
y el universo flotante deja de ser un flotante mudo: con transcendentes y
`'abs`. El vector 83 documenta algo único: el intervalo del producto
CORRIGE la firma que el programador escribió.

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 83 | `dot` exacto con unidades | 3×1 `[1.00,2.00,3.00]ᵀ[m]` · `[4.00,5.00,6.00]ᵀ[m]` | `32.0000` en `[m²]` — y el checker DICTA el retorno `Decimal<13,4>` (±299999400.0003 no cabe en 12 dígitos) |
| 84 | `sum_axis` ambos ejes | 2×3 `[1..6]` | eje 1 → columna `[6; 15]` → `[2,1]=15.00`; eje 0 → fila `[5, 7, 9]` → `[1,3]=9.00` |
| 85 | `sqrt` con unidad par | `sqrt(25.0f64[m^2])` | `5` en `[m]` — los exponentes se DIVIDEN; impar → `E0402` |
| 86 | identidad trigonométrica | `sin²x + cos²x`, x=1.0f64 | `≈1` (tol 1e-12) — `exp/ln/sin/cos` exigen dimensionless (`E0301` con unidades) |
| 87 | fronteras de la math | `sqrt(16)` exacto; dot 3×1 vs 1×3 | `E9990` ("el Exact no tiene transcendentes") / `E0401` |

Notas del corpus M14:

- **El intervalo corrige la firma**: el dot de `Decimal<6,2>` produce
  `Decimal<13,4>` DEMOSTRADO — el vector 83 es la primera vez que el
  corpus documenta una firma que el checker IMPUSO (no el autor).
- **`dot` no tiene IR propio**: es azúcar (Hadamard + `sum`); `sum_axis`
  sí (`Ins::SumAxis` + `aba_matsumaxis` en C).
- **Lección del emisor**: `mat_dims_expr` necesita brazo para CUALQUIER
  instrucción productora de matrices — sin él, el emisor salta la función
  silenciosamente (capturado por el e2e de m14).
- **El C usa `<math.h>`**: el anfitrión enlaza con `-lm` (documentado en
  m14 e2e). El listing muestra `sqrt(v0)`; `ln` es `log` en C.
- **`map` postergado EXPLÍCITO**: exige funciones de primera clase — el
  checker lo dice por su nombre (E9990 con nota).

Suite: 253 tests verdes (m14 añade 12).

## M15 — Iteración honesta: `while` con presupuesto y `M[i, j] := x` (2026-11-27)

El checker deja de exigir conteo demostrable para repetir: `while` con la
terminación como OBLIGACIÓN (R7) y presupuesto MAX_ITER = 1 000 000 en el
IR (φ del contador + `Assert` en la cabecera — espejo del `for`). "While
true" ya no es un programa que cuelga: es `E0710` demostrable en la
iteración 1 000 001. Y la escritura EN SITIO destranca los swaps (mediana
M17): `M[i, j] := x` sobre buffers LOCALES — el checker rechaza escribir
sobre alias (asignar un parámetro u otra matriz comparte memoria en C).

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 88 | `while` honesto + obligación en manifiesto | `suma`: `while k < 10.0` con `assume(acc + 1)`/`assume(k + 1)` | `10` — y SIN los `assume` el peor caso (acc al tope + 1) es `E0501`: el manifiesto OBLIGA al envoltorio explícito |
| 89 | presupuesto de terminación | `while true` | `error de runtime: E0710` en la iteración 1 000 001 — nada itera para jamás |
| 90 | reversa con swaps en sitio | `v = [1..4]ᵀ`, 2 swaps `M[i,j] := x` | `[4.00; 3.00; 2.00; 1.00]` — idéntico oráculo↔C (e2e gcc: `suma=10`, `rev=400 300 200 100`) |

Notas del corpus M15:

- **El peor caso ES la cabecera**: sin conteo demostrable no hay
  estrechamiento post-bucle — la verificación usa el RANGO DECLARADO de
  los `var` mutables; el acumulador que crece exige `assume` (R7) y el
  manifiesto nombra la obligación (kind "terminación").
- **Alias prohibido en escritura**: `var v2 := v` (parámetro) comparte
  buffer en C — SetIndex exige almacenamiento LOCAL (init con literal de
  matriz; copia elemental si se necesita una matriz nueva). Limitación
  honesta: índices dinámicos `lit ± var-de-bucle` en escritura → M16.
- **IR y C**: el listing muestra la cabecera del `while` (`v2 ≤ v4`,
  `assert v7`) y la escritura `M[v1, v2] := v3`; el C emite el cast del
  buffer local y `aba_abort` de límites (E0403 en el intérprete).

Suite: 266 tests verdes (m15 añade 13).

## M16 — `std.linalg` exacta: el `Result` alcanza a las MATRICES (2026-11-27)

`solve(A, b)` (ROM `std.linalg`, genérica `C : Dim in 1..8`) resuelve A·x = b
por Gauss-Jordan EXACTO sobre `Decimal<12,6>` con cada `'div` envuelto en
`checked(...)`. Una matriz singular produce `Err(E0601)` del `Result` —
NUNCA un aborto: el llamador decide. Y el `?` CRUZA MÓDULOS: el cliente
`return solve(A, b)?` propaga el Err de la ROM al SUYO.

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 91 | `solve` Gauss-Jordan exacto (ROM) | A=[[2,1],[1,3]], b=[5,10] (Decimal<12,6>) | `Ok([1.000000; 3.000000])` — tres `'div` por pivote, todos en `checked` |
| 92 | singular → Err, NO abort | A=[[1,2],[2,4]], b=[3,6] | `Err(E0601)` del Result — el pivote P[2,2] queda 0 tras la eliminación |
| 93 | `?` cruza módulos (cliente → ROM) | `return solve(A, b)?` | `Ok([1.000000; 3.000000])` / `Err(E0601)` — el Result de la ROM viaja al del cliente |
| 94 | copia por valor de matrices (M16) | `var y = v; y[1,1] := 9.00; return checked(y)` | `Ok([9.00; 2.00])` con el parámetro INTACTO (`aba_copy_mat`) |
| 95 | e2e gcc: singular SIN abort en C | cliente+ROM fusionados, gcc real | `sis=[1.000000, 3.000000]` + `sing=Err(601)` — `aba_res f(…, out)`, guardas por divisor |

Notas del corpus M16:

- **El `checked` usa el TIPO DECLARADO del destino**: `var f :
  Decimal<12,8>` dentro del Gauss estrecha con ±9999.99999999 aunque el
  retorno sea `Decimal<8,4>` — con el rango del retorno (semántica M3)
  el paso salía E0501. El x=5.00 → `checked(x + 1000)?` a
  `Decimal<4,2>` da `Err(E0501)` (cabe en el retorno ±9999.99, NO en f).
- **φ de matrices dentro de `if`**: con un bucle anidado en la rama, el
  predecesor real del bloque de unión es la SALIDA del bucle (no el
  bloque de entrada de la rama) — sin esto, `E9990 φ sin arista`.
- **ONE CHECK AT THE BORDER también al ENTRAR**: el harness `--exec`
  pasa literales a escala 0 y el intérprete los alinea a la escala
  declarada del parámetro — el Gauss con argumentos reales exigía
  alinear los elementos de matriz (el probe con literales internos lo
  ocultaba).
- **ROM genérica**: bucles anidados 3 niveles (`for k/i/j`) + `if i /= k`
  con bucle DENTRO — las matrices mutadas por el bucle interno participan
  en la φ-fusión como en los bucles (escritura en sitio, buffer privado
  por tmp vía CopyMat).
- **C**: `mat_dims_expr` gana brazos param y φ; el ABI ResMat entrega el
  payload por `out` y el canal Err por el retorno; el div pelado que
  alimenta a un `checked` NO se emite (el guard recomputa con `err=601`).

Suite: 282 tests verdes (m16 añade 15).

## M17 — Raíz EXACTA demostrada + estadística de orden (2026-11-27)

La joya del roadmap: `x'sqrt(F, modo)` computa el sqrt CORRECTAMENTE
redondeado sobre Exact SIN flotantes — N = x·10^(2F) exacto, r = ⌊√N⌋ por
búsqueda binaria, y el umbral entero **N ≥ r²+r+1** decide el redondeo SIN
empates ((r+½)² = r²+r+¼ jamás es entero). La comparación entera ES la
demostración del intervalo que ENCIERRA (r² ≤ N < (r+1)²). Y la mediana
ORDENA: selección con swaps en sitio (M15) sobre copia por valor (M16).

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 96 | mediana par con orden por selección | v = [4; 1; 3; 2]ᵀ (Decimal<12,6>, ROM std.stat) | `Ok(2.500000)` — el par central se promedia con `'div(2)` demostrado; el parámetro queda `[4; 1; 3; 2]` INTACTO (copia M16) |
| 97 | min/max de un pase | misma v | `Ok(1.000000)` / `Ok(3.000000)` (`extremos` → 3.000000) |
| 98 | raíz exacta irracional por modo | `2.000000'sqrt(6, half_even)` | `1.414214`; floor `1.4142`; ceiling `1.4143` — matricial `[4; 9] → [2; 3]` |
| 99 | RMS EXACTO (la joya) | v = [1,2,3,4]: `dot(v,v)'abs` = 30, `'div(rows(v))` = 7.5 (divisor demostrado), `'sqrt(6)` | `Ok(2.738613)` — cero flotantes de punta a punta |
| 100 | e2e gcc M17 | cliente+ROM fusionados (analisis + m17a) | `raiz2=1.414214`, `pisos=1.4142 techos=1.4143`, `mediana=2.500000` — bit a bit con el oráculo |

Notas del corpus M17:

- **La demostración cabe en una comparación**: √n ≥ r+½ ⟺ n ≥ r²+r+1
  para n, r ENTEROS (sin empates) — el checker registra la nota
  "'sqrt — raíz correctamente redondeada DEMOSTRADA por comparación
  entera r²+r" en el manifiesto.
- **Precondiciones demostradas**: x ≥ 0 (E0602 — código NUEVO del
  catálogo), 2F ≥ escala(x) (E0203 — si no, la raíz correctamente
  redondeada NO es computable por bracket entero), exponentes de unidad
  PARES (E0402, [m²]→[m]).
- **Índices GENERALES**: la mediana usa `pos` (var con intervalo [1, C]
  demostrado) y `mid+1` como índices — cualquier expresión Exact con
  intervalo entero ⊆ [1, dim] indexa; IR `Ins::ToInt` (Dec escala-0 →
  int64); el runtime conserva E0403 de límites reales. Con dims
  CONCRETAS rows(M) es constante; con dim GENÉRICA el intervalo cruza
  fracciones → E0403 estático ("índice no entero").
- **El intervalo del producto no rastrea identidad**: dot(v,v) "puede
  ser negativo" para el propagador — `'abs` es SOUND (|Σx²| = Σx²) y
  documenta la no-negatividad. Candidato v0.5: análisis de identidad de
  expresiones (x·x → [0, m²]).
- **C**: `aba_isqrt` por búsqueda binaria en u128 con `hi` acotado a
  10^19 (el presupuesto garantiza n < 10^38 — mid² ≤ 10^38 cabe en
  u128); la primera versión con guard `mid ≤ 2³²` era al revés y
  devolvía 2³² (capturado por el e2e).

Suite: 296 tests verdes (m17 añade 14).

## M18 — Math flotante COMPLETA + tooling (2026-11-27)

`tan/asin/acos` y `atan2/pow/hypot` — la familia Approx queda completa.
Las reglas honestas: atan2/pow exigen dimensionless (el radián es
adimensional en SI — los ángulos van SIN unidad); hypot exige catetos
HOMOGÉNEOS y comparte su unidad. Y el tooling del prototipo: `--emit-json`
(espejo JSON del listing, crate sin dependencias) y `--bench` (ns/iter del
oráculo).

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 101 | hypot homogénea con unidades | `hypot(3[m], 4[m])` (geo.aba `distancia_2d`) | `Ok(5.000000)` — catetos [m] y [m]; [m] vs [s] → E0301 "unidades IGUALES" |
| 102 | identidad pitagórica estabilizada | `radio=2[m]`, `ang=π/6`: `hypot(r·sin(ang), r·cos(ang))` | `Ok(2.000000)` — hypot ESTABILIZA (no acumula el error de sin²+cos²) |
| 103 | atan2 + tan idempotentes | `atan2(1,1)` → `0.785398`; `tan(de eso)` a 8 decimales | `Ok(0.785398)` / `Ok(1.00000000)` — la inexactitud (~1e-16) queda por debajo del octavo decimal |
| 104 | CRUZ DE UNIVERSOS | `pow(7.5, 0.5)` flotante vs `'sqrt` EXACTA (M17) del RMS de [1,2,3,4] | AMBOS → `2.738613` — dos universos, UNA respuesta |
| 105 | e2e gcc M18 | geo.c compilado con `-lm`, driver con doubles | `dist=5.000000`, `raiz=2.738613`, `azimut=0.785398`, `cuarto=0.785398` — bit a bit con el oráculo |

Notas del corpus M18:

- **`Ins::MathFn2`** (IR nuevo): 9=atan2 10=pow 11=hypot — pasa por los
  helpers dst()/srcs(), listing, intérprete (`atan2/powf/hypot` de Rust)
  y C (libm con sufijo `f` SOLO si ambos argumentos son F32; la mezcla
  promociona a f64 — la llamada es frontera de promoción explícita).
- **La frontera del oráculo aprendió flotantes**: `--exec` con literales
  Exact sobre parámetros Approx64/32 convierte al f64 MÁS CERCANO (el
  mismo redondeo de `approx()`: texto decimal → parse f64).
- **`--emit-json`**: espejo del listing en JSON escrito a mano (el crate
  sigue SIN dependencias) — estructura el SSA, no lo reinterpreta.
- **`--bench`**: ns/iter con warmup — para COMPARAR versiones del
  checker, no para certificar números absolutos (honestidad de método).
- **atan2(1,1) + tan → 1.00000000**: el f64 de π/4 arrastra ~1e-16 —
  la honestidad de la coma flotante es que el error EXISTE aunque el
  redondeo lo esconda.

Suite: 310 tests verdes (m18 añade 14).

## M19 — Raíz N-ésima EXACTA + INVERSA + fix P3-Mul (2026-11-27)

La GENERALIZACIÓN del umbral de M17 sin empates por PARIDAD: rⁿ y
(r+1)ⁿ son powers de enteros consecutivos → su suma es IMPAR; 2N es
PAR → 2N = rⁿ+(r+1)ⁿ es IMPOSIBLE. Y la INVERSA exacta por
Gauss-Jordan sobre [A | I] — con el cruce de caminos contra solve.

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 106 | raíces N-ésimas exactas | `27'nroot(3,6)` / `2.0'nroot(3,6)` / `16'nroot(4,6)` / matriz `[8;27]` | `3.000000` / `1.259921` (floor `1.2599`, ceiling `1.2600`) / `2.000000` / `[2;3]` elementwise |
| 107 | unidades y precondiciones | `125[m^6]'nroot(3,6)`; x=−27 → E0602; escala 7 > nF=6 → E0203; n=1 → E9990; [m^5] n=3 → E0402 | `5.000000` con unidad [m²]; los cuatro diagnósticos con su mensaje |
| 108 | INVERSA + cruce de caminos | A=[[2,1];[1,3]], f=[3;5] (mecanica.aba) | `por_inversa` = `por_solve` = `Ok([0.800000; 1.400000])`; singular [[1,2];[2,4]] → `Err(E0601)` NUNCA abort |
| 109 | período del péndulo + P3-Mul | q=0.102041[s²]: `2π·√q` con 'sqrt M17 sobre [s²]→[s]; y `2.0·x[m]` | `2.007094[s]`; el literal es COEFICIENTE: unidad [m], NO [m²] (regresión descubierta por el cliente — adopt_flex solo en Add/Sub/comparaciones) |
| 110 | e2e gcc M19 | mecanica.c con ROM fusionada | `lado=2.000000`, `x=0.800000;1.400000`, `sing=err` — bit a bit con el oráculo |

Notas del corpus M19:

- **La paridad ES la demostración**: (r)³ y (r+1)³ tienen paridades
  opuestas para TODO r — la suma es impar, 2N es par → sin empates por
  construcción, para cualquier grado n ≥ 2.
- **Overflow = decisión**: si (r+1)ⁿ desborda u128 (grados grandes con
  N pequeño), entonces (r+1)ⁿ > 2N seguro → redondea al piso; el mismo
  argumento cubre la suma desbordada. `checked_pow` convierte el
  desborde en "demasiado grande" — correcto para la búsqueda binaria.
- **La inversa reutiliza el mecanismo M16 completo**: pivote en
  `checked` (singular → E0601), crecimiento geométrico → E0501, copia
  por valor (M16) y SetIndex (M15) para construir la identidad.
- **P3-Mul era un bug de SEMÁNTICA con el contrato ya escrito**: el
  comentario del código decía "en Mul/Div el literal es un escalar
  adimensional" y `adopt_flex` lo violaba (2.0·x[m] = [m²]). El cliente
  mecanica lo destapó: el período multiplicaba 2π por [s].

Suite: 323 tests verdes (m19 añade 13).

## M20 — Autovalores por Jacobi cíclico EXACTO (post-MVP, 2026-11-27)

Primer hito tras el MVP, bajo la REGLA PERMANENTE: commit real +
re-empaquetado + Drive. `std.linalg.jacobi` diagonaliza matrices
SIMÉTRICAS con rotaciones construidas por la raíz EXACTA de M17 —
la demostración de M17 se convierte en Álgebra Lineal.

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 111 | Jacobi 2×2 | A = [[4, 1]; [1, 3]] (eigen.aba `lambda_2x2`) | `Ok([4.61803398, 0; 0, 2.38196602])` — λ = (7±√5)/2 con ±1 ulp de redondeo honesto (8 barridos half_even a escala 8); fuera-de-diagonal EXACTAMENTE 0 |
| 112 | guard de pares nulos | D = [[2, 0]; [0, 3]] (`lambda_diagonal`) | la diagonal pasa INTACTA — la rama de rotación (con su divisor checked) NUNCA se ejecuta |
| 113 | 3×3 con bloque acoplado | [[2, 0.5, 0]; [0.5, 3, 0]; [0, 0, 6]] | `1.79289322 / 3.20710678 / 6.00000000` — λ = (5±√2)/2 del bloque + el aislado |
| 114 | traza preservada | `traza_preservada` (λ1+λ2) | `Ok(7.00000000)` EXACTO — invariante de la similitud ortogonal |
| 115 | e2e gcc M20 | eigen.c (ABI ResMat: `aba_res f(aba_i128 * out)`) | `l2=[4.61803398;0;0;2.38196602]`, `diag=[2;0;0;3]`, `traza=7.00000000` — bit a bit con el oráculo |

Notas del corpus M20:

- **La fricción produjo el diseño**: un `Matrix<C, 1>` genérico NO es
  inicializable desde A (E0401 — no hay literal C×1) → jacobi retorna
  P = Jᵀ·A·J COMPLETA: la diagonal son los autovalores y el
  fuera-de-diagonal residual es la estimación de convergencia — visible
  para el llamador, no escondida.
- **'abs dos veces**: el intervalo de th² NO rastrea identidad de
  expresiones (M17) — `(th*th)'abs` es sound y documenta th² ≥ 0.
- **El orden de λ depende del signo de θ**: θ = (a_qq−a_pp)/(2a_pq);
  θ<0 → λ grande en el slot p, θ>0 → en el slot q. Los vectores GOLDEN
  fijan ambos casos ([[4,1],[1,3]] con θ=−0.5 vs [[1,1],[1,2]] con θ=+0.5).
- **Honestidad**: exige A simétrica (el llamador); 8 barridos fijos
  (sin convergencia temprana); AUTOVECTORES → v0.5.

Suite: 330 tests verdes (m20 añade 7).

## M21 — Autovectores por acumulación de rotaciones (post-MVP, 2026-11-27)

`std.linalg.jacobi_eigen` completa la tríada solve/inversa/jacobi:
V = I (truco de inversa) y cada rotación se post-multiplica
(V ← V·J). Las COLUMNAS de V son los autovectores, alineados con
la diagonal de jacobi(A) por la MISMA secuencia determinista.

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 116 | autovectores 2×2 | A = [[4, 1]; [1, 3]] (θ = −0.5) | `Ok([0.85065081, −0.52573111; 0.52573111, 0.85065081])` — el par clásico [0.850651, 0.525731] y su ortogonal |
| 117 | diagonal → V = I | D = [[2, 0]; [0, 3]] | `Ok([1, 0; 0, 1])` EXACTA — el guard salta las rotaciones: autovectores canónicos |
| 118 | Stieltjes θ = +1 (ROM directa) | [[1, 1]; [1, 2]] | `Ok([0.85065081, 0.52573111; −0.52573111, 0.85065081])` — espejo del caso θ<0 (el signo de θ reparte las columnas) |
| 119 | ortonormalidad EXACTA | ‖col1‖² + ‖col2‖² (cliente `ortonormalidad`) | `Ok(2.00000000)` — producto de ortogonales; el redondeo half_even arrastra ±ulp, NO deriva de base |
| 120 | e2e gcc M21 | eigen.c con formateador CON signo | `v=[0.85065081;−0.52573111;0.52573111;0.85065081]`, `d=[1;0;0;1]`, `orto=2.00000000` — bit a bit con el oráculo |

Notas del corpus M21:

- **El truco de inversa se consolida como PATRÓN**: la identidad
  genérica C×C se construye con lenguaje existente — copia para
  heredar el tipo + SetIndex. Sin E0401, sin builtins nuevos.
- **Pareo por posición**: jacobi y jacobi_eigen recorren la MISMA
  secuencia determinista → la col k de V ↔ la entrada k de la
  diagonal de jacobi(A). Documentado en el contrato de la ROM.
- **±ulp vs deriva**: cada paso redondea half_even a escala 8 — la
  ortonormalidad sale EXACTA (= 2) porque el error no se acumula
  direccionalmente. La honestidad decimal del universo Exact.
- **e2e con signo**: el formateador C del driver ahora imprime el
  signo de la mantisa (el vec tenía −0.52573111 — el driver de M20
  no lo manejaba y no se había notado: todos los vectores GOLDEN
  previos eran positivos).

Suite: 337 tests verdes (m21 añade 7).

## M22 — Percentiles y moda: estadística de orden completa (post-MVP, 2026-11-27)

`std.stat` completa la deuda de M17: `ordena` (selección privada,
espejo de mediana) + `percentil` (nearest-rank con el contrato en el
TIPO) + `moda` (rachas del ordenado). El índice ⌈p·n/100⌉ queda
DEMOSTRADO por la imagen del modo ('div ceiling MODE-AWARE).

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 121 | p25 nearest-rank | v = [3; 1; 2; 4; 2], p = 25 | `2.000000` — ⌈25·5/100⌉ = ⌈1.25⌉ = 2 → S[2] = 2 |
| 122 | p50 SIEMPRE techa | p = 50 | `2.000000` — ⌈2.5⌉ = 3 → S[3] = 2 (el nearest-rank no interpola) |
| 123 | p99 toca el máximo | p = 99 | `4.000000` — ⌈4.95⌉ = 5 → S[5] = 4 |
| 124 | p1 es el mínimo | p = 1 | `1.000000` — ⌈0.05⌉ = 1: el caso que el intervalo mode-blind hundía a 0 |
| 125 | moda + empate al menor | v = [3; 1; 2; 4; 2]; ROM directa [7; 7; 2; 9; 9] | `2.000000` (la racha de 2) y `7.000000` (empate 7/9 → el PRIMER modal) |
| 126 | moda todos distintos | v = [9; 5; 7] | `5.000000` — el MENOR: sin el fix del guard habría sido 7 |
| 127 | e2e gcc M22 | estadistica.c, escalares planos escala 6 | `p25=2.000000 p50=2.000000 p99=4.000000 p1=1.000000 moda=2.000000 dist=5.000000 sing=42.000000` — bit a bit con el oráculo |

Notas del corpus M22:

- **El contrato vive en el TIPO (M4)**: `type RangoPct = Decimal<2, 0>
  where 1 .. 99` — llamar `percentil(v, 0)` es E0501 EN LA LLAMADA
  (la negativa del test tiene el span en el return del cliente). Sin
  clamps: un min/max por identidad 'abs NO es demostrable (el
  propagador pierde la correlación entre sumando y |diferencia| — el
  intervalo del mínimo llegaba a −480 → E0403 en el subíndice).
- **'div MODE-AWARE (fix de checker, espejo de 'sqrt M17)**: el
  intervalo era [⌊lo⌋, ⌈hi⌉] de TODOS los modos — sound, pero no
  demostraba techos (⌈0.01⌉ = 1 caía a ⌊0.01⌋ = 0; y el HI flojo
  ⌈6335/100⌉ = 64 > 63 rompía la identidad de rescate). Ahora la
  imagen del modo sobre cada combo es exacta y sound por monotonía:
  con pc ∈ [1, 6336] el índice queda [⌈1/100⌉, ⌈6336/100⌉] = [1, 64]
  puro. La identidad entera ⌈x/y⌉ = ⌊(x−1)/y⌋+1 queda documentada
  como vía de rescate para un solo redondeo floor.
- **E0402: dims ≤ 64**: el alcance lineal v0.1 limita las dimensiones —
  la vía "C ≤ 65 para que el HI flojo quepa" es ILEGAL; la demostración
  correcta es el modo exacto, no estirar el contrato.
- **Int↔Dec en runtime**: `if i > 1` (loop var Int contra literal Dec)
  explotaba con "se esperaba un escalar" y la suma `(ult − primero) + 1`
  igual. El runtime ahora promueve el entero a Decimal<0, 0> en
  aritmética y comparación (el unificador ya aceptaba la mezcla). Bug
  latente de TODOS los hitos: ningún corpus anterior había comparado
  un loop var contra un literal en runtime.
- **e2e con fns planas**: las fns EXACTAS sin Result retornan aba_i128
  directo (no aba_res) — el driver imprime con signo y escala 6 fija.

Suite: 349 tests verdes (m22 añade 12).

## M23 — Dominancia diagonal demostrada: la división sin checked (post-MVP, 2026-11-27)

`std.linalg.barrido_gs` es el ESPEJO de solve: cuando el TIPO demuestra
que el divisor excluye al 0, la división es 'div PLANA. La dominancia
estricta viaja por las cotas where de la partición D + F
(d ≥ 10 > 8 ≥ Σ|f|, C ≤ 8) — la hipótesis del teorema de Gauss-Seidel,
demostrada por intervalos.

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 128 | barrido k=1 | D = [30; 40; 50], F con |f| ≤ 0.5, b = [10; 20; 30], x0 = 0 | `[0.333333; 0.495833; 0.600854]` — exacto a mano, cada 'div sin checked |
| 129 | tres barridos desplegados | mismo sistema | `[0.330201; 0.488362; 0.600860]` — convergencia visible (contracción ≤ 0.025 aquí) |
| 130 | borde de dominancia C = 8 | d = 10, TODOS los f = 1 (Σ = 8 < 10 por un dígito) | `x_i = 0.1·0.9^(i−1)` — [0.100000; 0.090000; 0.081000; 0.072900; 0.065610; 0.059049; 0.053144; 0.047830]: la contracción en el iterado |
| 131 | contraste E0601 | el MISMO 'div con divisor PLANO (sin where) | E0601 "contiene al 0" — la única diferencia entre verificar y fallar es el TIPO |
| 132 | e2e gcc M23 | iterativo.c, matrices exactas escala 6 | `x1=[0.333333;0.495833;0.600854]`, `x3=[0.330201;0.488362;0.600860]` — bit a bit con el oráculo |

Notas del corpus M23:

- **La cota where SOBREVIVE al acceso al elemento**: diag[i, 1] llega
  con inferido [10.0000 .. 100.0000] — la demostración viaja del tipo
  de la matriz al divisor sin clamps ni ramas (verificado con una
  ventana E0501 en el hito).
- **El barrido CONTRAE el intervalo**: (b_max + 8·|x|)/10 < |x|
  declarado (10 > 8) — el tipo del retorno ES el punto fijo; la pasada
  no puede divergir. La dominancia es demostración Y estabilidad a la
  vez: la misma cota que prueba el divisor acota la evolución.
- **Los límites de bucle exigen genéricos Dim (E0402)**: un escalar
  where-typed NO puede acotar un `for` — un driver k-sweeps es
  imposible y el DESPLIEGUE explícito es el patrón honesto para la
  evolución de datos entre pasadas (cada pasada, intervalo demostrable
  en una vuelta). Espejo de M20: `for sweep in 1..8` con literal.
- **Tipos locales estructuralmente idénticos**: el cliente define sus
  DiagDomo/FueraDomo y satisfacen los de la ROM (patrón Tasa de
  stdcliente) — la comparación de tipos es ESTRUCTURAL.

Suite: 357 tests verdes (m23 añade 8).

## M24 — RNG determinista exacto + 'mod de forma exacta (post-MVP, 2026-11-27)

`std.random` (nuevo módulo ROM): azar REPRODUCIBLE en aritmética
exacta — LCG clásico ANSI C con período completo 2^31 (Hull-Dobell)
y las pruebas en el TIPO. El checker gana la FORMA EXACTA de 'mod:
x 'mod(k) ∈ [0, k−1] DEMOSTRADO (|r| < |m| es estricto).

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 133 | cadena LCG ×5 | x0 = 1, cinco `siguiente` desplegados | `2035015474` — bit a bit con python (1103515245·x + 12345) mod 2^31 |
| 134 | dados encadenados | dado(x1..x5) | `[1; 4; 5; 2; 5]` — x mod 6 + 1 ∈ [1, 6] DEMOSTRADO; la paridad alterna (bits bajos, período 2) |
| 135 | monedas encadenadas | moneda(x1..x8) | `[0; 1; 0; 1; 0; 1; 0; 1]` — la alternancia perfecta VISIBLE en el oráculo |
| 136 | media de 8 uniformes | uniformo01(x1..x8) | `0.48719818` — suma exacta 3.89758540/8 = 0.487198175, half_even del empate 5 |
| 137 | negativa + e2e gcc | `siguiente(-1)`; aleatorio.c | E0501 en la llamada (el where manda); `x5=2035015474 dados=[1;4;5;2;5] monedas=[0;1;0;1;0;1;0;1] caras=4` — bit a bit |

Notas del corpus M24:

- **'mod de FORMA EXACTA (fix de checker, espejo de M22)**: el
  intervalo de x 'mod(k) era [0, hi_m] — sound pero flojo por 1 ulp;
  ahora [0, hi_m − 1] porque |r| < |m| es ESTRICTO. Con eso los
  rangos where de dado/moneda/azar_pct son demostraciones PURAS.
- **El where del retorno es el RANGO PROBADO**: uniformo01 declara
  `where 0.0 .. 0.99999999`, NO [0, 1) — 1.0 no es representable en
  Decimal<8, 8> (8 dígitos totales, 8 decimales) y un contrato flojo
  rompe la asignación en el cliente (E0501 con el intervalo del
  CONTRATO, no del valor).
- **Where-tipos de la ROM no en firmas de cliente (E9990)**: el
  cliente declara sus tipos locales — comparación ESTRUCTURAL
  (patrón Tasa de stdcliente). Documentado como limitación del
  prototipo.
- **Honestidad sobre la calidad**: período completo 2^31 por
  Hull-Dobell (c = 12345 impar; a ≡ 1 mod 4); sin punto fijo
  degenerado (x = 0 → c ≠ 0, Park-Miller sí absorbería); los bits
  bajos alternan paridad en estados consecutivos (el oráculo lo
  MUESTRA); sesgo de módulo ≤ 1 parte en ~358 millones para k = 6.
  Documentado en la cabecera de la ROM, no escondido.
- **Cadenas desplegadas**: los límites de bucle exigen genéricos Dim
  (E0402, M23) — las cadenas de estados se desenrollan explícitamente
  (5-8 llamadas por función, cada una con intervalo demostrable).

Suite: 369 tests verdes (m24 añade 12).

## M25 — Identidad de expresiones: el intervalo rastrea al mismo identificador (post-MVP, 2026-11-27)

La limitación documentada desde M17 se cierra: cuando ambos operandos
son el MISMO identificador, el checker refina el intervalo con la
operación que ES. Los cinco workarounds 'abs sobre cuadrados quedan
JUBILADOS sin mover un bit de los GOLDEN.

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 138 | Σv² demostrada | `energia_no_negativa([3; −4; 1; 2])` — dot(v, v) en contrato `where 0.0 ..` | `30.000000000000` — E0501 antes de M25 (el intervalo "parecía" negativo) |
| 139 | raiz_media sin 'abs | `raiz_media([3; −4; 1; 2])` | `Ok(2.738613)` — √(30/4); el 'abs de M17 jubilado, el GOLDEN intacto |
| 140 | cuadrado + reflexiva | x·x y x − x con x = −2.5 (straddle del 0) | `6.250000000000` (imagen de t²) y `0.000000` (punto exacto) en contratos no-negativos |
| 141 | soundness ×3 | dot(v, w); x·y; x − y (nombres distintos) | 3× E0501 — la identidad NO se presume para identificadores distintos |
| 142 | e2e gcc M25 | analisis.c | `energia=30.000000000000`, `rms=2.738613` — bit a bit con el oráculo |

Notas del corpus M25:

- **La imagen de t², no el producto de fronteras**: num_mul sobre
  (x, x) incluía el combo cruzado lo·hi — el cuadrado JAMÁS lo es:
  [lo², hi²] (lo ≥ 0), [hi², lo²] (hi ≤ 0) o [0, max(|lo|,|hi|)²]
  (straddle). num_square en decimal.rs, llamada desde Mul escalar,
  Hadamard y dot cuando los operandos son el mismo identificador.
- **Shallow y conservador**: mismo nombre = misma variable; NO se
  intenta igualdad estructural profunda. dot(v, w) con w idéntico en
  forma NO se refina — los tres contrastes E0501 son la demostración
  de soundness del propio hito.
- **Jubilación sin coste**: el 'abs sobre un cuadrado era numéricamente
  un no-op (solo demostrativo) — jacobi/jacobi_eigen/raiz_media
  conservan sus GOLDEN bit a bit. La suite M17/M20/M21 valida que la
  refactorización no movió nada.
- **El contrato como juez**: el mismo `where 0.0 ..` que acepta x·x
  rechaza x·y — el tipo decide cuándo una demostración basta.

Suite: 378 tests verdes (m25 añade 9).

## M26 — Formateador canónico: el mismo lenguaje, una sola forma (post-MVP, 2026-11-27)

`--fmt` parsea y re-emite el AST en forma canónica. El invariante que
lo gobierna: el formateador no puede cambiar el significado —
probado sobre el corpus COMPLETO (15 ejemplos + 5 módulos ROM).

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 143 | AST-preservación | parse∘fmt∘parse sobre los 20 archivos del corpus | igualdad estructural SIN spans — el formateador no puede cambiar el significado |
| 144 | idempotencia | fmt∘fmt sobre los 20 archivos | salida byte a byte idéntica |
| 145 | snapshot canónico | fuente desordenada (espacios/`--` comentario/if-else en una línea) | la forma exacta: una sentencia por línea, indentación 4, ` op ` |
| 146 | paréntesis re-derivados | `(a + b) * c` vs `a + b * c` | el emisor envuelve SOLO lo que la gramática exige (niveles reales por subexpresión) |
| 147 | verificación + runtime preservados | los formateados verifican (incl. cliente/statslib como hermanos) y computan bit a bit; `--fmt` por CLI | check OK y oráculos idénticos (aleatorio cadena5, iterativo barrido_3) |

Notas del corpus M26:

- **El AST no guarda paréntesis**: el emisor reporta el nivel REAL de
  cada subexpresión y el padre envuelve cuando ese nivel es menor al
  exigido por su posición — `(a + b) * c` conserva los paréntesis,
  `a + b * c` no los gana. El primer intento pasaba el nivel como
  parámetro fijo y los receptores de atributos se DESLIZABAN
  ('round terminaba en el último Mul — E0203/E0204 en el humo: el
  formateador cambiaba el significado). La corrección fue estructural:
  niveles calculados, nunca declarados.
- **Genéricos `: Dim` obligatorios**: la gramática no acepta el nombre
  desnudo — el bound sin rango (`<N_PARTICULAS : Dim>`) se guarda como
  None en el AST y la forma canónica `N : Dim` reparsea idéntico.
- **Unidades con orden preservado**: el signo del exponente decide el
  separador (`kg * m / s^2` no se reordena — round-trip exacto del
  término).
- **Comentarios fuera del AST**: la forma canónica es el AST — el
  formateador los descarta (limitación honesta; la preservación vía
  trivia del lexer queda v0.5). El invariante AST-preservación lo
  DEMUESTRA: los comentarios no participan.
- **Dims con signo explícito**: `C - 1`, nunca `C + -1` (el Display de
  DimExpr no hace round-trip con constantes negativas — el formateador
  emite su propia forma lineal).

Suite: 384 tests verdes (m26 añade 6).

## M27 — Base de LSP: el producto del checker, expuesto (post-MVP, 2026-11-27)

`abada_checker lsp` habla JSON-RPC 2.0 sobre stdio SIN dependencias
(parser y emisor JSON propios). Los tests son E2E sobre el binario real:
cada test es un editor mínimo que le habla por stdio y afirma sobre lo
que recibe.

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 148 | handshake | `initialize` | capabilities: sync FULL (1), formatting, symbols, utf-16; serverInfo abada_checker 0.4.8; método desconocido → -32601; shutdown → null; exit → el proceso sale |
| 149 | diagnóstico de parse | didOpen con fuente rota | publishDiagnostics E0900, rango LSP 0-based (línea 2 del archivo → línea 1), severity 1, source abada_checker |
| 150 | diagnóstico semántico + republicación | didOpen E0501 → didChange que arregla | línea 5 (0-based) con la ayuda en el mensaje; el didChange RE-PUBLICA vacío (`"diagnostics":[]`, versión nueva) |
| 151 | forma canónica como servicio | textDocument/formatting sobre buffer desordenado / roto | TextEdit de documento completo con `module demo;

function f(...)` canónico; buffer roto → `null` |
| 152 | símbolos + deps de disco | documentSymbol / didOpen de examples/cliente.aba | funciones con kind 12 y selectionRange; la clausura se descubre desde el directorio del URI (statslib de hermano) y el buffer verifica |

Notas del corpus M27:

- **El principal se verifica EN MEMORIA** (lo que ve el editor), no lo
  que dice el disco: `link::clausura_de` es el puerto nuevo de app/link.rs
  (clausura de imports para un módulo ya parseado; hermanos desde el
  directorio del URI; `std.*` desde la ROM).
- **Span → rango LSP**: el lexer cuenta caracteres 1-based; LSP es
  0-based UTF-16 (el corpus es ASCII: carácter == unidad UTF-16). El fin
  del rango es el FIN DE LÍNEA del span — el checker conoce posición
  pero no longitud de token.
- **El servidor no tiene errores propios**: si un diagnóstico está mal,
  está mal el checker — y eso lo cubre el resto de la suite. La prueba
  de que el producto viaja intacto: E0501 con su `ayuda:` llega completo
  al editor.
- **Buffer roto + formatting → null**: sin texto canónico que ofrezca;
  los diagnósticos ya dijeron por qué.

Suite: 394 tests verdes (m27 añade 10).

## M28 — Hover + completions: el editor explica el producto (post-MVP, 2026-11-28)

`textDocument/hover` responde con lo que el checker YA SABE en el
punto del cursor; `textDocument/completion` con el module-scope del
entorno. E2E sobre el binario real (el editor mínimo de m27).

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 153 | firma local en el punto de llamada | hover sobre `f` en `return f(w);` | `function f(x : Decimal<8, 3>[kg]) -> Decimal<8, 3>[kg]` + *declarada en este módulo* |
| 154 | firma de la ROM con genéricos | hover sobre `mediana` (call) | `export function mediana<C : Dim in 1..64>(v : Matrix<C, 1, Decimal<12, 6>>) -> Decimal<13, 6>` + *de una dependencia importada* |
| 155 | firma INFERIDA de un let sin anotación | hover sobre `y` en `([y])` con `let y = x + x` | `Decimal<9, 3>[kg] — intervalo [0.000 .. 1000.000]` (el presupuesto del checker: +1 de acarreo) |
| 156 | 'round ESTRECHA el presupuesto | hover sobre `z` con `let z : Peso = y'round(3, half_even)` | inferida `Decimal<7, 3>[kg]` (1000.000 = 4 enteros + 3 escala) + anotación `Decimal<8, 3>[kg]` |
| 157 | el resto del module-scope + gramática | hover param/type/unit/const/kw; fuera de símbolo; buffer roto; completions | `**parámetro**`, `**type**`, `**unit**`, `**const**`, ayuda de keyword; null fuera; null sin parse; completions con fns (ROM incluida) 3, tipos 22, consts 21, unidades 11, keywords 14 + checked/saturate/assume |

Notas del corpus M28:

- **El hover NO inventa nada**: la firma inferida sale del MISMO FnCtx
  del checker (bindings en orden hasta la línea del cursor) — si un
  diagnóstico está mal, está mal el checker.
- **`Tok::display()` es markdown**: devuelve el lexema envuelto en
  backticks — el hit-test del cursor usa el lexema pelado (el primer
  intento inflaba las longitudes +2 y el hover caía en el token
  equivocado: `begin` donde se pedía `let`).
- **Module-scope sin función**: el hover de unidades/tipos/consts en
  líneas fuera de cualquier función NO exige función que encierre (el
  primer intento abortaba con `?` — null en todo module-scope).
- **Restricción de los consts**: la anotación es un tipo NOMBRADO sin
  genéricos (`const N : Decimal<4, 2>` es E0900 — el alias cubre el
  caso); documentada en RFC-0003 v0.4.20.
- **La inferencia RESPONDE**: Decimal<9,3> para x + x (no 8) — el
  presupuesto de dígitos añade el acarreo; y 'round(3) lo estrecha a 7.
  El editor ahora muestra las REGLAS, no la intención del usuario.

Suite: 402 tests verdes (m28 añade 8).

## M29 — Definición + resaltado + re-publicación: el editor navega el producto (post-MVP, 2026-11-29)

`textDocument/definition` salta al token del nombre con el orden de
resolución del checker; `documentHighlight` marca todas las ocurrencias
del identificador; `didChangeWatchedFiles` re-publica lo abierto cuando
un hermano cambia en disco. E2E sobre el binario real.

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 158 | definition de función local | cursor sobre `f` en `return f(w);` | Location MISMO documento, rango en el token del nombre (`line` de la decl, carácter tras `function `) |
| 159 | definition SALTA al hermano | cursor sobre `duplica` en main.aba que importa helper.* | Location con el URI file:// de helper.aba y el rango del nombre en ESE archivo |
| 160 | definition de la ROM → null | cursor sobre `mediana` (std.stat) | null — `std.*` vive embebido; la definición alcanzable es la firma del hover |
| 161 | definition de bindings y decls | uso de `y` → `let y`; uso de `w` → param de g; `Peso`/`kg`/`LIMITE` → decls type/unit/const | el token del NOMBRE en cada decl (los spans de decl apuntan al keyword) |
| 162 | highlight + watch | cursor sobre `x` (3 ocurrencias) / sobre `let` → []; helper cambia en disco → didChangeWatchedFiles | 3 rangos kind 1; keyword → []; re-publica el buffer abierto AHORA ROTO (el cambio del hermano viaja por la clausura re-descubierta del disco) |

Notas del corpus M29:

- **El orden de resolución es el del checker, no uno nuevo**: binding
  local → fn local → fn del hermano → decl de módulo → null. El editor
  no puede saltar a un lugar donde el nombre NO resuelve.
- **El rango devuelto es el token del NOMBRE**: los spans de
  FunctionDecl/Stmt apuntan al keyword (`function`/`let`) — la
  declaración se busca como primer Ident(name) en o después de esa
  línea.
- **Hallazgo de harness (Rust)**: la continuación de string `\` al fin
  de línea SE COME la sangría de la línea siguiente — el corpus enviado
  al servidor llegó sin los 4 espacios de indentación y las posiciones
  esperadas se desplazaron; el corpus de m29 usa `concat!` por líneas.
- **La re-publicación por watch NO necesita watcher propio**: el
  CLIENTE notifica los cambios de disco; el servidor re-descubre la
  clausura desde el disco en cada pase — un hermano que cambia rompe
  (o arregla) el buffer abierto sin tocarlo.

Suite: 411 tests verdes (m29 añade 9).

## M30 — I/O de datos estructurada: la primera puerta de datos (post-MVP, 2026-11-30)

`leer_csv<D, F>("ruta", R, C)` — el CSV externo entra EXACTO (mantisa/
escala, sin exponente, sin flotante). Builtin en los tres niveles
(infer → IR → intérprete/backend C con el mismo parser). E2E con el
cliente `examples/cargador.aba` + `examples/datos.csv`.

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 163 | regla de tipo | carga a tipos sin where → verifica; `leer_csv<3, 8>` → E0101; ruta/dims no literales → E9990 | el presupuesto COMPLETO como intervalo: los datos externos no son confiables |
| 164 | los datos no fingen contratos | anotación `Matrix<4, 2, Acotado>` con `where 0.0 .. 500.000` | E0205 (R10: la anotación difiere de la inferencia de presupuesto completo) |
| 165 | parser exacto de celdas | `1.500`/`-0.750`/`+2.250`/espacios/bordes | mantisa alineada a escala; `99999.999` cabe en D=8 (10^D − 1); `100000.000` no; `1e5`/basura → E0802 |
| 166 | e2e oráculo exacto + E0802 | cargador.aba (8 celdas) → sum; CSV corto / celda excedida / no decimal | **34.875** exacto por `--exec`; E0802 con contraejemplo ("el archivo tiene 3 filas, se declararon 4") |
| 167 | backend C espejo | `--emit-c` + compilación gcc (prueba diferencial M11) | `aba_leer_csv` en el preamble escribiendo por el buffer (`aba_i128 *`); el primer intento escribía por `const aba_mat.d` y M11 lo CAZÓ |

Notas del corpus M30:

- **El presupuesto es de dígitos TOTALES**: Decimal<8, 3> admite
  99999.999 (mantisa 10^8 − 1 = 99999999 a escala 3) — la primera
  versión usaba 10^(D−F) − 1 y la propia batería la cazó (9999.999
  "no cabía").
- **Los datos externos jamás viajan en flotante**: el parser es
  `[+|-] dígitos [. dígitos]` — sin exponente; el mismo parser en el
  intérprete y en el C emitido (espejo documentado del MVP).
- **Ruta y dims constantes de compilación**: el IR las lleva como
  payload de la instrucción; el intervalo COMPLETO impide fingir
  contratos (E0205 honesto).
- **El CSV del cliente vive en examples/**: la ruta es relativa al CWD
  de ejecución — el humo corre desde la raíz del repo; la batería
  incorpora rutas absolutas al fuente para sus temp dirs.

Suite: 423 tests verdes (m30 añade 12).

## M31 — Gestor de paquetes: el ecosistema de módulos sale del directorio (post-MVP, 2026-11-30)

`abada_checker pkg init|install|verify` — manifiesto + vendor
content-addressed + lock determinista, cero dependencias. La
integración con el lenguaje: `link::discover_deps` resuelve imports
contra `vendor/` (walk-up, máx 4 niveles).

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 168 | install vendoriza y firma | abada.pkg con dep helper | `vendida: helper fnv64:…` + vendor/helper.aba + abada.lock con la huella; install ×2 → lock IDÉNTICO byte a byte (BTreeMap determinista) |
| 169 | verify verde / manipulado / sin lock | verify ×3 | `ok: 1 dep(s) con hash íntegro · proyecto verifica` (entry corre el check) · PKG-E0200 con AMBAS huellas al vandalizar el vendido · PKG-E0201 sin lock |
| 170 | install negativos | dep `module otro;` / dep que no parsea / path ausente | PKG-E0101 / PKG-E0102 (con el render del diag) / PKG-E0100 |
| 171 | el vendido ES la clausura | main SIN hermano que importa helper (solo en vendor/) | `[OK]` por el checker + oráculo EXACTO `5.00` por `--exec` (duplica honesto: x + x → Decimal<5, 2>; el exec que verifica deps standalone OBLIGÓ a la honestidad del vendido) |
| 172 | el error honesto + init | import sin hermano NI vendor; pkg init ×2 | E0100 con "vendor/ hacia la raíz" en el mensaje; init crea esqueleto y NO pisa (2.ª vez PKG-E0100) |

Notas del corpus M31:

- **El lock es una RESOLUCIÓN, no una copia**: la huella FNV-1a 64 del
  contenido permite verificar el vendor sin confianza — pkg verify
  re-computa y compara (PKG-E0200). La reproducibilidad: la misma
  entrada produce los mismos bytes SIEMPRE.
- **La regla de linking crece sin romper la M6**: hermano directo
  primero (compatibilidad total con el corpus existente — 16/16 humo),
  vendor por walk-up después; el vendido resuelve SUS imports desde
  vendor/ (auto-contenido); la ROM conserva su búsqueda.
- **JSON compartido**: el parser/emisor JSON del LSP (M27) se extrajo a
  domain/json.rs — el gestor lo reutiliza (cero dependencias, un solo
  código).
- **El --exec verifica deps standalone** (M6): un vendido deshonesto
  (x + x anotado como Decimal<4, 2>) es E0501 — la honestidad del
  vendor no es opcional.

Suite: 432 tests verdes (m31 añade 9).

## M32 — Simstat sobre std.random: Monte Carlo real, reproducible (post-MVP, 2026-11-30)

El anfitrión de estadística de simulación consume la ROM `std.random`
con semilla FIJA 1 — la reproducibilidad ES la honestidad. Los
oráculos son EXTERNOS (python/f64 del anfitrión) y bit a bit.

| # | verificación | entrada | esperado |
|---|---------|------|-----------|
| 173 | uniformes16 EXACTOS | x1..x16 desde semilla 1 (misma secuencia de aleatorio.aba) | los 16 valores de a 8 decimales; el primero documenta la continuidad: x1 = 1103527590 → 0.03527590 |
| 174 | el pipeline del archivo (Exact → approx → f64) | media_uniformes16 | 0.5528004550000001 (suma secuencial f64 /16 — el show del IR imprime el f64 completo) |
| 175 | Monte Carlo de π en EXACTO | 16 puntos (x=u1..u16, y=u17..u32), x²+y² < 1, conteo var Exacta | 13/16 dentro → 4·13/16 = **3.25** (gruesa por diseño: el oráculo es sobre determinismo, no calidad) |
| 176 | reproducibilidad bit a bit | tres corridas de cada oráculo por `--exec` | idénticas byte a byte — misma semilla, mismos bytes |
| 177 | los oráculos M4 intactos | normaliza(2.5f64) = 2.5 por CLI; la suite m4/m5/m11/m13/m15/m17/m22/m23/m24/m26 sobre simstat | el corpus ORIGINAL no se movió; gcc cazó `fn(, b0)` (0-params en C) y el check de corpus pasó a PROYECTO |

Notas del corpus M32:

- **La deuda M24 se paga**: "simstat finge azar con literales" era el
  pendiente — ahora el anfitrión CONSUME la ROM (las cadenas de estados
  se despliegan: los límites de bucle exigen genéricos Dim — E0402).
- **Los oráculos son del ANFITRIÓN**: python replica el f64 (suma
  secuencial /16 = 0.5528004550000001) y las mantisas exactas
  (mod 10^8) — el corpus no se auto-valida.
- **Dos fixes colaterales**: (1) load_checked/lower_file de m4/m5
  verifican PROYECTO (clausura como el CLI — discover + project_env +
  check_project): el --exec ya obligaba; (2) el backend C emitió
  `fn(, b0)` para llamadas a funciones SIN parámetros — el buffer va
  como último argumento (patrón ResMat); gcc lo cazó por
  uniformes16.

Suite: 439 tests verdes (m32 añade 7).

## M33 — Refactor arquitectónico: workspace de 7 crates (post-MVP, 2026-11-30)

Hito sin oráculos nuevos: la ACEPTACIÓN es que la suite completa NO
cambia. El monocrate se divide en abada-domain / abada-lang /
abada-syntax / abada-app / abada-ir / abada-tools + facade
abada_checker (re-exporta los nombres históricos: los 33 archivos de
tests y el CLI no cambian de API).

- **Evidencia**: `cargo test --release --workspace` → 439/439 (391 de
  m0…m32 + 48 unittests inline por crate); 0 warnings; humo 16/16;
  oráculos intactos (estima_pi = 3.25, cargador = 34.875, cadena5 =
  2035015474); LSP initialize con serverInfo 0.5.0; pkg install/verify
  con lock determinista.
- **Tres fugas de capa expuestas** (lo que un crate no puede usar si no
  lo declara): RMode → abada_domain::rmode (el IR re-exporta); fmt_val →
  abada_domain::decimal (infer re-exporta); parse_module → punto de
  entrada documentado de abada_syntax.
- **Documentación profesional nueva**: README raíz; docs/ARQUITECTURA.md
  (principios, grafo de crates, pipeline, decisiones clave, testing);
  docs/ABADA-VS-LEAN.md (comparación honesta con el asistente de
  demostración: en Lean la PRUEBA es el programa; en Ábada el PROGRAMA
  es la garantía).

Suite: 439 tests verdes (m33 añade 0 — la aceptación del refactor es que la suite NO cambia).

## M34 — property/ensures: el destilado de Lean (post-MVP, 2026-11-30)

Cliente nuevo `examples/contratos.aba` (nómina con contratos). Oráculos
EXACTOS, todos al primer tiro:

| Vector | Valor | Fuente |
|---|---|---|
| `nomina()` (CLI --exec) | `103000.00` | 50000.00 + 3000.00 = 53000.00 (pago, ensures no_negativo ×2 DEMOSTRADAS en firma por el where 0.00..); 80000.00 − 30000.00 = 50000.00 (ajuste, presupuesto_cubre RELACIONAL descargada por el call site); 53000.00 + 50000.00 |
| call site violador `reparte(30000.00, 80000.00)` | `E0209` | "la llamada a `reparte` viola la propiedad `cubre`: `ingreso ≥ gasto` NO se cumple … (contraejemplo: argumentos: ingreso ∈ [30000.00 .. 30000.00], gasto ∈ [80000.00 .. 80000.00] · cuerpo: ingreso ≥ gasto)" — span en la línea de la llamada DEL LLAMADOR |
| manifiesto de contratos.aba | 3 notas | no_negativo DEMOSTRADA ×2; presupuesto_cubre "NO demostrable en la firma: obligación que se descarga en cada call site" |
| E0206/E0207/E0208/E0210 | rechazo | desconocida · aridad · cuerpo no comparación · duplicada |
| contrato importado | `E0209` | main importa lib con reparte ensures cubre → el call site del IMPORTADOR contrata (span línea 7 del llamador) |
| fmt round-trip | idéntico | parse∘fmt∘parse con property/ensures; `is` baja de línea SOLO con contratos |

Semántica (RFC-0002 §4.5): los args de la cláusula viven en el espacio del
CALLEE (firma); en el call site la instancia es POSICIONAL con los
intervalos reales de los argumentos — el dato del Flujo C afina el `where`.

Suite: 452 tests verdes --workspace (m34 añade 13); 0 warnings; humo 17/17.

## M35 — abada audit: la superficie de confianza (post-MVP, 2026-11-30)

Herramienta nueva `--audit <fuente> [--prove]` + WATERMARK de assumes en
abada.lock. Oráculos EXACTOS, todos al primer tiro:

| Vector | Valor | Fuente |
|---|---|---|
| huellas del kernel | `fnv64:c712b1a2b8e9ab09` (kernel.rs) · `fnv64:89fb3a841ee52d23` (backend_c.rs) | EMBEBIDAS en el binario (include_str!): cambian con el núcleo — el test exige 16 hex y que difieran |
| `liquido("50000.00")` | `49900.00` | --exec; ensures no_negativo DEMOSTRADA en firma |
| `retiene("50000.00")` | `7500.00` | 50000.00 × 0.15 = 7500.0000 → 'round(2, half_even); la obligación assume(base >= 1000.00) pasa en runtime |
| lock del watermark | JSON EXACTO (abajo) | digest = FNV-1a 64 de "duplica: x ≥ 1.00" — computado por el test con el MISMO show() |
| audit + --prove | veredicto VOLTEA | assume(a >= 0.00) con where 0.00.. : sin prove → OBLIGACIONES DECLARADAS: 1; con prove → auto-descargado=1 + CONFIANZA COMPLETA |
| audit simstat.aba | rng std.random · rom=2 · 'div=1 · OBLIGACIONES: 2 (normaliza) | la superficie declarada del corpus Monte Carlo |
| audit contratos.aba | 3 ensures · 2 firma · 1 call site · CONFIANZA COMPLETA | M34 visto por el audit (pendientes: 0 — nomina descarga) |
| rc.2: grieta A de la revisión externa | obligación sin NINGÚN call site que la descargue → OBLIGACIONES DECLARADAS, jamás CONFIANZA COMPLETA | la fix rc.2 reconcilia obligaciones de firma contra descargas de call site reales (m57) |

El reporte EXACTO del corpus auditoria.aba (determinismo byte a byte, testeado):

```
══ AUDIT — auditoria ══
fuente:       examples/auditoria.aba
kernel:       fnv64:c712b1a2b8e9ab09 (kernel.rs) · fnv64:89fb3a841ee52d23 (backend_c.rs) · espejo C bajo prueba diferencial (M11/M32)
check:        OK · 3 nota(s) en manifiesto
contratos:    1 ensures · 1 descargada(s) en firma · 0 obligación(es) de call site
pendientes:   0 obligación(es) de call site SIN descargar (ningún call site del módulo las cubre)
assumes:      1 obligación(es) de prueba
  · retiene: base ≥ 1000.00[u] (línea 35)
estrategias:  'round=1 · 'div=0 · checked=0 · saturate=0 · auto-descargado=0
externals:    csv=0 · rom=0 módulo(s) std.* · vendor: sin abada.lock (no es un paquete vendorizado)
rng:          ausente
veredicto:    OBLIGACIONES DECLARADAS: 1 — honestidad sobre presunción (--prove las intenta descargar)
```

El lock EXACTO del watermark (dep con un agujero declarado):

```
{"pkg":"demo","version":"1.0.0","entries":[{"name":"helper","version":"1.0.0","hash":"fnv64:03159f6d1bde19c0","source":"lib/helper.aba"}],"assumes":[{"module":"helper","count":1,"digest":"fnv64:78304af0c6b624a0","first":"duplica: x ≥ 1.00"}]}
```

(pkg verify sobre él: `ok: 1 dep(s) con hash íntegro · proyecto verifica` + `· assumes en el lock: 1 obligación(es) en 1 módulo(s) — el vendido declara agujeros (audítalos antes de confiar)`)

Semántica del audit: minería textual del manifiesto para estrategias (documentada
en ARQUITECTURA); leer_csv contado del AST COMPLETO (no del texto); el vendor se
consulta con pkg verify REAL. Sin gramática ni códigos E nuevos.

Suite: 464 tests verdes --workspace (m35 añade 12); 0 warnings; humo 18/18.

## M36 — std.physics: la lección mathlib para el físico (post-MVP, 2026-11-30)

Sexta ROM `std.physics`. Oráculos EXACTOS, todos al primer tiro:

| Vector | Valor | Fuente |
|---|---|---|
| `c()` | `299792458` | definición SI (exacta por definición) |
| `c_coincide()` | `true` | verificación cruzada ROM↔constante local del corpus (comparación `=` exacta) |
| `energia_reposo("1")` | `89875517873681764` | E = m·c² con m = 1 kg: c² = 299792458² exacto |
| `energia_reposo("2")` | `179751035747363528` | LINEALIDAD exacta: E(2) = 2·E(1) |
| `pitagoras_incertidumbre()` | `5.000000` | combinar2(3.000000, 4.000000) = sqrt(9+16) = 5 EXACTO (Pitágoras — el oráculo del GUM) |
| `medicion_real()` | `1.555635` | combinar4(0.5, 1.2, 0.8, 0.3) = sqrt(2.42) = 1.5556349191… a 6 decimales half_even |
| `g_nominal_corpus()` | `0.0000000667430000` | CODATA: G = 6.67430(15)e-11, la cifra declarada EXACTA |
| `g_incertidumbre_corpus()` | `0.0000000000000015` | la incertidumbre reportada (1.5e-15) como cifra declarada |
| N_A·e (negativo) | `E0102` | "la subexpresión requiere 52 dígitos > 38" + ayuda 'round — los TIPOS suman 24+28; la mantisa real (34) cabría pero el tipo no miente |

Decisiones documentadas: h = 6.62607015e-34 J·s NO cabe en Decimal<38>
(escala 42) → expuesta en yJ·s: `h_planck_yjs()` = 0.6626070150 exacto
(6.62607015e-10 yJ·s); el llamador escala con std.si. Filosofía del
stdlib preservada: constantes dimensionless, composición dimensional
LOCAL (unit J = kg * m * m / (s * s) en el cliente).

Suite: 473 tests verdes --workspace (m36 añade 9); 0 warnings; humo 19/19.

## M37 — std.errprop: GUM por el modelo de medición (post-MVP, 2026-11-30)

Séptima ROM `std.errprop` + workbench `examples/densidad.aba`. Oráculos
EXACTOS, todos al primer tiro:

| Vector | Valor | Fuente |
|---|---|---|
| `combinar_c2((3,1),(4,1))` | `5.0000000000` | contribuciones 3 y 4 → RSS = 5 (Pitágoras — el RSS ES una hipotenusa) |
| `combinar_c3(1,1,1,1,1,1)` | `1.7320508076` | tres unitarias → √3 exacto a 10 decimales ('sqrt M17 correctamente redondeado) |
| `por_k(0.00250, 2.00000)` | `0.0050000000` | y = k·x → u_y = \|k\|·u_x |
| `rel2(3.00000, 4.00000)` | `5.000000` | y = x1·x2 → relativas en cuadratura |
| `potencia(0.01000, 2)` | `0.02000` | y = x^n → u_y/y = \|n\|·u_x/x |
| `rho_medida()` | `4.0000` | 200.0000[g] / 50.0000[cm3] — 'div exacto con divisores literales (R3) |
| `c_m()` | `0.02000` | ∂ρ/∂m = 1/V evaluada en el punto (GUM §5.1.2) |
| `c_V()` | `0.08000` | \|∂ρ/∂V\| = m/V² = 200/2500 |
| `u_rho()` | `0.0050000000` | √(9e-6 + 16e-6) = √(25e-6) — LA MEDICIÓN: ρ = 4.0000 ± 0.0050 g/cm³ |
| divisor param sin checked | `E0601` | "el divisor tiene intervalo [0.0000 .. 9999.9999], contiene al 0" — el modelo honesto lo convierte en Result |

El checker como táctica durante la redacción del corpus: la unidad
gpcm3 = g / (cm3 * cm3) era g/cm³² (E0301: "cm3^-1·g ≠ cm3^-2·g") y
rho_medida necesitaba sufijos de unidad en los literales — corregidos
con la física correcta (gpcm3 = g / cm3).

Suite: 483 tests verdes --workspace (m37 añade 10); 0 warnings; humo 20/20.

## M38 — std.fit: el ajuste por mínimos cuadrados exacto (post-MVP, 2026-12-01)

Octava ROM `std.fit` + workbench `examples/calibracion.aba` (sonda 25/55/65/95 °C,
datos diseñados para oráculos exactos). La familia vive en escala 4; los Result
se imprimen `Ok(·)` y el degenerado `Err(E0601)`:

| Vector | Valor | Fuente |
|---|---|---|
| `m_ajuste()` | `Ok(0.4000)` | m = (4·30760 − 240·496)/(4·16900 − 240²) = 4000/10000 EXACTO |
| `b_ajuste()` | `Ok(100.0000)` | b = (496·16900 − 240·30760)/40000 = 1000000/10000 — RECUPERA R₀ = 100 Ω |
| `s_ajuste()` | `Ok(5.0000)` | SSE = Syy_c − Sxy_c²/Sxx_c = 450 − 1000²/2500 = 50 → √(50/2) por la identidad de las sumas |
| `scat_c()` | `2500.00` | Σ(xᵢ−x̄)² con x̄ = 60.0 EXACTO: (−35)²+(−5)²+5²+35² (√ = 50.0000) |
| `u_m_ajuste()` | `Ok(0.1000)` | u_m = s/√scat = 5.0000/50.0000 (Var(m) = σ²/Σd²) |
| `u_b_ajuste()` | `Ok(6.5000)` | u_b = s·√(1/4 + 60²/2500) = 5·√1.69 — √1.69 = 1.3 EXACTO |
| `R_25()` | `Ok(110.00000)` | R(T) = m·T + b en unidades verificadas ([ohmpc]·[celsius] = [omega]): 0.4·25 + 100 |
| `caso_degenerado()` | `Err(E0601)` | x = (10,10,10,10) → den = 1600 − 1600 = 0 → el ajuste degenerado es Err, nunca un número inventado |
| `pendiente(4, 61520.00, 480.0, 496.0, 67600.00)` | `Ok(0.2000)` | corpus escalado ×2 → m' = m/2 (b, s y las u's invariantes) — generalidad de la ROM |
| divisor del ajuste sin checked | `E0601` | "el divisor tiene intervalo […] contiene al 0" + ayuda checked — R3 en el metrologista |

Las dos lecciones semánticas que la ROM documenta: el veneno E0601 exige
checked INMEDIATO tras la división (con abs/sqrt en medio se descarta — el
patrón honesto es checked(div)?); el destino de checked es el tipo de RETORNO
de la función (s_t = interior del Result) → escala 4 uniforme en la familia.
Los llamados no heredan cuerpos: el intervalo del llamado es el rango del tipo
declarado → el workbench mirror-ea los wheres del dominio.

Suite: 496 tests verdes --workspace (m38 añade 13); 0 warnings; humo 21/21.

## M39 — std.ode: RK4 con paso exacto (post-MVP, 2026-12-01)

Novena ROM `std.ode` + workbench `examples/evolucion.aba` (cuatro modelos
canónicos, magnitudes desnudas al stdlib y unidades adosadas en el reporte).
Los Result se imprimen `Ok(·)`; la política por paso: 'div(2, 12), 'round(12)
de Σk, 'div(6, 12) y checked de dominio:

| Vector | Valor | Fuente |
|---|---|---|
| `actividad_1h()` | `Ok(97.628570982400)` | y₁ = 100·P(0.024), P = 1 − z + z²/2 − z³/6 + z⁴/24 EXACTO (RK4 integra el polinomio grado 4 sin error) |
| `paso_decaimiento(97.628570982400, …)` | `Ok(95.313378720655)` | y₂ = round(y₁·P, 12) — identidad verificada contra python |
| `evoluciona<3>(…)` | `Ok(93.053089600018)` | el lazo `for i in 1..C` con genérico acotado |
| `actividad_4h()` | `Ok(90.846401631470)` | 4 pasos compuestos |
| `cafe_1paso()` | `Ok(88.339999687680)` | enfriamiento: T + (y₀−T)·P(z) = 20 + 70·P |
| `altura_1paso()` | `Ok(98.775000000000)` | proyectil: CINEMÁTICA EXACTA (y = y₀ + hv − gh²/2) |
| `velocidad_1paso()` | `Ok(-4.900000000000)` | v = v₀ − gh |
| `altura_2pasos()` | `Ok(95.100000000000)` | y(1.0) = 100 − 9.8·0.5 tras dos pasos compuestos |
| `velocidad_2pasos()` | `Ok(-9.800000000000)` | v(1.0) = −gh |
| `resorte_y()` | `Ok(0.980066666667)` | RK4 NO es exacto para cos: Δ vs cos(0.2) ≈ 8.9e-8 DOCUMENTADO |
| `resorte_v()` | `Ok(-0.397333333333)` | referencia −2·sin(0.2) = −0.397338661590… |
| cascada sin checked final | `E0501` | el teorema del crecimiento: los intervalos conservadores crecen ~3× el rango; checked lo convierte en canal Err |
| cascada con Estado D=26 | `E0102` | el presupuesto de un producto es D_a + D_b (40 > 38); la ROM vive en D=20 y cabe (D máx = 35) |

Suite: 508 tests verdes --workspace (m39 añade 12); 0 warnings; humo 22/22.

## M40 — la frontera única Exact↔Approx (post-MVP, 2026-12-01)

Workbench `examples/puente.aba` (23º cliente): dos puertas y una regla —
approx(e) cruza con la unidad intacta; exact_checked<P, F> vuelve con UN
redondeo half_even y Result; mezcla implícita = E0701. Los Result se
imprimen `Ok(·)`; los oráculos son deterministas por IEEE-754:

| Vector | Valor | Fuente |
|---|---|---|
| `pi12()` | `Ok(3.14159265359)` | atan2(±0, −1) = π exactamente redondeado (<12,11>) |
| `sin_pi_sextos()` | `Ok(0.500000000)` | sin(π/6) = 0.49999999999999994 → la transcendencia redondeada a la verdad exacta |
| `pendulo_lab()` | `Ok(2.007089923)` | T = 2π√(L/g), L = 1 m, g = 9.8 m/s² — unidades VERIFICADAS a través del puente ([m]/[m/s²] = [s²] → √) |
| `pitagoras()` | `Ok(5.000000000)` | hypot(3,4) = 5.0 EXACTO en f64 |
| `log_identidad()` | `Ok(2.000000000)` | ln(4)/ln(2) = 2.0 EXACTO en f64 |
| `raiz_de_dos()` | `Ok(1.414213562)` | sqrt(2) con redondeo declarado |
| `numero_e()` | `Ok(2.718281828)` | e = exp(1) con redondeo declarado |
| `lado_del_cuadrado()` | `Ok(3.000000)` | sqrt(9.000000[m²]) = 3.000000[m] — las unidades cruzan |
| `exact_checked<10, 9>(ln(-1.0f64))` | `Err(E0702)` | NaN → Err honesto, nunca un número inventado |
| `1.0 + 0.5f64` | `E0701` | mezcla implícita de universos — la ayuda apunta a las dos puertas |
| `sqrt(4.0)` (Exact) | `E9990` | el Exact no tiene transcendentes — ayuda: aprox por approx() (R4) |
| `exact_checked<4, 1>(2.5)` (Exact) | `E9990` | "ya es exacto" — la puerta solo abre de Approx hacia Exact |
| las 8 funciones del puente | C ≡ Rust | prueba diferencial: gcc −lm sobre el C emitido, mantisa IDÉNTICA bit a bit al intérprete |

Suite: 521 tests verdes --workspace (m40 añade 13); 0 warnings; humo 23/23.

## M41 — mensajes-sugerencia: cada E0xxx sugiere la corrección (post-MVP, 2026-12-01)

El corpus de M41 es el NEGATIVO (no hay workbench nuevo): la batería m41.rs
dispara 21 familias por CLI y afirma código + `ayuda:`. El registro canónico
vive en `DiagCode::sugerencia()` (abada-domain/diag.rs) — exhaustivo por
construcción:

| Código | Disparador | Ayuda renderizada (marquee) |
|---|---|---|
| `E0501` | (10−f)² sale del rango del destino | `checked(...), saturate(...) o assume(...)` de forma explícita (R2) |
| `E0601` | 'div por un parámetro | `checked(x'div(y, F, modo))` para convertir el riesgo en Result |
| `E0602` | 'sqrt de posiblemente negativo | demuestra x ≥ 0 por tipo/cota (`'abs`, cuadrados) o Approx |
| `E0701` | 1.0 + 0.5f64 | la frontera es única: `approx(e) o exact_checked<P, F>(e)` |
| `E0102` | la cascada RK4 con Estado D=26 | estrecha con `'round` o redefine (el D de un producto es D_a + D_b) |
| `E0204` | checked sobre la escala 8 con destino 4 | el orden normativo es checked después de `'round` |
| `E0201` | where 1.0000 .. 2.0000 en Decimal<6, 2> | redondea el literal o amplía el destino |
| `E0203` | parámetro a escala 3 retornado a escala 2 | declara `'round(F, half_even)` (R1) |
| `E0205` | anotación del let divergente (R10) | corrige la anotación o elimínala |
| `E0206…E0210` | las 5 familias de property/ensures (M34) | declara la property, aridad, comparación única, call site, duplicada |
| `E0301` | 1.0[m] + 1.0[s] | corrige la fórmula o la unidad compuesta (el álgebra es parte del contrato) |
| `E0401` | matmul 2×3 · 2×3 | unifica las dimensiones declaradas |
| `E0403` | M[0, 1] | los índices son base 1: 1..R y 1..C |
| `E0100` | ciclo de imports a→b→a | revisa imports/ciclo/nombre/profundidad |
| `E0900` | `return 1.0` sin `;` | revisa la gramática v0.3 en la tarjeta de referencia |
| `E9990` | sqrt(4.0) sobre Exact | atraviesa approx() explícito (R4) |

La específica manda: los sitios que ya portaban .help (E0501, E0601, E0701,
E9990-sqrt…) siguen mostrando SU texto; el registro solo respalda. Suite:
546 tests verdes --workspace (m41 añade 25: 23 CLI + 2 de registro);
0 warnings; humo 23/23.

## M42 — EL DEMO MAESTRO de v0.6.0 (post-MVP, 2026-12-01)

Workbench `examples/fisico.aba` (24º cliente): las seis lecciones del
destilado de Lean para el físico en UN solo programa — cuatro ROM importadas
juntas (physics·errprop·fit·ode), la propiedad §1 en la firma y el puente §4
con unidades. Todo con oráculos de sus hitos:

| Vector | Valor | Fuente |
|---|---|---|
| `energia_reposo(1)` | `89875517873681764` | §1+§3a: ensures en la firma + E = m·c² EXACTO (c² cuadrado exacto de 299792458) |
| `densidad_punto()` | `4.0000` | §3b: ρ = 200.0000[g]/50.0000[cm3] (R3, divisores literales) |
| `u_densidad()` | `0.0050000000` | §3b: GUM §5.1.2 — c_m·u_m y c_V·u_V en cuadratura exacta → ρ = 4.0000 ± 0.0050 |
| `cal_pendiente()` | `Ok(0.4000)` | §3c: m = 4000/10000 sobre las sumas suficientes |
| `cal_intercepto()` | `Ok(100.0000)` | §3c: b = 1000000/10000 — recupera R₀ |
| `cal_s_residuo()` | `Ok(5.0000)` | §3c: la identidad de las sumas |
| `cal_u_pendiente()` | `Ok(0.1000)` | §3c: u_m = s/√scat |
| `cal_u_intercepto()` | `Ok(6.5000)` | §3c: u_b = s·√1.69 (√1.69 = 1.3) |
| `actividad_1paso()` | `Ok(97.628570982400)` | §3d: RK4 con P(z) exacto a 12 decimales |
| `actividad_4pasos()` | `Ok(90.846401631470)` | §3d: el lazo `for` demostrable |
| `pendulo()` | `Ok(2.007089923)` | §4: T = 2π√(L/g) con las unidades cruzando la única frontera |
| error E0301 del propio corpus | `ayuda:` SIEMPRE | §5 demostrado en vivo: la ayuda específica del sitio manda sobre la canónica |

Suite: 555 tests verdes --workspace (m42 añade 9); 0 warnings; humo 24/24.

## M43 — INTERVALOS DE PRIMERA CLASE (post-MVP, 2026-12-01)

Workbench `examples/intervalo.aba` (25º cliente): `a..b` es un VALOR del
universo Exact. Kernels compartidos infer/interp/C (abada-domain::interval,
bloque M43): iv_add/iv_sub/iv_mul/iv_neg/iv_div_out/iv_width/
iv_contains_point/iv_subset — UNA sola semántica hacia afuera en los tres
mundos.

| Vector | Valor | Fuente |
|---|---|---|
| `suma_hi` | `22` | [1,2]+[10,20] = [11,22] |
| `resta_lo` | `8` | [10,20]−[1,2] = [8,19] |
| `mul_width` | `40` | [2,3]·[10,20] = [20,60] |
| `mul_neg_lo` | `-10` | [−2,−1]·[3,5] = [−10,−3] (min/max de 4 productos) |
| `div_lo` / `div_hi` | `0.05` / `0.20` | [1,2]'div(10..20, 2) — EXACTO por construcción |
| `mixto_width` | `1.50` | [1,2]+[0.50,1.00] = [1.50,3.00] (escala común = máx) |
| `escalar_hi` | `6` | 2·[1,3] — el escalar se promueve a intervalo punto |
| `g2_width` | `0.3920` | g ∈ [9.79,9.81] → g² = [95.8441,96.2361] |
| `dentro` / `fuera` | `true` / `false` | 5 ∈ [1,10] · 0.5 ∉ [1,10] |
| `contenido` | `true` | [2,3] ⊆ [1,4] |
| `rango` | `11..22` | `-> intervalo`: el retorno CRUZA la firma (ABI C `aba_iv`) |
| `ancho_dinamico(1,4)` | `3` | construcción con valores validada en runtime |
| `ancho_dinamico(5,2)` | `E0803` | runtime: intervalo imposible |
| E0803/E0804/E0805 estáticos | `código + span + ayuda` | 5..2 · 'div con 0 · `/` sin escala |
| E0301 | `error` | los intervalos M43 son adimensionales |

Suite: 570 tests verdes --workspace (m43 añade 15); 0 warnings; humo 25/25.

## M44 — SALIDA DE TEXTO (post-MVP, 2026-12-01)

Workbench `examples/salida.aba` (26º cliente): `print(e1, e2, …);` —
sentencia de EFECTO (sin dst). El texto comparte UNA sola semántica con el
cálculo: kernel::fmt_dec (intérprete) y aba_print_dec/mat/res/iv (C emitido)
son ESPEJO — probado bit a bit con gcc (m44 §D). Los separadores son
explícitos; una sentencia print = una línea (cierra con \n).

| Vector | Valor | Fuente |
|---|---|---|
| `la_frase` | `0.10 + 0.20 = 0.30` | el decimal EXACTO no acumula la suciedad del binario |
| `tipos` | `42` · `true / false` · `1.50..3.00` · `[1.00, 2.00; 3.00, 4.00]` | un render canónico por tipo |
| `canal` | `Ok(2.50)` | el Result habla su carga exacta |
| `escapes` | `línea 1` ⏎ `línea 2 →(tab)` | la cadena sale CRUDA y el formatter la RE-ESCAPA |
| `orden` | `primero` ⏎ `segundo` | el efecto es secuencial, sin reordenamientos |
| `tabla` | `fila 1` ⏎ `fila 2` ⏎ `fila 3` | el bucle DEMOSTRABLE imprime su tabla |
| `informe` | `g ∈ 9.79..9.81 → g² ∈ 95.8441..96.2361` | print lee las proyecciones M43 — texto y cálculo, UNA semántica |
| E9990 | `print(1.5f64)` | los flotantes Approx no tienen render canónico exacto |
| E0900 | `print();` | sin argumentos, la gramática lo rechaza |
| E0803 | `print((5..2)'hi)` | los argumentos se verifican COMPLETOS |

Suite: 584 tests verdes --workspace (m44 añade 14); 0 warnings; humo 26/26.

## M45 — ERRPROP SIMBÓLICA: LA SENSIBILIDAD SE DERIVA (post-MVP, 2026-12-02)

Workbench `examples/derivada.aba` (27º cliente): el NOMBRE de una función
local es un VALOR — `f'deriv(p, v1, …, vn)` construye en compile-time la
expresión EXACTA de ∂f/∂p por reglas algebraicas (UNA fuente:
abada-lang::deriv para checker, intérprete y C emitido) y la evalúa
sustituyendo los parámetros por los argumentos, que HEREDAN la unidad del
parámetro. La consistencia de unidades es TEOREMA de la construcción: cada
término de d(e)/dx tiene unidad U(e)/U(x). El oráculo estrella: las
sensibilidades que fisico.aba/densidad.aba escribieron A MANO en M37 aquí
SALEN del modelo ρ = m/V — y la u_ρ GUM se recompon con ellas.

| Vector | Valor | Fuente |
|---|---|---|
| `densidad_punto` | `Ok(4.0000)` | ρ(200 g, 50 cm³) — el punto GUM de M37 |
| `c_m` | `0.0200` | ∂ρ/∂m = 1/V — SALIDA del modelo, no escrita a mano |
| `c_v` | `-0.0800` | ∂ρ/∂V = −m/V² — el signo del cociente exacto |
| `c_v_abs` | `0.0800` | 'abs sobre la derivada |
| `gum_u` | `0.00500000` | √((c_m·u_m)² + (c_V·u_V)²) con c DERIVADAS — el 0.0050 de M37 recomuesto |
| `gum_u4` | `0.0050` | el informe a 4 dígitos |
| `vel_punto` | `Ok(12.5000)` | v = d/t en otro par de unidades |
| `vel_dd` | `0.1250` | ∂v/∂d = 1/t = 8/64 — la unidad s⁻¹ SALE del álgebra |
| `vel_dt` | `-1.5625` | ∂v/∂t = −d/t² = −100/64 — m/s² |
| `recta_punto` | `7.000000` | y = m·x + b — la regla del producto pura |
| `recta_dx` / `recta_dm` / `recta_db` | `2.0000` / `3.0000` / `1.0000` | ∂y/∂x = m · ∂y/∂m = x · ∂y/∂b = 1 |
| E0806 | modelo con `let` | exige un ÚNICO `return expr;` |
| E0807 | 'deriv(z, …) · aridad · fantasma · primer arg · recv | la derivada BIEN dirigida |
| E0808 | 'round en el modelo | el álgebra v1 es finita y se ENUNCIA |

La prueba diferencial gcc: las 9 derivadas escalares atraviesan el backend C
y dan las MISMAS mantisas que el intérprete (m45 §D) — el teorema de
construcción también se cumple en el binario.

Suite: 597 tests verdes --workspace (m45 añade 13); 0 warnings; humo 27/27.

## M46 — EL REGISTRO REMOTO DE PAQUETES (post-MVP, 2026-12-02)

La capa que faltaba sobre el gestor M31: un DIRECTORIO que actúa como
remoto (git-push-a-una-ruta, CERO dependencias) con índice determinista
(BTreeMap → bytes reproducibles) y artefacto `abapkg-v1` que VIAJA con el
fuente y la cadena de suministro dentro. Las reglas de crates.io,
DEMOSTRADAS: la versión es INMUTABLE y el registro NO PUEDE MENTIR.

| Vector | Valor | Fuente |
|---|---|---|
| `pkg publish` | `publicado: geometria@1.0.0 fnv64:…` | índice + artefacto nacen deterministas |
| re-publish idéntico | `ya publicada … INMUTABLE, no se reescribe` | idempotencia byte a byte |
| re-publish modificado | PKG-E0403 | la versión es inmutable |
| `pkg fetch` | lock con `source:"registry:geometria@1.0.0"` | la procedencia queda firmada |
| `pkg verify` | `hash íntegro · proyecto verifica` | el lock M31 audita el camino nuevo |
| `--exec` del entry | `24.000000` | el módulo DESCARGADO corre el MISMO pipeline verificado |
| artefacto manipulado | PKG-E0404 `contenido ≠ índice` | el registro no puede mentir |
| versión ausente | PKG-E0400 `versiones: 1.0.0` | la ayuda lista lo disponible |
| sin registro / índice corrupto | PKG-E0401 / PKG-E0402 | la dirección es explícita, el índice es válido |
| fetch mixto | local + registro en UN lock | M31 y M46 comparten el lock |
| `pkg list` | `1.0.0` antes que `1.0.1` | orden canónico BTreeMap |

Suite: 609 tests verdes --workspace (m46 añade 12); 0 warnings; humo 27/27.

## M47 — INTERVALOS CON UNIDADES Y COMO PARÁMETRO (post-MVP, 2026-11-27)

El marquee pendiente desde M43: la unidad es CONTRATO. El literal `a..b`
porta la unidad común de sus extremos (E0301 si divergen); la anotación
`intervalo[u]` contrata la unidad en retorno, parámetros y let anotado
(con adopción flex del literal desnudo, espejo de Decimal); el parámetro
`intervalo` es de primera clase (Shape::Iv en el IR, `aba_iv` en el ABI
C, frame en el intérprete); 'lo/'hi/'width proyectan CON la unidad, Neg
la preserva y Mul/'div COMONEN unidades. Statics M43 kind-only intactos.

Workbench `examples/caida.aba` (28º cliente): caída libre con g y t
MEDIDOS — la incertidumbre del instrumento es un intervalo unitado.

| Vector | Valor | Fuente |
|---|---|---|
| `gravedad()` | `9.79..9.81` | el literal unitado cruza `-> intervalo[m/s^2]` |
| `d_lo()` / `d_hi()` | `19.5800000` / `30.6562500` | ½·g·t² EXACTO: m/s²·s² → m (Mul compone) |
| `v_hi()` | `24.5250` | g·t: m/s²·s → m/s; 'hi porta la unidad (contrato `[m/s]`) |
| `rebote()` | `-24.5250..-19.5800` | Neg preserva la unidad |
| `g_cedula()` | `true` | `9.80[m/s^2] in gravedad()` — la membresía respeta el contrato |
| `medio_flex_e2e()` | `10.00` | el literal DESNUDO adopta la unidad [m] del contrato |
| extremos divergentes | E0301 `no comparten unidad` | `1.0[m]..2.0[s]` no construye |
| call-site divergente | E0301 `no satisface el contrato [m]` | un [s] NO entra a `intervalo[m]` |
| let anotado divergente | E0301 | `let r: intervalo[m] = …[s]` viola el contrato |
| `a()+a()` (sonda M43) | `4.0` | statics kind-only intactos + kind de llamada reparado |

Suite: 627 tests verdes --workspace (m47 añade 18); 0 warnings; humo 28/28.

## M48 — LAS TRES FRONTERAS: TRIVIA + LSP-SCOPES + TEXTO() (post-MVP, 2026-11-27)

Las tres fronteras de arquitectura §6 caen a la vez. La trivia del lexer
(`--` comentarios) llega al AST y al formatter; el LSP resuelve por SCOPE;
`texto()` compone cadenas EXACTAS de frontera.

| Vector | Valor | Fuente |
|---|---|---|
| fmt con comentarios | idempotente BYTE A BYTE | `fmt(fmt(x)) == fmt(x)` sobre TODO el corpus (28 clientes + 9 ROM) — m48 |
| banner + trailing | conservados | `-- cabecera` antes de `module`, `unit m; -- metro` en línea — m48 |
| round-trip | estructura idéntica | `parse(fmt(x)) == parse(x)` (strip_spans) — la trivia es trivia |
| strip_expr Iv | gap latente CERRADO | los spans internos lo..hi del intervalo se sintetizan (la trivia que mueve líneas los reveló) |
| documentSymbol | TODAS las decls | unit→Struct(23), type→Interface(11), const→Constant(14), function→Function(12) — E2E m48 |
| semanticTokens | leyenda completa | keyword 14 / type 1 / function 9 / variable 8 / parameter 7 / number 13 / string 12 / **comment 16** — la trivia es código |
| documentHighlight | POR SCOPE | el param `x` de f: 3 ocurrencias (no 5); el `let x` de g: 2 — no cruza funciones |
| definition ROM | archivo REAL | `mediana` → `checker/stdlib/stat.aba:70` (ya no null) |
| `texto("g = ", g, " m/s2")` | `g = 9.81 m/s2` | composición EXACTA con el render de M44 |
| `texto` compuesto/anidado | espejo gcc BYTE A BYTE | informe/matriz/canal/anidada — el anillo 256×1 KB mantiene vivo el texto anidado |
| `texto(2.0f64)` | E9990 | el flotante Approx no tiene render canónico EXACTO — la familia honesta |

Suite: 637 tests verdes --workspace (m48 añade 10); 0 warnings; humo 28/28.

## M49 — POSTCONDICIÓN + CADENA PARAM + VSIX + FUZZ (post-MVP, 2026-12-03)

La postcondición del destilado de Lean: el valor de RETORNO entra al
contrato. La cadena de frontera ENTRA a las funciones. El editor recibe la
superficie completa (VSIX) y el fuzzer garantiza el no-panic.

| Vector | Valor | Fuente |
|---|---|---|
| `ensures positivo(resultado)` | demostrada en la firma | el where del retorno acota `resultado` (ligadura reservada) |
| call site viola `resultado` | E0209 | el contraejemplo señala el cuerpo de la propiedad |
| `resultado` sobre retorno CStr | E0211 estático | la postcondición solo se descarga sobre escalares Exact |
| property con `and` | ambos lados o nada | AND exige dos demostraciones; `v > 0.00 and v < 5.00` con where 1..999.99 → obligación al call site |
| property con `or` | un lado basta | SOUND: si P vale en todos los estados, P∨Q vale |
| `not 1.00` | E0902 | sin coerción booleana (R5) |
| property con cuerpo aritmético | E0208 | el cuerpo debe ser comparación o and/or/not |
| `function saluda(nombre : CStr) -> CStr` | `Hola, Mundo!` | passthrough de frontera — espejo gcc byte a byte |
| ABI del param CStr | `const char * nombre` | el header declara la frontera honesta |
| `texto("[", saluda(nombre), "]")` | `[Hola, Ábada!]` | composición con cadena entrante |
| VSIX | abaco-lang-0.7.0.vsix | 6 files — el LSP M27–M29+M48 completo en el editor |
| fuzz LCG semilla 0xABAC0DE | NO PANIC ×3000 | bytes arbitrarios + truncamientos token a token |
| fuzz idempotencia | fmt(fmt(fuzz)) == fmt(fuzz) | la forma canónica es idempotente también fuzzeada |
| bench del oráculo | ns/iter medidos | `--bench caida.aba d_hi 3` en la suite |

Suite: 651 tests verdes --workspace (m49 añade 14: 11 m49 + 3 m49f); 0 warnings; humo 28/28.

## M50 — CHAR + STRINGS: EL TEXTO EXACTO SE PUEDE MEDIR (post-MVP, 2026-12-03)

El átomo de la frontera: `Char` es UN byte exacto (0..255) y la cadena son
bytes. El texto se MIDE sin mentir y sin perder el espejo con C.

| Vector | Valor | Fuente |
|---|---|---|
| `codigo(#A)` / `codigo(#a)` | 65 / 97 | el puente explícito byte↔código |
| `char(97)` | `a` | el render del byte es SU carácter |
| `#a = #a` / `#a = #b` / `#a < #b` | true / false / true | bytes por su código |
| `largo("Hola, Mundo!")` | 12 (intervalo [12,12] estático) | el literal compone CONOCIDO |
| `largo("á")` | 2 bytes | UTF-8 honesto — el texto no miente |
| `largo(texto("Hola, ", "Mundo!"))` | 12 | composición todo-literal conocida |
| `byte("Hola", 1)` / `byte("Hola", 4)` | `H` / `a` | base 1 COMO LAS MATRICES |
| `byte("Hola", 9)` | E0403 estático | el literal permite la demostración |
| `char(300)` | E0903 estático | el byte exacto es 0..255 |
| `#á` | error de sintaxis | UN byte ASCII — el byte es indivisible |
| NUL en `"a\0b"` / `#\0` | error de sintaxis | rompería el espejo strlen/strcmp |
| `#a + 1` | E9990 | el byte no es aritmético (R5) |
| `"a" = #a` / `#a = 97` | E9990 | sin mezclas — codigo() es el puente |
| `#a and true` | E0902 | sin coerción booleana del byte |
| `"Ábada" > "Abada"` | true | byte-lexicográfico (strcmp espejo) |
| `ensures byte_valido(resultado)` con codigo | descargada | el intervalo [0,255] demuestra la postcondición |
| ABI `saluda_bytes(nombre : CStr, sep : Char)` | `Hola!Mundo!` | espejo gcc — `const char *` + `unsigned char` |
| `cuenta_bytes("Ábada")` | 6 bytes | la honestidad del UTF-8 cruza el ABI |

Suite: 666 tests verdes --workspace (m50 añade 15); 0 warnings; humo 29/29 (textos.aba, el 29º cliente).

## M51 — EL RENOMBRE: ÁBACO → ÁBADA (post-MVP, 2026-11-27)

La identidad, no el lenguaje: mismo `.aba`, mismo ABI `aba_*`, mismos
vectores. `Ábada` = 6 bytes UTF-8, exactamente como `Ábaco` — los 109
vectores anteriores no cambian NI UNO (el byte es indivisible también en
el nombre del lenguaje). Crates `abada-*`, binario `abada_checker`, VSIX
`abada-lang-0.8.2`, paquetes `abada.pkg`/`abada.lock`, id LSP `abada`.
Corrección honesta de paso: el vector 72 decía `abaco v0.4 (ROM: …)` y el
oráculo real de `version()` es `stdcliente v0.4 (ROM: money+stat+si)` —
la transcripción histórica divergía del stdout. La historia de artefactos
(tarballs `abaco-v*`) conserva su nombre como hecho histórico.

Suite: 680 tests verdes --workspace (m52 añade 14); 0 warnings; humo
29/29. CI en 3 OS (la suite ES la compuerta de la release).

## M52 — EL CONTRATO VIAJA (post-MVP, 2026-11-27)

El paquete registra su contrato (props/ensures/assume) en el índice y la
inmutabilidad de la versión lo cubre: PKG-E0405 si lo descargado difiere
de lo registrado. La postcondición del paquete se descarga EN EL
CONSUMIDOR: `saldo(1.00, 5.00)` viola `no_negativo(a, b)` (cuerpo del
paquete, viaja inline) → E0209 con contraejemplo `a ∈ [1.00..1.00],
b ∈ [5.00..5.00]`; `saldo(5.00, 1.00)` → 4.00. Los tests diferenciales C
(m11–m17) ganan el guard honesto «cc no disponible → omitida» (patrón
m2/m3/m4) para correr en los tres OS del CI. 680/680.

Suite: 698 tests verdes --workspace (m53 añade 18); 0 warnings; humo
29/29 (textos.aba, el 29º cliente).

## M52-bis — el CI real juzga: portabilidad probada en 3 OS (2026-12-05)

La release automática (16 corridas hasta el verde) destapó y arregló, en
orden: workflows sin working-directory (cargo sin Cargo.toml en la raíz);
el path duro /home/user en m49f → CARGO_MANIFEST_DIR; carreras de
archivos temp entre tests paralelos (m25/m48/m49/m52: dirs únicos por
test); el checkout CRLF de Windows → .gitattributes `* -text` (sin
conversión de líneas, en ningún lado); el CRT de Windows entregando
stdout CRLF en los e2e C → aserciones CRT-independientes (patrón m3);
URIs LSP con backslashes crudos → file-URI canónicos ('/' siempre,
servidor y tests); paths de Windows embebidos en fuentes .aba
(escape desconocido \U) y en manifiestos JSON (PKG-E0100) → '/' siempre;
empaquetado de la release (el glob lo expande el shell en el CWD) y
Windows=zip como se pidió. RELEASE v0.9.0-m52 publicada por
github-actions[bot] con los tres binarios VERIFICADOS por la suite
completa antes de publicar.

## M53 — O-7: COTAS INLINE EN LA FIRMA (v0.9.1, 2026-12-05)

`Decimal<D, F> where lo .. hi` en CUALQUIER posición de tipo: parámetros,
retorno, elemento de Matrix. Certificado con 18 tests (m53): la descarga
de firma pura (nota DEMOSTRADA con cotas que prueban solas: min(a) ≥
max(b)), la nota honesta de obligación cuando no alcanzan (diseño M34,
la compuerta dura es el call site), E0501 en el llamador con el rango
del destino mostrado, el retorno como contrato de destino, Matrix con
cota en el elemento alimentando `sum`, el contrato del paquete CON
COTAS viajando (publish/fetch M52) y aplicándose cross-module (E0501/
E0209), el hover mostrando la cota (show() O-7 — la honestidad ahora es
VISIBLE) y fmt idempotente conservándolas. E0201 cota invertida.

Suite: 698 tests verdes --workspace (m53 añade 18); 0 warnings; humo 29/29
(textos.aba, el 29º cliente).

## M54 — SISTEMAS RÍGIDOS + AJUSTE NO LINEAL (v0.9.2, 2026-12-05)

La sexta pieza de la lección mathlib, en dos frentes, certificada con 21
tests (m54):

**std.ode — la FAMILIA IMPLÍCITA (el paso que NO explota)**: Euler hacia
atrás con la ecuación implícita resuelta EN FORMA CERRADA sobre Decimal,
UN solo redondeo por paso (el 'div a escala 12/6): decaimiento
y₁ = y₀/(1+k·h) con den ≥ 1 DEMOSTRADO por el intervalo (el divisor
nunca es 0 — A-estable POR TIPO), enfriamiento y₁ = (y₀+z·T)/(1+z), el
SISTEMA 2×2 de dos tanques por CRAMER exacto (p = 1+a·h, q = b·h,
det = p²−q² en checked: det = 0 → Err(E0601) honesto; el total y+v SE
CONSERVA — 100 → 75+25 → 62.5+37.5 → 53.125+46.875) y los PASOS
ADAPTATIVOS: el estimador de paso doble |y_h − y_h/2| EXACTO (una resta)
con presupuesto acotado demostrable (for: encoger a la mitad o aceptar).

**EL PAR DE ESTABILIDAD (el oráculo de la lección)**: a z = k·h = 4 el
RK4 MULTIPLICA ×5 por paso (P(4) = 5 EXACTO) y `evoluciona<12>` sale del
dominio → `Err(E0501)` por el canal honesto; el implícito DIVIDE ÷5 por
paso y `evoluciona_implicita<12>` = 100/5¹² = **0.000000409600 EXACTO**.
El mismo y₀, la misma k, el mismo h: uno explota, el otro decae — la
estabilidad demostrada, no prometida.

**std.fit — EL AJUSTE NO LINEAL (Newton exacto se entrega MEJOR)**:
Michaelis-Menten v = a·s/(b+s) con DOS puntos: la eliminación por
cociente resuelve el sistema NO lineal EXACTO, cero iteraciones, un solo
redondeo declarado: b = s₁·s₂·(v₂−v₁)/(v₁·s₂−v₂·s₁) (checked:
colineales → Err(E0601), el mismo veneno de la recta M38) y
a = v₁·(b+s₁)/s₁ (divisor s₁ > 0 DEMOSTRADO). Oráculo: (2,30),(6,60) →
b = 6.000000, a = 120.000000; la predicción del modelo REPRODUCE los dos
puntos (df = 0: el ajuste INTERPOLA — la honestidad manda decirlo, no
fingir grados de libertad de sobra); escalado ×2 → b = 12.000000.

Clientes nuevos: `examples/rigido.aba` (30º) y `examples/cinetica.aba`
(31º) — 0 diagnósticos, oráculos exactos.

Suite: 719 tests verdes --workspace (m54 añade 21); 0 warnings (build y
tests FRESCOS — la lección de la recovery 24ª); humo 31/31 (cinetica.aba,
el 31º cliente). RFC-0002 y REFERENCIA sin cambios: M54 no toca reglas
de tipado ni sintaxis — es la ROM que crece.

## M55 — LA DECISIÓN UTF-8: EL BYTE INDIVISIBLE PARA SIEMPRE (v0.9.3, 2026-12-05)

No es un feature: es la frontera de identidad CONGELADA (RFC-0002 §3.10,
v0.3.51 — la primera sección nueva del cuerpo desde M13). La decisión:
`Char` = 1 byte (0..255) para siempre; las cadenas SON UTF-8; el lenguaje
NUNCA segmenta grafemas ni decodifica UTF-8 — la segmentación pertenece
a una biblioteca del usuario (vía paquetes sobre byte(s, i)), jamás al
núcleo ni a la ROM. Cinco razones: identidad, cero dependencias (tablas
Unicode móviles vs determinismo), espejo C exacto (strlen/strcmp; NUL
ausente), honestidad (largo dice BYTES, la grafema-segmentación no está
bien definida) y UTF-8 ya funciona.

Los INVARIANTES del freeze (certificados por m55 con el cliente 32º,
examples/utf8.aba — LA FRONTERA COMO DOCUMENTO EJECUTABLE):

| Invariante | Oráculo |
|---|---|
| largo dice BYTES y nunca miente | á = 2 · € = 3 · 日 = 3 · … = 3 · "Ábada" = 6 (195 129 98 97 100 97) |
| byte(s, i) entrega los bytes crudos UTF-8 | á = 195,161 · €₁ = 226 · 日₃ = 165 |
| Char cubre el byte COMPLETO (no ASCII) | codigo(char(0)) = 0 · char(128) = 128 · char(255) = 255 |
| el literal `#a` es ASCII-only POR DECISIÓN | `#á` → E0900 (lexer) |
| el set de escapes es CERRADO | `\x` → "escape desconocido" (añadir exige RFC) |
| fuera del byte no hay nada que inventar | char(256) → E0903 ESTÁTICO ("el byte exacto es 0..255") |
| el orden es strcmp espejo, NO alfabético | "z" < "á" → true (122 < 195..) · "€" < "日" → true (226.. < 230..) |
| texto() compone bytes verbatim | largo(texto("Á", "bada")) = 6 |
| NUL existe como byte-valor, jamás en cadena | codigo(char(0)) = Ok(0) |
| LA DECISIÓN ESTÁ ESCRITA | RFC-0002 contiene §3.10 + v0.3.51 — la suite vigila el documento |
| el humo queda hard-lockeado | los 32 clientes verifican DENTRO de la suite (CI de los 3 OS) |

Suite: 732 tests verdes --workspace (m55 añade 13); 0 warnings (build y
tests frescos); humo 32/32 (utf8.aba, el 32º cliente). La v0.9 COMPLETA
(M52…M55): sigue v1.0-rc — el congelamiento.

## M56 — EL CONGELAMIENTO (v1.0.0-rc.1, 2026-12-05)

v1.0-rc no añade features: PROMETE — y la suite VIGILA la promesa
(m56 añade 7; 739 total):

| Promesa | Vigilancia |
|---|---|
| RFC-0003 CONGELADA (la EBNF v1.0 es contrato) | m56: declara el freeze + "RFC de compatibilidad" + fila del historial |
| RFC-0002 ESTABLE (los E0xxx/E9xxx son API PÚBLICA; abapkg-v1 congelado) | m56: cabecera + §10 congelada + fila del historial |
| CHANGELOG.md canónico, una sección por TAG | m56: 38 secciones + frontera 0.4.0-mvp…1.0.0-rc.1 + semver escrito |
| CAMINO: las casillas del contrato marcadas | m56: las 9 casillas verdes/pendientes explícitas |
| TUTORIAL-5-minutos (la puerta de entrada) | m56: presente, con property/ensures y el corpus |
| El logo de la bestia | m56: docs/logo-abada.png PNG real (magic bytes + tamaño) |
| LA VERSIÓN ES RC | m56: CARGO_PKG_VERSION == "1.0.0-rc.1" en compile-time |

Cambios de producto: NINGUNO (solo la versión). El CI de release prueba
la rc en los 3 OS y el reloj de 2 semanas arranca con la release del
tag. Sigue v1.0.0: solo fixes.

Suite: 739 tests verdes --workspace (m56 añade 7); 0 warnings (build y
tests frescos); humo 32/32. Las casillas verdes del contrato:
gramática ✓, diagnósticos ✓, suite 3 OS ✓, semver ✓, abapkg-v1 ✓,
docs de usuario ✓, CHANGELOG ✓, logo ✓ — pendientes: marketplace,
recovery desde el tarball 1.0 final, Drive ⭐ 40.
