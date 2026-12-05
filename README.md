# Ábada

**Ábada es un lenguaje verificado para aritmética exacta.** Programas `.aba`
cuyos números jamás pierden un dígito sin que el compilador lo vea: decimales
de presupuesto declarado, intervalos demostrados, unidades dimensionales,
matrices de dimensiones acotadas y errores cuantificados como parte del
tipo. Cada programa se verifica **automáticamente** — sin tácticas, sin
pruebas manuales — o se rechaza con un diagnóstico de calidad industrial
(código estable `E0xxx`, span, contexto, notas y ayuda).

```aba
module nomina;

import std.money.*;

type Salario = Decimal<8, 2>[USD] where 0.00 .. 999999.99;

export function quincena(s : Salario) -> Result<Decimal<10, 2>[USD]> is
begin
    return checked(s / 2 + s'round(2, half_even) * 0);
end quincena;
```

---

## Garantías del checker

| Garantía | Cómo |
|---|---|
| **Decimal exacto** | `Decimal<P, F>`: mantisa `i128` con presupuesto de dígitos **en el tipo**; ningún número del Exact viaja en flotante |
| **Redondeo explícito** | `'round(f, modo)` obligatorio para estrechar escala (5 modos §3.5); `'div` con modo documentado |
| **Intervalos demostrados** | cada expresión lleva `[lo, hi]` propagado; `x − x = 0` exacto (M25); contratos `where` verificados (E0501) |
| **Unidades dimensionales** | `unit N = kg * m / s^2`; unidades incompatibles → E0301 con contraejemplo |
| **Dimensiones acotadas** | `Matrix<N, 1, T>` con genéricos `: Dim in 1..1024` y cotas demostradas (E0402) |
| **Errores cuantificados** | divisores con cero posible → `checked(...)` obligatorio (E0601); NaN/Inf confinados al universo `Approx` (E0701 prohíbe mezclar) |
| **Procedencia** | `Fuente<T>`: el dato sin verificación es invisible salvo `.valor()` explícito (E0303) |
| **Datos externos honestos** | `leer_csv<D, F>("ruta", R, C)`: CSV exacto a mantisa/escala (sin exponente, sin flotante); el archivo que no cuadra es **E0802** |
| **Azar reproducible** | `std.random`: LCG ANSI C con período completo 2³¹ y `'mod` de forma exacta; misma semilla → mismos oráculos bit a bit |

## Inicio rápido

```bash
cd checker
cargo build --release            # cero dependencias externas — solo std
cargo test --release --workspace # 609 tests: unit por crate + m0…m46 e2e
```

El binario único `target/release/abada_checker` hace todo:

```bash
B=checker/target/release/abada_checker

$B examples/facturacion.aba                  # verificar (o diagnósticos E0xxx)
$B --exec examples/facturacion.aba total ""  # ejecutar con el oráculo exacto
$B --fmt examples/analisis.aba               # forma canónica (invariante parse∘fmt∘parse = parse)
$B --emit-c examples/eigen.aba > eigen.c     # backend C99 Zero-Heap + ABI documentada
$B --exec examples/cargador.aba total ""     # leer_csv: 34.875 exacto desde datos.csv
$B --prove examples/simstat.aba              # descarga obligaciones assume demostrables
$B --audit examples/auditoria.aba            # superficie de confianza: kernel, contratos, assumes, externals

$B lsp                                       # servidor LSP (diagnósticos, fmt, hover, definition)
$B pkg install mi-paquete/                   # gestor de paquetes (vendor + lock determinista)
$B pkg verify   mi-paquete/                  # hashes íntegros + proyecto verifica
```

## Arquitectura

Workspace de **siete crates** con dependencias unidireccionales (hoja → raíz):

```text
   abada-domain      las cuatro álgebras puras + diagnósticos + JSON
      ↑
   abada-lang        AST + forma canónica (invariante parse∘fmt∘parse = parse)
      ↑
   abada-syntax      lexer con spans + parser EBNF
      ↑
   abada-app         pipeline de verificación (env → infer → assign → check)
      ↑                ↑
   abada-ir         abada-tools
   IR SSA, intérprete,   LSP · gestor de paquetes · corpus
   backend C99
      ↑                ↑
   abada_checker    (facade + CLI único)
```

