# `checker/` — Cadena Completa de Ábaco: checker + IR SSA + oráculo + C99

> **Estado: M0 ✔ + M1 ✔ + M2 ✔ + M3 ✔** — **100 pruebas verdes** (48 unitarias + integración M0 + 28 M1 + 10 M2 + 13 M3), 10/10 corpus, **golden corpus v1 (22 vectores) + golden presupuesto (4 vectores) ejecutados por el oráculo Y por el C99 con coincidencia bit a bit**, **frontera ABI C99 con un check en la frontera**, **manifiesto de supuestos y presupuesto de memoria estática**, **cero dependencias externas** (solo `std`).
>
> * M0: el solver tipa el corpus canónico v0.3 con sus cuatro álgebras y produce diagnósticos de calidad (criterio RFC-0002 §12).
> * M1: lexer + parser recursivo descendente contra la EBNF de RFC-0003 v0.3, **spans reales** (línea:columna) en todos los diagnósticos y salida `--diag=json`.
> * M2: **IR SSA** con φ de bucle (`src/ir/`), **intérprete de referencia** (oráculo de testing diferencial) y **backend C99** del universo Exact; golden corpus v1 con 22 vectores exactos.
> * M3: **frontera FFI** (header + wrappers ABI con un check en la frontera), **manifiesto de supuestos** (`assume`/`saturate` reales en el checker), **presupuesto de memoria estática** y el **primer módulo real** (física + factura enlazadas en un programa C: `gen/demo_real.c`).

```text
$ cargo run --release
Ábaco M0 — prototipo del type-checker (cero dependencias externas)
========================================================================
[OK  ] dinamica.aba (corpus v0.3) · aceptado
[OK  ] facturacion.aba (corpus v0.3) · aceptado
[OK  ] dinamica · sin 'round · esperado E0203 · obtenido E0203
[OK  ] dinamica · operandos matmul invertidos · esperado E0401 · obtenido E0401
[OK  ] dinamica · unidad de aceleración incorrecta · esperado E0301 · obtenido E0301
[OK  ] dinamica · índice base 0 · esperado E0403 · obtenido E0403
[OK  ] dinamica · potencia excede presupuesto · esperado E0102 · obtenido E0102
[OK  ] facturacion · sin checked · esperado E0501 · obtenido E0501
[OK  ] facturacion · anotación divergente · esperado E0205 · obtenido E0205
[OK  ] facturacion · divisor posiblemente nulo · esperado E0601 · obtenido E0601
RESULTADO: 10/10 casos correctos
M0 VERDE ✔
```

## Arquitectura (clean code, capas con dependencias unidireccionales)

```text
                 ┌─────────────────────────────────────────────┐
   INFRAESTRUCTURA│  main.rs (CLI suite/archivos/--json) · corpus│
                 └──────────────────┬──────────────────────────┘
                                    ▼
                 ┌─────────────────────────────────────────────┐
   SINTAXIS (M1) │  syntax/lexer (tokens con spans)             │
                 │  syntax/parser (descenso recursivo, EBNF)    │
                 └──────────────────┬──────────────────────────┘
                                    ▼
                 ┌─────────────────────────────────────────────┐
   APLICACIÓN    │  app/check (orquestación)                    │
                 │    └── app/infer (inferencia de expresiones) │
                 │    └── app/assign (regla §3.7 + R10)         │
                 │    └── app/env   (unidades/tipos/firmas)     │
                 └──────────────────┬──────────────────────────┘
                                    ▼
                 ┌─────────────────────────────────────────────┐
   LENGUAJE      │  lang/ast — AST v0.3 como datos puros        │
                 └──────────────────┬──────────────────────────┘
                                    ▼
                 ┌─────────────────────────────────────────────┐
   DOMINIO       │  domain/units    (álgebra de exponentes)     │
                 │  domain/interval (intervalos exactos i128)   │
                 │  domain/decimal  (álgebra de escalas D≤38)   │
                 │  domain/dims     (formas canónicas QF-LIA)   │
                 │  domain/diag     (diagnósticos E0xxx)        │
                 └─────────────────────────────────────────────┘
```

**Reglas de la arquitectura:**

