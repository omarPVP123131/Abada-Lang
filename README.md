# README — Ábaco (`.aba`)

> **Ábaco** es un DSL compilado para *todo lo relacionado a números*: finanzas, física, ingeniería, matrices y estadística. Rendimiento numérico estilo Fortran + exactitud aritmética estilo COBOL/Ada, con verificación estática de dimensiones, unidades, rangos y escalas. Se compila a librerías estáticas con ABI de C que LÚMEN, Zaphyr, Rust o Python enlazan como coprocesador matemático.

## Decisiones de identidad (cerradas por el autor, 2026-11-27)

| Eje | Decisión |
|---|---|
| Nombre / extensión | **Ábaco** (`.aba`) — D5 cerrada |
| Sintaxis | Híbrido Ada/Pascal/COBOL + científico (`is … begin … end nombre;`, literales matriciales, `.*` Hadamard) |
| Objetivo | Todo cómputo numérico certificado, como coprocesador vía ABI C |
| Rigor | Máximo: toda pérdida de información explícita; solo lo exacto puede ser implícito (y se registra) |
| Keywords | **Inglés** (26 reservadas); diagnósticos del compilador en español; identificadores Unicode — O-1 cerrada |
| Indexación | **Base 1** (`M[1,1]` es el primero); rangos `a..b` inclusivos |
| Unidades en literales | Sufijo permitido: `-9.807[m/s^2]` fija el tipo completo del literal |
| Tipo exacto | **`Decimal<D, F>`** (Ronda 3: antes `Fixed`; sin confusión con fixed-point binario) |
| Mutabilidad | **`var`** como única binding mutable; `:=` solo sobre `var` (Ronda 3) |
| Operaciones de precisión | **Atributos Ada** `x'round(2, half_even)`, `x'div`, `x'abs`, `A'transpose` — `<>` solo para genéricos (Ronda 3, cierra O-3) |
| Exportación FFI | Solo `export function` cruza la frontera ABI C (R9) |

> **La sintaxis propia está definida y congelada para M0/M1 — no quedan preguntas de diseño abiertas.**
> Resumen de una página: [`docs/REFERENCIA-SINTAXIS-ABACO-v0.3.md`](docs/REFERENCIA-SINTAXIS-ABACO-v0.3.md)


## Estado del proyecto

