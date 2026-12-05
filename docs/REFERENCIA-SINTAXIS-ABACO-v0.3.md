# Ábada (`.aba`) v0.3 — Tarjeta de Referencia de Sintaxis

> **El lenguaje de dominio para todo lo relacionado a números** — finanzas, física, ingeniería, matrices, estadística — con verificación total al compilar: dimensiones, unidades, rangos y escalas. Compila a librería estática con ABI de C (coprocesador certificado).
>
> Especificación completa: `docs/rfc/RFC-0003-sintaxis-y-gramatica-abaco.md`

## Identidad (decisiones cerradas por el autor — 3 rondas)

| Decisión | Valor |
|---|---|
| Estilo | Ada/Pascal/COBOL + científico (`is begin … end nombre;` — conservado por decisión) |
| Objetivo | Todo cómputo numérico certificado, vía ABI C |
| Rigor | **Máximo: toda pérdida explícita**; solo lo exacto es implícito |
| Keywords | Inglés (28 reservadas) · diagnósticos en español · identificadores Unicode |
| Indexación | **Base 1** (`M[1,1]` = primero); rangos `a..b` inclusivos |
| Unidades | En tipos **y como sufijo de literales** (`-9.807[m/s^2]`) |
| FFI | Solo `export function` cruza la frontera ABI C |
| Tipo exacto | **`Decimal<D, F>`** (no "Fixed": es decimal, coma fija, escala 10^−F) |
| Intervalos | **`intervalo`** / **`intervalo[u]`** de primera clase (M43/M47): el literal `a..b` hereda la unidad común de los extremos y `[u]` la CONTRATA en la firma |
| Mutabilidad | **`var`** es la única binding mutable; `:=` solo sobre `var` |
| Precisión | **Atributos Ada**: `x'round(2, half_even)` — `<>` queda solo para genéricos |

## Esqueleto de un módulo

```text
module nombre;                          -- obligatorio, sin cierre (el archivo delimita)

import std.money.*;                     -- importación (wildcard opcional)

unit USD;                               -- unidad base
unit N = kg * m / s^2;                  -- unidad derivada (álgebra de exponentes)

type PrecioUSD = Decimal<10, 2>[USD] where 0.00 .. 1000000.00;
--              |           |     |      +-- rango demostrable (cota where)
--              |           |     +--------- unidad (vector de exponentes)
--              |           +--------------- escala F (decimales exactos)
--              +--------------------------- dígitos totales D (D ≤ 38)

const IVA : Impuesto = 0.16;            -- constante verificada

export function aplicar_iva(sub : Decimal<20, 2>[USD], tasa : Impuesto) -> Result<PrecioUSD> is

-- O-7: cotas INLINE en la firma — el parámetro (o el retorno, o el
-- elemento de un Matrix) lleva SU contrato sin bautizar un tipo:
-- function saldo (a : Decimal<6, 2> where 0.0 .. 100000.0, b : Decimal<6, 2> where 0.0 .. 500.0) -> Decimal<8, 2>
begin                                     -- export = cruza la frontera ABI C
    ...
end aplicar_iva;                          -- cierre nominal (P1: auditable sin IDE)
```

## Sentencias

```text
let x = expr;                           -- enlace inmutable; inferencia completa
let x : Tipo = expr;                    -- anotación OPCIONAL = aserción verificada (E0205 si difiere)
var acc : Tipo = init;                  -- ÚNICA binding mutable; anotación OBLIGATORIA (presupuesto)
acc := acc + delta;                     -- ÚNICA asignación: solo sobre var
return expr;
if c then ... elsif c2 then ... else ... end if;
case r is when Ok(v) => ... when Err(e) => ... end case;   -- desempaquetado obligatorio
for i in 1..N loop ... end loop;        -- rango inclusivo, base 1
while c loop ... end loop;
checked(x)?                             -- propagación de Result al retorno
```

## Operadores (precedencia de mayor a menor)

| Nivel | Operadores | Semántica |
|---|---|---|
| 1 | `f(x)`  `f<8>(x)`  `M[i, j]`  `x'attr(...)` | llamada, genéricos, índice base 1, atributos |
| 2 | `^` | potencia entera (presupuesto de dígitos / exponentes de unidad) |
| 3 | `-` `not` | unarios |
| 4 | `*` `/` `.*` `./` | `*` = **matmul verificado**; `.*` `./` = elemento a elemento |
| 5 | `+` `-` | exigen igualdad de unidades y dimensión |
| 6 | `=` `/=` `<` `<=` `>` `>=` | sin coerción (R5) |
| 7–8 | `and` `or` | booleanos |
| 9 | `?` | propagación de `Result` |

## Literales

```text
0.16        1_000_000.00      -- decimal exacto, SIEMPRE (jamás flotante binario)
-9.807[m/s^2]                 -- sufijo de unidad: fija el tipo completo del literal
0[J]                          -- el cero se adapta a cualquier escala del contexto
[ 1.000, 2.500 ; 3.300, 0.150 ]   -- literal de matriz: "," columnas, ";" filas
```

## Atributos y estrategias (el corazón del rigor máximo)

| Forma | Efecto |
|---|---|
| `x'round(F, modo)` — modo ∈ `half_even, half_away, floor, ceiling, truncate` | estrecha la escala con política explícita |
| `x'div(y, F, modo)` / `checked(x'div(...))` | división con política; divisor ≠ 0 demostrado o `Result` |
| `x'abs` · `A'transpose` · `x'sqrt(F, modo)` (M17) · `x'nroot(n, F, modo)` (M19: raíz N-ésima EXACTA — sin empates por paridad; unidad con exponentes múltiplos de n) | exactos |
| `checked(e)` → `Result` | rango no demostrable: el llamador decide |
| `saturate(e)` | recorte a límites (registrado; no usar en dinero) |
| `assume(e)` | contrato con obligación de prueba en el manifiesto |
| `approx(e)` / `exact_checked<P,F>(e)` | frontera Exact → Approx / Approx → Exact |
| widening de escala, `sum`, `.*` | exactos → pueden ser implícitos (se registran) |