1. **Dependencias unidireccionales hacia el dominio.** El dominio no conoce el AST ni el pipeline; `domain` es consumible desde cualquier frontend (parser de M1, intérprete de referencia, LSP).
2. **Pureza y totalidad en dominio.** Solo funciones totales sobre tipos de valor: `Result` explícito, cero `panic!`/`unwrap` sobre entradas. Los errores de álgebra (`AlgebraErr`) los traduce `app` a diagnósticos con contexto.
3. **Diagnósticos como objetos de valor.** Código estable + contexto jerárquico + notas con lo que el solver sabía + sugerencia. `Diagnostic::render()` produce el formato de RFC-0002 §10.
4. **Manifiesto de compilación.** Cada `'round`/`'div` explícito, widening exacto implícito y `checked` (aplicado o auto-descargado) queda registrado en `CheckOutcome.notes` — P2/R6 del rigor máximo, auditable.
5. **Puertos de extensión documentados.** Intervalos clásicos en M0 → aritmética afín (RFC-0002 §4.1) sin cambiar la interfaz de `app`; solver de dims propio → SMT (`--solver=smt`) tras la misma forma canónica. El trait/puerto formal llega con v0.2 del prototipo.
6. **Cero dependencias.** `Cargo.toml` sin `[dependencies]` — todo se construye con `std`: `BTreeMap` para formas canónicas, `i128` para mantisas exactas.

## Qué verifica el prototipo (los 4 contratos, en un solo pass)

| Contrato | Mecanismo implementado | Diagnóstico |
|---|---|---|
| **Dimensiones** | Igualdad de formas canónicas (`DimExpr`) en matmul/Hadamard/índices; unificación con ligadura de genéricos en llamadas; counterexamples baratos en E0401 | `E0401`, `E0402`, `E0403` |
| **Unidades** | Expansión de derivadas en orden de declaración; suma/resta de vectores en `×`/`÷`; igualdad exigida en `+`/`−` | `E0301` |
| **Escalas** | Promoción exacta `D1+D2/F1+F2` con presupuesto 38; acarreo `+1` en suma; `'round(F, modo)` con redondeo **hacia afuera** en intervalos; división con cocientes outward | `E0101`, `E0102`, `E0201`, `E0203`, `E0204`, `E0205` |
| **Rangos** | Intervalos cerrados sound; `sum` escala por conteo demostrado (`[N·lo, N·hi]`, §4.3); acumuladores `var` con intervalo propagado × conteo de bucle; regla §3.7 de asignación en 4 pasos | `E0501`, `E0601` |

## Cómo se ejecuta

```bash
cargo run                              # suite del corpus M0 (10 casos, AST manual)
cargo run -- examples/dinamica.aba     # MODO M1: parsea y verifica archivos reales
cargo run -- f.aba --json              # diagnósticos como JSON (spans línea:columna)
cargo test                             # 70 pruebas: dominio + lexer + parser + baterías M0/M1
cargo test --release                   # idem optimizado
```

Ejemplo de diagnóstico M1 con span real (archivo mutado dinámicamente):

```text
error[E0203]: estrechamiento de escala implícito
  --> dinamica > fn calcular_dinamica > return:38:5
   |
   | escala inferida 6 > escala destino 4: estrechamiento implícito prohibido
   nota: inferido: Decimal<14, 6> — destino: Decimal<12, 4>
   ayuda: envuelve con (expr)'round(4, modo)
```

## Hallazgos de M0 (erratas que el prototipo detectó)

Implementar la especificación encontró **tres erratas documentales** — exactamente el propósito de M0:

1. **RFC-0002 §3.1 — fórmula de magnitud máxima incorrecta.** Decía `(10^(D−F) − 1) · 10^−F`; la correcta es **`(10^D − 1) · 10^−F`** (D dígitos totales, F de escala). Corregida en el RFC y en `domain::decimal`.
2. **Comentarios de los ejemplos verificados por el solver.** La inferencia real confirma `Decimal<17, 2>` en `sum` de `facturacion` (una nota M0 que lo cambiaba a `<16, 2>` era a su vez incorrecta) y `Decimal<11, 3>` en `masa_total`; el literal de gravedad es `Decimal<4, 3>` (la v0.3 decía `<5, 3>`). Comentarios corregidos y ahora auditables contra el solver.
3. **El checker cazó un bug del propio corpus.** Al construir el AST de `facturacion`, la cota de `MontoEUR` quedó con mantisa 10^12 (≈10^10 EUR) en lugar de 10^9 (= `10000000.00`): el prototipo la rechazó con `E0501` en `convertir_eur_a_usd` **antes** de que el autor la notara. Primera demostración práctica de la promesa del lenguaje.

## Hallazgos de M1 (erratas del RFC detectadas por el parser)

1. **La EBNF de RFC-0003 §4 no incluye el acceso a método** (`fx.valor()`), que los propios ejemplos usan desde RFC-0002 §5.2. El parser lo implementa como postfix `.` ident [ `(args)` ]; errata a registrar en el RFC.
2. **La lista de keywords dice 28 pero debe ser 29**: `loop` sobrevive como parte fija de `for … loop … end loop` y `while … loop … end loop`, luego debe estar reservada. Errata a registrar.
3. **`import std.si.*;`**: el lexer une `.*` como un token (Hadamard); en contexto de `import` el parser lo acepta como wildcard. Desambiguación por contexto, igual que los corchetes.