| Fase | Estado |
|---|---|
| RFC-0001 (Visión y Arquitectura) | ✅ Borrador para revisión |
| RFC-0002 (Reglas de tipado y semántica) | ✅ Borrador v0.1 — cierra D1–D4 (D5 se cierra en RFC-0003) |
| RFC-0003 (Sintaxis y gramática Ábaco) | ✅ **Borrador v0.3** — sintaxis propia cerrada (Rondas 1+2+3): `Decimal`, `var`, atributos Ada, `export` |
| Tarjeta de referencia de sintaxis | ✅ `docs/REFERENCIA-SINTAXIS-ABACO-v0.3.md` |
| Ejemplos canónicos (`examples/*.aba`) | ✅ Corpus de aceptación de M0–M7 (8 módulos; los imports `std.*` del corpus M0 ya resuelven contra la ROM) |
| **M0: Prototipo del type-checker en Rust** | ✅ **VERDE** — cero deps, 10/10 corpus, 8 mutaciones rechazadas con E0xxx |
| **M1: Lexer + parser + spans + `--diag=json`** | ✅ **VERDE** — los 3 `.aba` reales parsean y verifican desde disco, diagnósticos con línea:columna |
| **M2: IR SSA + intérprete de referencia + backend C99** | ✅ **VERDE** — oráculo de testing diferencial; golden corpus v1: 22+4 vectores exactos, idénticos bit a bit entre oráculo y C99 compilado |
| **M3: frontera FFI + manifiesto de supuestos + memoria estática + primer módulo real** | ✅ **VERDE** — header+ABI C con un check en la frontera, `assume`/`saturate` registrados, presupuesto de memoria por función, `gen/demo_real.c` (física+factura en un solo C) |
| **M4: universo `Approx` + mezclas controladas + `--prove`** | ✅ **VERDE** — f32/f64 IEEE-754 CON unidades/dims verificadas (sin intervalos), E0701 mezcla implícita y de anchos, `approx()`/`exact_checked<P,F>` con half-even y E0702, `--prove` descarga obligaciones por intervalos exactos (sin solver externo), golden Approx con tolerancia documentada (124 tests) |
| **M5: optimizaciones semánticamente transparentes** | ✅ **VERDE** — folding exacto (i128 checked, floats con la operación del oráculo), CSE con mapa de alias (SSA lineal), DCE con lista blanca sin trampas; diferencial bit a bit oráculo↔C99 opt vs no-opt sobre TODO el corpus (138 tests) |
| **M6: linking multi-módulo** | ✅ **VERDE** — `import statslib.*;` real contra archivos hermanos (clausura con ciclos→E0100, cota 8), firmas `export` inyectadas con comparación estructural (privada/genérica → E9990 con hint), IR fusionado con nombres calificados `{módulo}.{fn}` y símbolos C únicos; biblioteca real `statslib` + `cliente` |
| **M7: stdlib embebida (`std.money`, `std.si`)** | ✅ **VERDE** — `std.*` deja de ser declarativo y resuelve contra la ROM dentro del binario (`include_str!`, cero deps, binario único); `std.*` desconocido → E0100; `module std.money;` punteado; las cláusulas `where` ENCADENAN entre módulos (la demostración del llamador acepta la llamada); sombra local también sobre std; half-even/trunca/`'div` con golden propio |
| **M8: genéricos cross-módulo + contraste de cotas** | ✅ **VERDE** — se levanta la limitación M6: las firmas genéricas exportadas cruzan con su `GenericParam` intacto; ligadura por unificación con dims reales; SOUNDNESS: las cotas del callee se contrastan en cada llamada (concreta fuera de rango → E0402, paso simbólico exige subsumpción); matrices flotantes ahora unifican dims en `assignable_fval` (hueco preexistente cerrado); la ROM también exporta genéricos (`std.money.sumatoria`) |
| **M9: stdlib v2 — `std.stat` y `std.si`** | ✅ **VERDE** — la ROM crece a 3 módulos: `std.stat` (media flotante GENÉRICA con conteo dimensionless — `[s]/[]=[s]` por álgebra, varianza `E[x²]−m²`, media EXACTA con divisor `Conteo where 1..999` cuya demostración R3 vive en el TIPO y encadena) y `std.si` (prefijos ×10^k/÷10^k exactos con UN redondeo documentado); retorno honesto `Decimal<13,6>` demostrado (n=1 → suma completa) |
| **M10: parámetros `[*]` transparentes a unidades** | ✅ **VERDE** — se levanta la limitación de M9: `Approx64[*]` declara un parámetro con unidad COMODÍN (pseudo-unit `*` simbólico); el cuerpo se verifica con la álgebra existente (`[*]/[]=[*]`, `[*]·[*]=[*^2]`) y la unidad CONCRETA del argumento liga `*` en cada llamada — el retorno hereda la ligadura y sus potencias (`[*^2]→u^2`); `std.stat.media/varianza` sirven a datos `[s]`, `[m]`, … SIN copiar funciones; mezclas siguen E0301; alcance Approx (Decimal con unidad = v0.5) |
| **M11: Dim→valor (`rows`/`cols`)** | ✅ **VERDE** — la dimensión REAL se materializa como Decimal exacto con intervalo `[1,hi]` demostrado por la cota (`Dim in lo..hi` o dim literal); en Exact ES la demostración R3 (`x'div(rows(v),…)` sin checked); en Approx atraviesa `approx()`; los ops IR `RowsOf`/`ColsOf` (muertos desde M2) por fin se generan; `std.stat` v4 sin el conteo explícito `n` — la API artificial desaparece (214 tests) |
| **M12: `CStr` — cadenas de frontera (O-5)** | ✅ **VERDE** — literales inmutables con escapes, SOLO retorno (un parámetro `CStr` → E9990); el literal solo se vuelve `CStr` (E0301 en otro destino) y ningún valor calculado puede; IR `StrLit`/`Val::Str`, C `const char *` + `fputs`; el catálogo de E-codes del Apéndice B viaja en cada módulo como `abaco_{mod}_error_message` — dos módulos enlazados sin colisión; la motivación de O-5 (`aba_error_message`) queda cubierta (228 tests) |
| **M13: `x'mod(m)` — módulo Ada exacto (O-4)** | ✅ **VERDE** — r = x − m·⌊x/m⌋ con el signo del divisor y |r| < |m|, EXACTO sin redondeo (escala = máx de las escalas por padding); precondición E0601 demostrada (0 ∉ intervalo(m), `checked` conservador); intervalo sound `[0,hi_m]`/`[lo_m,0]` — el residuo puede ser 0 y como divisor re-exige demostración; unidades idénticas (E0301); solo escalares Exact; IR `Ins::Mod` fuera del DCE + C `aba_imod`; O-4 CERRADO (241 tests) |
| **M14: biblioteca matemática mínima** | ✅ **VERDE** — deuda de spec cerrada: `dot(a,b)` (Hadamard+sum; unidades multiplican `[m]·[m]→[m²]`; el intervalo del producto CORRIGE la firma — dot de `Decimal<6,2>` exige `Decimal<13,4>`) y `sum_axis(m,eje)` (fila 1×C / columna R×1 con conteo demostrable); math Approx: `sqrt` exige exponentes PARES ([m²]→[m]), `exp/ln/sin/cos` dimensionless, `'abs` flotante; el Exact no tiene transcendentes (R4: atraviesa `approx()`); C con `<math.h>`+`-lm`; `map` postergado (HOFs) (253 tests) |
| **M15: iteración honesta — `while` + `M[i,j] := x`** | ✅ **VERDE** — la brecha que separaba "verificador" de "herramienta": `while cond` SIN cota demostrable — la cabecera se verifica desde el PEOR CASO (rango declarado de los `var` mutables, sin estrechamiento post-bucle; el acumulador que crece exige `assume`) y la terminación es obligación R7 en el manifiesto; IR φ contador + `Assert ≤ MAX_ITER` (1 000 000) → `E0710` al agotarlo (`while true` falla demostrablemente, no cuelga); escritura a elemento EN SITIO con almacenamiento LOCAL obligatorio (alias → E9990: en C comparte memoria), elemento Exact-only, límites E0403/`aba_abort`; destranca mediana (M17) y Jacobi/Newton; dinámicos `lit ± var` → M16 (266 tests) |