| Crate | Responsabilidad |
|---|---|
| `abada-domain` | decimal exacto (38 dígitos, `i128`), intervalos, unidades, dims lineales, diagnósticos `E0xxx`, JSON mínimo, modos de redondeo |
| `abada-lang` | el AST como datos + el formateador canónico (M26) |
| `abada-syntax` | lexer (spans 1-based) y parser recursivo descendente (precedencia §5) |
| `abada-app` | entorno, inferencia con intervalos demostrados, regla de asignación §3.7, linking (hermanos + `vendor/`), stdlib ROM embebida |
| `abada-ir` | bajada a SSA con formas φ, plegado constante, intérprete de referencia, backend C99 Zero-Heap, núcleo exacto compartido Rust/C |
| `abada-tools` | LSP (diagnósticos, formatting, hover con firma inferida, definition, highlight, watch), gestor de paquetes (O-6), corpus de pruebas |
| `abada_checker` | facade con la API histórica + CLI único |

Documentación completa: [`docs/ARQUITECTURA.md`](docs/ARQUITECTURA.md) ·
[`docs/ABADA-VS-LEAN.md`](docs/ABADA-VS-LEAN.md) (vs. Lean, el asistente de
demostración) · los cuatro RFC vivos en [`docs/rfc/`](docs/rfc/) ·
[GOLDEN-CORPUS](docs/GOLDEN-CORPUS-v1.md) (oráculos exactos, vectores 1–177) ·
[EVALUACION-MADUREZ](docs/EVALUACION-MADUREZ-v0.4.md).

## El modelo de errores

Los diagnósticos son parte del producto (RFC-0002 §10): código **estable**,
span real del lexer, contexto jerárquico (`módulo > función > sentencia`),
notas con los valores que el solver conocía y ayuda de corrección.