## Limitaciones declaradas de M1 (sin sorpresas)

- Intervalos clásicos, no afines (el puerto está previsto; `x − x` todavía sobre-aproxima).
- `while`/`case` y operadores booleanos: parseados, verificación E9990 (llegan con el análisis de flujo).
- `approx`/`exact_checked`: E0701 (frontera de universos en M4).
- Cuerpos de función verificados una vez con las cotas declaradas; en llamada solo unifica dims y verifica asignabilidad de argumentos (no re-verifica el cuerpo).
- Flujo de control: `if`/`for` sin análisis de todas-las-rutas-retornan; una sola pasada por el cuerpo del bucle con propagación `× conteo` (§4.3).
- `E0701` (universos) reservado: M0 es 100 % `Exact`.
- `dot`, `map`, `transpose_fn` y productos escalar-matriz devuelven `E9990` (no implementados; el corpus no los usa).

## M3 — frontera FFI, manifiesto de supuestos, memoria estática

```text
$ cargo run --release -- --manifest ../examples/presupuesto.aba
══ MANIFIESTO DE COMPILACIÓN — presupuesto ══
estrategias registradas: 2 nota(s)
  · presupuesto > fn techo_de_gasto > saturate > saturate registrado en el manifiesto (advertencia: no usar en dinero)
  · presupuesto > fn excedente > assume > assume registrado como obligación de prueba en el manifiesto (R7)
supuestos (assume): 1 obligación(es) de prueba
  · [presupuesto > fn excedente] 33:19 — delta
presupuesto de memoria estática (buffers de pila, cero heap):
  · techo_de_gasto: 4 registros + buffers → 64 B
  · excedente: 3 registros + buffers → 48 B
frontera ABI C99 (solo export, un check en la frontera):
  aba_i128 abaco_presupuesto_techo_de_gasto(aba_i128 a, aba_i128 b);
  aba_res abaco_presupuesto_excedente(aba_i128 a, aba_i128 techo);
```

* **`assume`/`saturate` reales (checker)**: la regla §3.7 ahora distingue la
  estrategia que envuelve la expresión (`Wrap::None/Checked/Saturate/Assume`):
  `saturate` acepta porque el runtime recorta al rango del destino;
  `assume` acepta bajo declaración del programador y registra la obligación
  estructurada (`CheckOutcome.assumes`: función, condición, span).
* **Frontera FFI**: `--emit-c` genera `<módulo>.c` + `<módulo>.h` (ABI v1).
  Cada función `export` recibe un wrapper público `abaco_<módulo>_<fn>` que
  aplana matrices a `(datos, filas, cols)` — la escala la fijó el tipo del
  fuente — y aplica **un check en la frontera**: las dims genéricas se
  derivan de los datos REALES (el llamador no las declara), se exige
  consistencia entre todos los argumentos que las ligan y se validan las
  cotas declaradas (`N ∈ 1..1024`). Mentir → `aba_abort("frontera: …")`.
* **Presupuesto de memoria estática** (`src/ir/mem.rs`): peores casos por
  función con las cotas declaradas; genérico sin cota → "sin cota (la
  determina el llamador)"; cero heap: los buffers son VLA de pila.
* **Primer módulo real** (`gen/demo_real.c`): física de 8 partículas →
  trabajo → factura con IVA, enlazando los C de dos módulos por la ABI:

```text
$ cc -std=c11 gen/demo_real.c gen/dinamica.c gen/facturacion.c -I gen -o demo_real && ./demo_real
F[1][x] = 0.0500
trabajo = Ok(363.1200000)
factura = Ok(421.22)
```

## M2 — IR SSA, oráculo y backend C99

```text
$ cargo run --release -- --exec ../examples/facturacion.aba cobro_total '[[19.99, 5.00, 0.75], [2, 1, 4]]'
Ok(55.66)

$ cargo run --release -- --emit-ir ../examples/dinamica.aba   # listado SSA con φ
fn trabajo_total(fuerzas: mat, distancias: mat) -> res(s=7) [export]
  dims: N ← fuerzas(filas), N ← distancias(filas)
bb1: v5 = φ [bb0: v3, bb3: v15]      ← índice del bucle
bb1: v6 = φ [bb0: v2, bb3: v13]      ← acumulador acc
...

$ cargo run --release -- --emit-c ../examples/patrones.aba gen   # C99 emitido
```

Capa nueva `src/ir/`:

| Módulo | Rol |
|---|---|
| `kernel.rs` | Semántica exacta ÚNICA (`DVal`, modos de redondeo, `div_round`, formato canónico). El C emitido es su espejo línea a línea. |
| `lower.rs` | AST tipado → SSA: bindings como temporales, `var`+`:=` en `for` → **φ de cabecera**, `checked`/`saturate` con el rango del tipo destino horneado, genéricos de dimensión resueltos contra las dims REALES de los argumentos (`DimSource`). |
| `interp.rs` | Oráculo de referencia: ejecuta la SSA con presupuesto de pasos/profundidad; `checked` → `Ok/Err(E0501)`; `?` propaga. |
| `backend_c.rs` | C99 del universo Exact (`__int128` documentado para mantisas de 38 dígitos): φ materializados como asignaciones al final del predecesor (SSA→goto), matmul/Hadamard/transpose/sum como helpers con `restrict`. |

Semántica runtime demostrada en el corpus: empates `half_even` a par (`1.234550 → 1.2346`,
`-125.039250 → -125.0392`), `'div` con divisor demostrado (`0.03/2 → 0.02`, impar sube),
`checked` que sí falla (`8×10^20 > Trabajo → Err(E0501)`), `Fuente<T>.valor()`, y el
widening exacto de `var acc : Decimal<26,7> = 0[J]` materializado como instrucción `Widen`.

## M5 — optimizaciones semánticamente transparentes (resumen)

`src/ir/opt.rs` con el oráculo como contrato (D4): folding exacto (i128 `checked_*`,
flotantes con la MISMA operación del intérprete), CSE con mapa de alias sobre SSA
lineal (nunca toca buffers matriciales) y DCE con lista blanca — `Call`, `FDiv`,
`Assert` se conservan SIEMPRE. Aceptación: corpus con salida idéntica bit a bit
opt vs no-opt en oráculo y C99 emitido; idempotencia del listing. 14 tests (`m5`).

## M6 — linking multi-módulo

`import statslib.*;` deja de ser decorativo y pasa a ser el mecanismo real de
composición:

- **Descubrimiento** (`src/app/link.rs`): la clausura de imports se resuelve
  contra archivos hermanos `<dir>/<segmento>.aba`, recursiva. Solo `std.*`
  (stdlib futura) es declarativo; un import real con archivo ausente, un ciclo
  (`cicloa → ciclob → cicloa`) o un `module X;` que no cuadra con el archivo
  son **E0100**. Cota de profundidad 8. El descubrimiento es la ÚNICA E/S de
  archivos del pipeline.
- **Inyección de firmas** (`check.rs` + `env.rs`): las funciones `export` de
  las dependencias entran al entorno del principal con comparación ESTRUCTURAL
  de tipos resueltos. Lo privado o genérico queda en `Env.hidden`: llamarlo da
  **E9990** con hint ("existe en el módulo X pero NO es accesible…"). La sombra
  local manda: si el principal define `duplica`, su `duplica` gana.
- **Fusión del IR** (`src/ir/link.rs`): cada dependencia se baja por separado y
  se fusiona en un único `IrModule` con nombres calificados `{módulo}.{fn}`;
  las llamadas se redirigen (las funciones propias del principal quedan
  intactas) y las constantes entran calificadas. Símbolos C únicos vía
  `san()`: `abaco_cliente_statslib_media`.
- **Backend C**: `emit_module` emite prototipos adelantados de TODAS las
  funciones del módulo fusionado (el principal se emite antes que sus deps) —
  el C emitido compila y enlaza con un driver cualquiera.
- **CLI**: los 5 comandos (`check`, `--exec`, `--emit-ir`, `--emit-c`,
  `--manifest`) operan sobre el PROYECTO completo vía `load_project_ir`.

Biblioteca de aceptación: `examples/statslib.aba` (export `duplica`, `media`,
`suma4`, `redondeo3`; privada `compensa`) y `examples/cliente.aba` (pipeline,
`cierra` con `Result<Decimal<8,3>[s]>`, `total` con matriz flotante). 16 tests
(`m6`): AST de imports, descubrimiento, ciclos, E0100, inyección/visibilidad,
sombra, IR calificado, ejecución cross-module (escalar, Result, matriz) y
enlazado C con gcc.

## M7 — stdlib embebida en el binario (`std.money`, `std.si`)

M6 reservó `std.*` como declarativo; M7 lo hace REAL sin romper el modelo:
la stdlib viaja DENTRO del ejecutable.

- **ROM** (`stdlib/*.aba` + `app::stdlib`): `include_str!` incrusta las
  fuentes `.aba` en el binario — sigue siendo único y sin dependencias.
  El descubridor NUNCA busca `std.*` en disco; `std.money` y `std.si`
  están registrados, un `std.*` desconocido es **E0100**.