## Documentos

- [`docs/rfc/RFC-0001-arquitectura-y-vision.md`](docs/rfc/RFC-0001-arquitectura-y-vision.md) — Visión, 4 pilares, pipeline y decisiones abiertas (original del autor, verbatim).
- [`docs/rfc/RFC-0002-reglas-de-tipado-y-semantica.md`](docs/rfc/RFC-0002-reglas-de-tipado-y-semantica.md) — Reglas precisas de `Fixed<D,F>`, universos Exact/Approx, semántica de intervalos, solver de dimensiones, diagnósticos, "why not X", plan M0–M4.
- [`docs/rfc/RFC-0003-sintaxis-y-gramatica-abaco.md`](docs/rfc/RFC-0003-sintaxis-y-gramatica-abaco.md) — Principios sintácticos, léxico, EBNF v0.1, tabla de precedencia, control de flujo, rigor máximo en práctica (R1–R8), errata RFC-0002 §5.2, puntos abiertos O-1..O-7.

## Ejemplos canónicos (corpus de aceptación)

- [`examples/dinamica.aba`](examples/dinamica.aba) — física: matmul con unidades `[kg]·[m/s^2]→[N]`, suma con cota genérica, acumulador de bucle con `checked`, literales matriciales.
- [`examples/facturacion.aba`](examples/facturacion.aba) — finanzas: IVA con `Result`, tasas por volumen sin coerción, divisas con procedencia `Fuente<T>` y cancelación dimensional.

El prototipo M0 debe aceptar exactamente estos dos módulos (como AST construidos a mano) y emitir `E0301/E0401/E0501` ante mutaciones.

## Estructura del repositorio

```text
checker/            # M0–M7: checker + IR SSA + oráculo + backend C99 + linking + stdlib ROM (Rust, cero deps) — VERDE
  ├── src/domain/         # Las 4 álgebras puras: units, interval, decimal, dims + diag
  ├── src/lang/           # AST v0.3 con spans (+ imports capturados, M6)
  ├── src/syntax/         # M1: lexer + parser recursivo descendente
  ├── src/app/            # Pipeline: env → infer → assign → check (+ manifiesto)
  │   ├── app/link.rs          # M6: descubrimiento de proyectos (clausura de imports)
  │   ├── app/stdlib.rs        # M7: registro de la stdlib embebida en el binario
  ├── src/corpus/         # Módulos canónicos + 8 mutaciones de rechazo
  ├── src/ir/             # M2: SSA + oráculo + backend; opt.rs (M5) + link.rs (M6)
  │   ├── ir/opt.rs            # M5: folding + CSE + DCE conservador (oráculo como contrato)
  │   ├── ir/link.rs           # M6: fusión de módulos con nombres calificados
└── tests/              # m0 + m1 (28) + m2 (10) + m3 (13) + m4 (24) + m5 (14) + m6 (16) + m7 (18) + m8 (11) + m9 (11) + m10 (10) + m11 (11: rows/cols)
stdlib/             # M7–M9: fuentes .aba de la stdlib EMBEBIDA (include_str!): money, si, stat
examples/           # Corpus de aceptación .aba: dinamica, facturacion, patrones, presupuesto, simstat + statslib/cliente (M6) y stdcliente (M7)
docs/rfc/           # Especificaciones (RFC-0001/0002/0003)
docs/REFERENCIA-SINTAXIS-ABACO-v0.3.md   # Tarjeta de una página
```

## Convenciones

- Idioma de la documentación: español; keywords del lenguaje en inglés (votación O-1 de RFC-0003 antes de M1).
- Diagnósticos con códigos estables `E0xxx` (catálogo: RFC-0002, Apéndice B).
- `--` para comentarios en `.aba`; literales siempre decimales exactos.