*Regla mental: **el atributo transforma el valor; la estrategia transforma el contrato.*** (Por eso `'round` es atributo y `checked` es llamada.)

## Lo que el compilador demuestra solo

- **Dimensiones**: `cols(A) = rows(B)` antes de `A * B`; índices literales en `1..R`/`1..C` (`E0403` si no)
- **Unidades**: `[kg]·[m/s^2] → [N]` se expande y verifica automáticamente (`E0301` si difieren)
- **Rangos**: intervalos propagados (aritmética afín); cotas `where` consumidas como demostraciones (`E0501` si no caben); **intervalos de primera clase CON unidades — el contrato `intervalo[u]` se verifica en retorno, parámetros y call-site (`E0301`), las proyecciones `'lo`/`'hi`/`'width` portan la unidad y la aritmética la compone (M47)**
- **Escalas**: promoción exacta `Decimal<D1,F1>·Decimal<D2,F2> → Decimal<D1+D2, F1+F2>` (`E0203` si falta `'round`)
- **Anotaciones**: una anotación de `let` que difiera de la inferencia es error `E0205` — la spec nunca diverge del código
- **`texto(e1, e2, …)` (M48)**: composición de texto EXACTA — devuelve una cadena de frontera `CStr` con el MISMO render verificado de `print` (decimales a su escala, intervalos `lo..hi`, matrices `[a, b; c, d]`, `Ok(x)`/`Err(E…)`, booleanos, enteros); se anida (el resultado de un `texto` entra como argumento de otro) y un flotante Approx dentro es `E9990` — el texto exacto no improvisa
- **La trivia es código (M48)**: los comentarios `--` sobreviven al formateador canónico (`--fmt` conserva el banner, las notas antes de cada decl y los trailing de línea) y el formatter es IDEMPOTENTE byte a byte — `--fmt --fmt x` == `--fmt x`
- **Cotas inline en la firma (M53, O-7)**: `Decimal<D, F> where lo .. hi` vale en CUALQUIER posición de tipo — parámetros, retorno y elemento de `Matrix` — sin declarar un tipo intermedio. La cota es el CONTRATO: alimenta la inferencia del cuerpo (E0501 con el rango del destino), obliga al llamador (E0501 en el call site con el rango mostrado), es el destino del retorno y sustenta la descarga de `ensures` en la firma (nota DEMOSTRADA cuando las cotas prueban solas; nota honesta de obligación si no — la compuerta dura es cada call site, diseño M34). El hover la muestra: la cota es visible para el editor.
- **Postcondiciones (M49)**: `ensures P(resultado);` — el identificador reservado `resultado` liga al valor de RETORNO en la descarga (E0209 en cada call site con contraejemplo; E0211 si el retorno no es escalar Exact); los cuerpos de `property` admiten `and`/`or`/`not` sobre comparaciones lineales (E0902 si un operando no es booleano)
- **CStr como parámetro (M49)**: la cadena de frontera ENTRA a las funciones — passthrough exacto (`const char *` en el ABI); el checker no ve el contenido y no hay operaciones de texto fuera de `texto()`
- **Char y el texto medible (M50)**: `Char` es UN byte exacto de la frontera — literal `#a` (solo ASCII; escapes `#\n`, `#\t`, `#\"`, `#\\`; el NUL y los bytes > 127 son error de sintaxis), anotación `Char`, ABI `unsigned char`; el byte NO es aritmético (R5): `codigo(c)` → `Decimal<3, 0>` con intervalo [0, 255] demostrado (¡descarga postcondiciones!) y `char(n)` → Char (E0903 fuera de 0..255) son el puente explícito; `largo(s)` → los BYTES (UTF-8 honesto; intervalo [n, n] estático cuando el literal compone CONOCIDO) y `byte(s, i)` → el byte i-ésimo en base 1 (E0403 estático con literal); la comparación es byte-lexicográfica (`=`, `/=`, `<`… — strcmp espejo) sin mezclas byte/cadena/número. **La decisión UTF-8 (M55): el byte es indivisible PARA SIEMPRE** — `Char` jamás será grafema y el lenguaje nunca decodifica ni segmenta UTF-8 (RFC-0002 §3.10): `#a` ASCII-only para siempre (`#á` → `E0900`), `char(n)` cubre el byte completo 0..255 (`E0903` estático fuera), el set de escapes es CERRADO (`\" \\ \n \t` — añadir exige RFC), la comparación es strcmp espejo y `largo` cuenta BYTES; la segmentación de grafemas, si algún día se necesita, es una biblioteca del usuario sobre `byte(s, i)` — jamás el núcleo

## Códigos de error (catálogo completo: RFC-0002 Apéndice B)

`E0101` Decimal imposible · `E0102` presupuesto de dígitos · `E0201` literal no ajustable · `E0203` estrechamiento implícito · `E0204` orden incorrecto · `E0205` aserción de tipo no verificada · `E0301` unidades incompatibles · `E0401` dims no unificables · `E0403` índice fuera de rango · `E0501` intervalo fuera de rango · `E0601` divisor posiblemente nulo · `E0602` raíz de posiblemente negativo · `E0701` mezcla de universos · `E0801` presupuesto de memoria · `E0902` operandos booleanos requeridos · `E0903` código de carácter fuera de rango