- **Nombres punteados**: `module std.money;` (la gramática de RFC-0003
  acepta `ident { "." ident }` en el encabezado).
- **`std.money`** (Exact, sin unidades, sin genéricos): `centavos`
  (half-even), `trunca` (hacia cero), `aplica_tasa` (UN redondeo final),
  `mitad` (divisor literal 2.00 demostrado ≠ 0). La cláusula `where` de
  `Tasa` ES la demostración que acepta el retorno a `Decimal<12,2>`.
- **`where` encadena entre módulos**: el llamador que pasa una tasa sin
  acotar es E0501; con el mismo acotado [0,1], la llamada se acepta
  (comparación estructural ya existente, ahora con intervalos).
- **Sombra local también sobre std**: si el módulo define `mitad`, su
  `mitad` gana en check, IR y C (decidido una sola vez).
- **Corpus histórico resuelto**: `facturacion.aba` importaba
  `std.money.*` y `dinamica.aba` `std.si.*` desde M0 como placeholders —
  hoy resuelven contra la ROM (el corpus lo anticipó).

Cliente de aceptación: `examples/stdcliente.aba` (delega centavos/tasa/
mitad en la ROM, sombra local de `mitad`, `Decimal<13,2>` demostrado por
intervalos). 18 tests (`m7`).

## M8 — genéricos cross-módulo y contraste de cotas (soundness)

M6 documentó "genéricos solo intra-módulo"; M8 lo levanta y, de paso,
cierra un hueco de demostración que existía INTRA-módulo:

- **Inyección con genéricos**: `inject_external` pasa los exports
  genéricos con su `GenericParam` (nombre + cota `1..K`) intactos; solo
  las privadas quedan en `Env.hidden`.
- **Ligadura por unificación**: C se liga con las dims REALES de los
  argumentos (igual que intra-módulo). Las matrices FLOTANTES ahora
  unifican en `assignable_fval` — antes comparaba por igualdad y
  rechazaba `Matrix<3,1>` contra `Matrix<C,1>` (el corpus nunca pasó
  matrices flotantes concretas a un genérico; ahora sí).