| Familia | Ejemplos |
|---|---|
| E01xx (proyecto) | E0100 linking · E0101 `Decimal` imposible · E0102 presupuesto excedido |
| E02xx (escala/tipo) | E0203 falta `'round` · E0204 orden `checked` · E0205 anotación que finge |
| E02xx (contratos, M34) | E0206 propiedad desconocida · E0207 aridad `ensures` · E0208 cuerpo no decidible · **E0209 call site viola la propiedad (contraejemplo)** · E0210 duplicada |
| E03xx (unidades) | E0301 incompatibles · E0303 procedencia |
| E04xx (dims) | E0401 no unificables (con contraejemplo) · E0402 cota ausente · E0403 índice |
| E05xx–E07xx (rango/errores) | E0501 intervalo no cabe · E0601 divisor nulo · E0701 mezcla Approx/Exact |
| E08xx (recursos/datos + 'deriv) | E0801 presupuesto de memoria · **E0802 datos externos incompatibles** · E0806 modelo no derivable · E0807 derivada mal dirigida · E0808 operación no derivable |
| PKG-E (paquetes, M31+M46) | PKG-E0100…E0300: manifiesto, lock, vendor manipulado, proyecto · PKG-E0400…E0404: registro — no encontrado, sin dirección, índice corrupto, versión inmutable, manipulado |

## Estado

**1.0.0-rc.1** — hito M56 cerrado: **EL CONGELAMIENTO**. La rc de la 1.0
no añade features: PROMETE. La gramática queda **CONGELADA** (RFC-0003
v1.0: todo cambio sintáctico posterior es un RFC de compatibilidad), los
diagnósticos quedan **ESTABLES** (RFC-0002: los E0xxx/E9xxx son API
pública prometida; `abapkg-v1` congelado), el **CHANGELOG.md** canónico
formaliza la historia (38 secciones, una por tag), el
**TUTORIAL-5-minutos** abre la puerta a los 32 ejemplos y **la bestia de
un cuerno tiene su dibujo** (`docs/logo-abada.png`). La batería m56
VIGILA el freeze (hasta la versión en compile-time). Cambios de
producto: NINGUNO — solo la versión. Solo fixes hasta `v1.0.0`: el CI de
release prueba la rc en los 3 OS durante al menos 2 semanas.
739 tests, 0 warnings, humo 32/32.

**v0.9.3** — hito M55 cerrado: **LA DECISIÓN UTF-8 — EL BYTE INDIVISIBLE
PARA SIEMPRE**. No es un feature: es la frontera de identidad congelada.
`Char` es UN byte exacto (0..255) para siempre; las cadenas SON
secuencias UTF-8 de bytes; el lenguaje NUNCA segmenta grafemas ni
decodifica UTF-8 — la segmentación pertenece a una biblioteca del
usuario (vía paquetes sobre `byte(s, i)`), jamás al núcleo ni a la ROM.
Las cinco razones: la identidad, cero dependencias (las tablas de
grafemas son enormes y móviles — matarían el determinismo), el espejo C
exacto (`strlen`/`strcmp` son bytes; NUL ausente), la honestidad
(`largo` dice BYTES y nunca miente) y que UTF-8 ya funciona («Ábada» =
6 bytes). El contrato: RFC-0002 §3.10 (v0.3.51). Los invariantes los
vigila la suite m55 — incluido el propio RFC: si el documento pierde
la sección, la suite avisa. El humo completo (32 clientes) queda
hard-lockeado en la suite. 732 tests, 0 warnings, humo 32/32
(utf8.aba es el 32º cliente — la frontera como documento ejecutable).

**v0.9.2** — hito M54 cerrado: **SISTEMAS RÍGIDOS + AJUSTE NO LINEAL** —
la sexta pieza de la lección mathlib para el físico. std.ode gana la
FAMILIA IMPLÍCITA: Euler hacia atrás con la ecuación implícita resuelta
EN FORMA CERRADA sobre Decimal (un solo redondeo por paso; el divisor
1+k·h ≥ 1 DEMOSTRADO por intervalo — A-estable POR TIPO), el sistema 2×2
de dos tanques por Cramer exacto (det en checked → E0601; el total y+v
se conserva) y pasos adaptativos demostrables (estimador de paso doble
EXACTO + presupuesto acotado). El par de estabilidad: a z=4 el RK4
multiplica ×5 por paso y `evoluciona<12>` es `Err(E0501)` mientras el
implícito divide ÷5 y `evoluciona_implicita<12>` = 0.000000409600
EXACTO. std.fit gana el ajuste NO LINEAL: Michaelis-Menten con dos
puntos resuelta en forma cerrada por eliminación por cociente — cero
iteraciones, colineales → E0601, df = 0 declarado (el ajuste interpola).
719 tests, humo 31/31 (rigido.aba 30º, cinetica.aba 31º).

**v0.9.1** — hito M53 cerrado: **COTAS INLINE EN LA FIRMA (O-7)**:
`Decimal<D, F> where lo .. hi` en parámetros, retorno y elemento de
`Matrix` — la firma ES el contrato, sin tipos intermedios. Obliga al
llamador (E0501 con el rango mostrado), es el destino del retorno,
sustenta la descarga de `ensures` en la firma y VIAJA con el paquete
(el consumidor la verifica y la respeta). El hover muestra la cota.
698 tests.

**v0.9.0** — hitos M0…M52 cerrados: **EL CONTRATO VIAJA (M52)**: el
paquete registra su contrato (props/ensures/assume) en el índice del
registro y la inmutabilidad de la versión se extiende AL CONTRATO
(PKG-E0405 — un contrato alterado bajo la misma versión no pasa); el
call site del consumidor descarga la postcondición del paquete (E0209
con contraejemplo aunque la propiedad viva en otro módulo). Y la
infraestructura del proyecto crece: CI en Linux/macOS/Windows y release
automática por tag (binarios de los tres OS verificados con la suite
completa antes de publicar — `.github/workflows/`). El camino al 1.0
queda fijado en `docs/CAMINO-1.0.md`.

**v0.8.2** — hitos M0…M51 cerrados: **EL RENOMBRE — Ábaco → Ábada: mismo lenguaje, misma extensión `.aba`, mismo ABI `aba_*` — solo cambia la identidad. «Ábaco» es genérico (está en todos los diccionarios); Ábada es IDENTIDAD PROPIA: la bestia de un cuerno del bestiario español (el rinoceronte de las cortes renacentistas, llamado «ábada» en castellano) y — criterio de adopción — el nombre con MENOS colisiones en software: Abax es una cotizada noruega de flotas con API pública, Abaris tiene SaaS de ECM y consultoras, Abacum es una FP&A con Series B de €52.5M; ábada no lo usa NADIE (M51)**. Crates `abada-*`, binario `abada_checker`, VSIX `abada-lang`, paquetes `abada.pkg` + `abada.lock`, id de lenguaje LSP `abada`. Los vectores no cambian NI UNO: `Ábada` = 6 bytes UTF-8, exactamente como `Ábaco` — la honestidad del byte se conserva byte a byte. La historia no se reescribe: los 32 tarballs `abaco-v*` y las versiones históricas de los docs conservan su nombre.

**v0.8.1** — hitos M0…M50 cerrados: **CHAR Y STRINGS — el texto exacto se puede medir: `Char` es UN byte EXACTO de la frontera (literal `#a`, solo ASCII — `#á` son DOS bytes UTF-8 y el byte es INDIVISIBLE; NUL prohibido: así strlen/strcmp de C son el ESPEJO exacto); el byte NO es aritmético (R5) — `codigo(c)` con intervalo [0,255] DEMOSTRADO y `char(n)` con E0903 son el puente explícito byte↔código; CUATRO medidas exactas — `largo(s)` (bytes honestos, UTF-8 sin mentiras; el literal compone CONOCIDO → intervalo [n, n]), `byte(s, i)` (base 1 como las matrices, E0403 estático cuando el literal permite la demostración), `char(n)`, `codigo(c)`; la comparación de la frontera es byte-lexicográfica (strcmp espejo) sin mezclas; `texto()` acepta Char; `examples/textos.aba` es el 29º cliente (M50)**:

**v0.8.0** — hitos M0…M49 cerrados: **la POSTCONDICIÓN del destilado de Lean — `ensures positivo(resultado)`: el identificador reservado `resultado` liga al VALOR DE RETORNO dentro de la descarga (E0209 honesto en cada call site, E0211 estático si el retorno no es escalar Exact) + and/or/not VERIFICADOS en los cuerpos de las propiedades (AND exige ambos, OR basta con uno — sound con intervalos conservadores; E0902 sin coerción) + la CADENA COMO PARÁMETRO de frontera (CStr entra: passthrough exacto `const char *`, sin que el checker vea el contenido) + la extensión VS Code (VSIX abaco-lang-0.7.0: semanticTokens con comentarios, documentSymbol completo, go-to-def a la stdlib REAL, formatter que conserva la trivia) + FUZZING determinista del lexer/formatter (bytes arbitrarios → no panic; idempotencia también en el corpus fuzzeado) (M49)**:

**v0.7.0** — hitos M0…M48 cerrados: **las TRES fronteras de arquitectura §6 caídas a la vez — (1) la TRIVIA del lexer en el AST: los comentarios `--` sobreviven al formateador canónico (`--fmt` conserva el banner, las notas antes de cada decl y los trailing de línea; IDEMPOTENTE byte a byte sobre TODO el corpus: fmt(fmt(x)) == fmt(x)) y el AST porta el span de module/unit/type/const; (2) el LSP con scopes de referencia REALES: `documentSymbol` lista TODAS las declaraciones (unit/type/const/function), `semanticTokens/full` con la leyenda completa — keyword/type/function/variable/parameter/number/string/**comment**: la trivia es código para el editor — `documentHighlight` respeta el scope (el param `x` de f no se resalta dentro de g) y go-to-def de la ROM salta al archivo REAL `stdlib/*.aba` en disco; (3) `texto(e1, e2, …)`: composición de texto EXACTA que produce una cadena de frontera con el MISMO render verificado de M44 — el C emitido es espejo byte a byte del intérprete y un flotante Approx dentro del texto es E9990 honesto (M48)**:

**v0.6.5** — hitos M0…M47 cerrados: las 6 robos ENTREGADAS (M42) + los intervalos de primera clase (M43) + la salida de texto exacta (M44) + la errprop simbólica pura — `f'deriv(p, v1, …, vn)`: la sensibilidad se DERIVA del modelo (M45) + el registro remoto de paquetes — publish/fetch/list con versión INMUTABLE y hash verificado: el registro no puede mentir y el módulo descargado corre el mismo pipeline verificado (M46) + **los intervalos CON unidades y como parámetro: el literal `a..b` porta la unidad común de sus extremos, la anotación `intervalo[u]` es CONTRATO en retorno/parámetros/let, el parámetro `intervalo` es de primera clase (IR/ABI C/intérprete) y la aritmética compone unidades — m/s²·s² → m (M47)**: `print(e1, e2, …)` renderiza el valor verificado — no hay un «valor de display» distinto del valor calculado: núcleo exacto (M0–M2), pruebas y linking
(M3–M6), stdlib ROM (M7–M9), universos Exact/Approx (M4/M14), raíces y mod
(M13/M22–M24), RNG determinista (M24), identidad de intervalos (M25),
formateador canónico (M26), LSP completo (M27–M29), I/O de datos (M30),
gestor de paquetes (O-6, M31), Monte Carlo real (M32), workspace
profesional (M33), **`property`/`ensures` — el destilado de Lean: la
propiedad se nombra y el solver de intervalos es la táctica que la
descarga en la firma y en cada call site (M34)**, **`abada audit` — la
superficie de confianza a lo `#print axioms` + watermark de assumes en
`abada.lock` (M35)**, **`std.physics` — la lección mathlib para el
físico: constantes SI exactas por definición + propagación GUM exacta
(M36)**, **`std.errprop` — propagación GUM por el modelo de medición: las sensibilidades de los modelos comunes en cuadratura exacta; ρ = 4.0000 ± 0.0050 g/cm³ todo exacto (M37)**, **`std.fit` — mínimos cuadrados EXACTO sobre Decimal: la recta de calibración sobre las sumas suficientes con s por la identidad de las sumas y u_m/u_b por errprop; el ajuste recupera R₀ = 100 Ω y 0.4 Ω/°C todo exacto (M38)**, **`std.ode` — RK4 con paso EXACTO sobre Decimal: cuatro redondeos declarados por paso, decaimiento con P(z) exacto, proyectil con cinemática exacta y armónico con el error del método documentado (M39)**, **la frontera única Exact↔Approx — `approx()` y `exact_checked<P,F>` con unidades cruzando el puente, Err(E0702) honesto para NaN y prueba diferencial Rust/C bit a bit (M40)**, **mensajes-sugerencia — cada E0xxx sugiere la corrección: el registro canónico por código respalda al render, la ayuda específica manda y ningún error llega sin su corrección (M41)**.

**666 tests verdes** (`cargo test --release --workspace`), 0 warnings,
humo 29/29 clientes, prueba diferencial Rust/C bit a bit con gcc — el
formatter conserva los comentarios y es idempotente byte a byte sobre el
corpus completo Y sobre el corpus FUZZEADO (m49f: bytes arbitrarios no
tumbarán jamás el proceso), el texto compuesto es espejo exacto Rust/C y
el BYTE de la frontera es indivisible (largo/byte/char/codigo, M50).

## Licencia

Doble licencia, como Rust: **MIT OR Apache-2.0** — usa Ábada bajo la que
prefieras ([LICENSE-MIT](LICENSE-MIT) · [LICENSE-APACHE](LICENSE-APACHE)).