- **Contraste de cotas en cada llamada** (el cierre de soundness):
  ligadura CONCRETA fuera de `[lo,hi]` → `E0402` ("la ligadura C=20
  viola la cota declarada 1..16 de sumaN"); paso SIMBÓLICO exige que la
  cota del llamador SUBSUMA la del callee — la prueba del cuerpo solo
  vale dentro de su cota. Antes no se contrastaba nada (un llamador con
  cota más amplia invalidaba silenciosamente la demostración).
- **La ROM también exporta genéricos**: `std.money.sumatoria<C in
  1..10>` suma C montos exactos; el cliente la liga igual que a un
  hermano de disco.
- **IR y C sin cambios estructurales**: el genérico fusionado conserva
  `generic_names`/`dim_sources` calificados y el backend ya pasaba las
  dims como argumentos runtime (`n_C = arg.rows`) desde M3.

Genéricos de aceptación: `statslib.sumaN<C in 1..16>` (f64),
`statslib.suma_exacta<C in 1..8>` (Decimal, alias `Medida` — los alias
NO cruzan módulos: el cliente declara el suyo estructuralmente idéntico),
`std.money.sumatoria<C in 1..10>`. Clientes: `cliente.totalN/totalE`,
`stdcliente.total_partes`. 11 tests (`m8`).

## M9 — stdlib v2: `std.stat` y `std.si`

La ROM (M7) crece de 1 a 3 módulos y consume las dos piezas de M8
(genéricos cross-module) y M7 (cotas `where` encadenadas):

- **`std.stat`** — estadística sobre datos `[s]` (unidades concretas:
  las firmas son monomórficas; la stdlib sirve a quien declara `unit s;`
  — la generalización de unidades es candidato M10):
  - `media<C in 1..64>(v, n : Approx64)`: el CONTEO viaja como parámetro
    dimensionless y el álgebra de unidades flotantes lo trata
    (`[s]/[] = [s]`) — sin conversión Dim→valor (candidato v0.5).
  - `varianza<C in 1..64>(v, n)`: fórmula computacional `E[x²] − m²`
    vía matmul (`v'*v`, orden ascendente) → `[s^2]`.
  - `media_exacta<C in 1..8>(v, n : Conteo)`: UN `'div` half_even cuyo
    divisor `Conteo = Decimal<3,0> where 1..999` demuestra ≠ 0 POR TIPO
    (sin checked). Retorno honesto `Decimal<13,6>`: con n=1 la media es
    la suma completa (8 × 10⁶/10⁶ → 13 dígitos, demostrado).
- **`std.si`** — prefijos SI exactos sobre `Decimal<10,2>` sin unidad:
  `kilo/mega` (×10³/×10⁶, `'round` identity) y `mili/micro/centi`
  (÷10³/÷10⁶/÷10² con escala destino ampliada — exactos sin pérdida).
  Divisores LITERALES: demostrados ≠ 0 por forma (R3).

Consumidores en `examples/stdcliente.aba` (3 imports ROM): media y
varianza flotantes, media exacta (el llamador declara SU `Conteo`
acotado — M7), kilo y micro. 12 tests (`m9`).

## M10 — parámetros `[*]` transparentes a unidades

La limitación que M9 dejó documentada dos veces ("unidades CONCRETAS
`[s]` en las firmas de la stdlib") se levanta para el universo Approx:

- **Sintaxis**: `Approx64[*]` y `Approx64[*^2]` — el comodín es una
  pseudo-unidad `*` que viaja SIMBÓLICO en el `UnitVector` (el parser la
  acepta solo en el bracket de los tipos flotantes; `expand_owned` la
  pasa sin expandir: no es declarable con `unit`).
- **Álgebra simbólica gratis**: los exponentes sobre `*` usan la misma
  aritmética de `UnitVector` — `[*]/[] = [*]`, `[*]·[*] = [*^2]`,
  `[*^2] − [*^2] = [*^2]` — por eso el CUERPO de una función `[*]` se
  verifica sin saber la unidad concreta (probe: media y varianza
  simbólicas pasan antes de existir la ligadura).
- **Ligadura por llamada** (`infer_call`): si la firma del callee lleva
  comodín, la unidad CONCRETA del primer argumento aplicable liga `*`
  para TODA la firma — params y retorno instanciados
  (`substitute_wild`: `[*^k]` → `bound^k`). El retorno hereda la unidad
  y sus potencias; dos params comodín quedan forzados a la MISMA unidad
  (una sola ligadura); unidades mezcladas siguen E0301 ("m ≠ s") — la
  instanciación no las esconde.
- **`std.stat` v3**: `media`/`varianza` son `[*]` — datos `[s]` y `[m]`
  consumen la MISMA función de la ROM sin copiarla; el retorno de la
  varianza ligada a `[m]` es `Approx64[m^2]`. `media_exacta` sigue
  monomórfica `[s]`: el comodín es solo Approx (Decimal con unidad
  implica escala y ABI — candidato v0.5).
- **IR y ABI sin cambios**: las unidades se borran tras el checker —
  `media_muestras` y `media_metros` llaman a la MISMA `std.stat.media`
  calificada en el IR y al mismo símbolo C.

10 tests (`m10`): parse de `[*]`/`[*^2]`, cuerpo simbólico, dos
unidades/una función, cuadrado instanciado, mezcla E0301, std.stat v3,
ejecución `[s]`/`[m]`, IR calificado y corpus completo.

## M11 — Dim→valor: `rows(e)` y `cols(e)`

La restricción artificial que M9 dejó en la API de `std.stat` (el conteo
`n : Approx64` explícito) desaparece: la dimensión REAL se materializa.

- **Builtins contextuales** (`rows(e)`/`cols(e)`, como `sum`): exigen una
  matriz (exacta o flotante) y retornan `Decimal` exacto dimensionless
  con intervalo `[max(1,lo), hi]` — `eval_bounds` sobre la cota de la dim
  (`Dim in lo..hi` del genérico o dim literal). La base 1 del lenguaje
  garantiza lo ≥ 1; el `hi` demostrado hace el resto.
- **Demostración consumible**: en Exact, ese intervalo ES la prueba R3 —
  `sum(v)'div(rows(v), 6, half_even)` sin checked (0 ∉ [1,8]). En
  Approx atraviesa `approx()` (explícito, R4): la división flotante no
  verifica cero estáticamente (E0601 es runtime) y rows ≥ 1 nunca la
  dispara.
- **IR**: los ops `RowsOf`/`ColsOf` existían en listing/interp/backend
  desde M2 SIN productor — M11 los genera (`Kind::Dec`, escala 0; el
  intérprete produce `Val::dec(r, 0)`). El C emite `dst = src.rows;`.
- **`std.stat` v4**: `media`/`varianza`/`media_exacta` sin `n` —
  `sum(v) / approx(rows(v))` y `sum(v)'div(rows(v), 6, half_even)`;
  el tipo `Conteo` desaparece (el encadenado `where` sigue cubierto por
  `std.money` Tasa). Los consumidores de `stdcliente` pierden el
  argumento artificial.

11 tests (`m11`).

## M12 — CStr: cadenas de frontera (O-5)

El ABI C HABLA: `CStr` cruza la frontera del módulo al anfitrión.

- **Fuente**: literal `"…"` con escapes `\"`, `\\`, `\n`, `\t`
  (escape desconocido o cadena sin cerrar → E0900). SOLO literales
  inmutables — sin `std.text`, sin concatenación.
- **Dirección única**: retorno y locales (`let` anotado / `var`); un
  parámetro `CStr` → E9990 al construir la firma. El literal SOLO
  asigna/retorna a `CStr` (E0301) y ningún valor calculado puede
  volverse `CStr` (E0301 — el literal es la única fuente).
- **IR**: `Ins::StrLit` (`Kind::Str`), listing con texto crudo y
  `fn f() -> cstr`; el oráculo produce `Val::Str` (show = texto tal cual).
- **C**: retorno `const char *`, `c_escape` en los literales, driver con
  `fputs`, y cada módulo emite `abaco_{modulo}_error_message(int)` — el
  catálogo canónico del Apéndice B (misma fuente que el checker,
  `DiagCode::catalog()`), con fallback `error desconocido`. El nombre va
  CALIFICADO por módulo: dos `.c` enlazados juntos no colisionan
  (regresión capturada en m12).

14 tests (`m12`).

## M13 — `x'mod(m)`: módulo Ada exacto (O-4)

El residuo de los tramos financieros existe y es demostrado.

- **Semántica Ada**: `r = x − m·⌊x/m⌋` — el signo SIEMPRE lo pone el
  divisor, `|r| < |m|`; EXACTO sobre el dominio entero común (sin
  redondeo ni modo). Identidades: `(-7)'mod(3)=2`, `(-7)'mod(-3)=-1`,
  `7'mod(-3)=-2`. El resto con signo del dividendo (Ada `rem`) queda
  fuera de v0.4.
- **Demostraciones**: precondición E0601 (0 ∉ intervalo(m); `checked`
  conservador), escala F_out = máx(F_x, F_m) por padding, intervalo
  sound `[0,hi_m]`/`[lo_m,0]` — el residuo puede SER 0 (usarlo como
  divisor de `'div` re-exige demostración), unidades idénticas (E0301).
- **IR**: `Ins::Mod` (`Kind::Dec`), listing `v1 = v0.2'mod(v2.2)`;
  FUERA de la lista blanca del DCE (puede abortar — sin trampa).
- **C**: helper `aba_imod` en el preamble (cociente trunc + corrección
  de signo); escalas alineadas con `aba_align` cuando difieren.

13 tests (`m13`).

## M14 — Biblioteca matemática mínima

La deuda de spec de RFC-0003 §2 se paga y el universo flotante habla:

- **`dot(a, b)`**: azúcar (Hadamard + `sum`, SIN IR nuevo); dims idénticas
  (E0401), unidades multiplican, conteo exacto por cotas. El intervalo del
  producto CORRIGE la firma: dot de `Decimal<6,2>` exige retorno
  `Decimal<13,4>` (±299999400.0003).
- **`sum_axis(m, eje)`**: eje 0 → fila 1×C, eje 1 → columna R×1; conteo =
  cota del dim colapsado (E0402). IR `Ins::SumAxis`, helper C
  `aba_matsumaxis(_f)`; `mat_dims_expr` aprendió el brazo (lección: toda
  instrucción productora de matrices necesita brazo allí o el emisor salta
  la función).
- **Math Approx**: `sqrt` exige exponentes pares ([m²]→[m] — la unidad se
  divide); `exp/ln/sin/cos` exigen dimensionless (E0301); el Exact NO tiene
  transcendentes (E9990 — atraviesa `approx()` explícito, R4). C emite
  `<math.h>` con llamadas directas (`ln`→`log`, f32 con sufijo `f`); el
  anfitrión enlaza `-lm`.
- **`'abs` flotante**: preserva unidad y dims (vía `MathFn{which:5}` →
  `fabs/fabsf`).
- **`map` POSTERGADO**: exige funciones de primera clase; el checker lo
  dice por su nombre.

12 tests (`m14`).

## M15 — Iteración honesta (`while` + escritura a elemento)

La brecha que separaba "verificador" de "herramienta" se destranca:

- **`while cond loop … end loop`**: condición `Boolean` puro; NO se exige
  cota demostrable. La cabecera se verifica desde el PEOR CASO (rango
  declarado de los `var` mutables del cuerpo; sin estrechamiento
  post-bucle) y la terminación se registra como OBLIGACIÓN en el
  manifiesto (`AssumeRec{kind: "terminación"}`, R7).
- **Presupuesto en el IR**: `lower_while` = φ del contador (entry 0,
  latch +1) + φ de acumuladores + `Assert c ≤ MAX_ITER` (1 000 000) en la
  cabecera, cond leída sobre los φs — el runtime emite `E0710` al
  agotarlo: `while true` falla en la iteración 1 000 001, no cuelga.
- **`M[i, j] := x` en sitio** (`Ins::SetIndex`): solo matrices `var` con
  almacenamiento LOCAL (init con literal de matriz — asignar un
  parámetro/otra matriz COMPARTE memoria en C → E9990); elemento con
  `assignable_val` propio (Exact-only), índices con reglas de lectura
  (E0403/E0402); intérprete `Rc::make_mut` + C con cast del buffer y
  `aba_abort`.
- **Limitación honesta**: índices dinámicos `lit ± var-de-bucle` en
  escritura → M16 (destranca mediana M17, Jacobi/Newton).

13 tests (`m15`).

## Mapa de archivos

```text
src/
├── lib.rs                    # raíz de la biblioteca (capas públicas)
├── main.rs                   # CLI: suite M0 · archivos .aba · --json
├── domain/
│   ├── units.rs              # UnitVector: mul/div/pow, forma canónica
│   ├── interval.rs           # Interval i128: outward rounding, floor/ceil div, digits
│   ├── decimal.rs            # Num: add/sub/mul/pow/round/div/abs + presupuesto 38
│   ├── dims.rs               # DimExpr: forma canónica lineal, eval_bounds
│   └── diag.rs               # DiagCode E0xxx + Diagnostic con render RFC §10
├── lang/ast.rs               # AST v0.3 con spans (Decimal, var, atributos, export)
├── syntax/
│   ├── lexer.rs              # tokens con spans, literales exactos, multi-carácter
│   └── parser.rs             # descenso recursivo + precedencia climbing (§4/§5)
├── app/
│   ├── env.rs                # expansión de unidades, resolución de tipos, firmas + hidden (M6)
│   ├── infer.rs              # inferencia: literal/bin/call/attr/index/Result/? + FSig/Approx
│   ├── assign.rs             # §3.7 (unidades→escala→rango) + R10 + assignable_fval (Approx)
│   ├── link.rs               # M6: descubrimiento de proyectos (clausura de imports)
│   ├── stdlib.rs             # M7: registro ROM de la stdlib embebida (include_str!)
│   └── check.rs              # orquestación + check_project (inyección de firmas, M6)
├── corpus/
│   ├── mod.rs                # suite de 10 casos + helpers de AST
│   ├── dinamica.rs           # física: Base + 5 mutaciones
│   └── facturacion.rs        # finanzas: Base + 3 mutaciones
└── ir/
    ├── kernel.rs             # semántica exacta única (DVal, div_round, fmt) — espejo del C
    ├── lower.rs              # AST tipado → SSA (φ de cabecera, checked/saturate horneado)
    ├── interp.rs             # oráculo de referencia (presupuesto de pasos/profundidad)
    ├── backend_c.rs          # C99 Exact + ABI (prototipos adelantados para el IR fusionado, M6)
    ├── mem.rs                # presupuesto de memoria estática
    ├── opt.rs                # M5: folding + CSE + DCE conservador
    └── link.rs               # M6: fusión de módulos con nombres calificados {módulo}.{fn}
tests/m0.rs                  # integración M0: la suite del corpus
tests/m1.rs                  # integración M1: ejemplos reales + batería de 28 casos
tests/m2.rs                  # integración M2: IR + oráculo + golden C99 bit a bit
tests/m3.rs                  # integración M3: frontera FFI + manifiesto + memoria
tests/m4.rs                  # integración M4: universo Approx + --prove + golden tolerancia
tests/m5.rs                  # integración M5: folding/CSE/DCE + diferencial bit a bit
tests/m6.rs                  # integración M6: linking multi-módulo (descubrir/inyectar/fusionar/enlazar)
tests/m7.rs                  # integración M7: stdlib ROM (registro, E0100, where encadenado, sombra, C)
tests/m8.rs                  # integración M8: genéricos cross-módulo + contraste de cotas (E0402)
tests/m9.rs                  # integración M9: stdlib v2 (std.stat genérica, std.si exacta, C)
tests/m10.rs                 # integración M10: unidades comodín [*] (álgebra simbólica + ligadura)
tests/m11.rs                 # integración M11: rows/cols (Dim→valor, divisor por cota, C)
tests/m12.rs                 # integración M12: CStr (escapes, E9990/E0301, catálogo en C, e2e sin colisión)
tests/m13.rs                 # integración M13: 'mod Ada (identidades, E0601/E0301/E9990, aba_imod, e2e)
tests/m14.rs                 # integración M14: dot/sum_axis/math Approx (unidades pares/impares, e2e con -lm)
tests/m15.rs                 # integración M15: while (peor caso, E0710, manifiesto) + SetIndex (swaps, alias, e2e)
```
