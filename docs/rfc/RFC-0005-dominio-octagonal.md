# RFC-0005 — EL DOMINIO OCTAGONAL (la correlación comprada)

| | |
|---|---|
| **Estado** | BORRADOR v0.1 — M58-post (2026-12-22), DISEÑO pre-implementación |
| **Motivación** | la revisión técnica externa de la rc.1, punto 2: «cambiar el dominio: intervalos → formas lineales / octágonos… *el* cambio de mayor valor matemático» |
| **Alcance** | el PODER de la decisión del checker — SIN gramática nueva, SIN códigos E0xxx nuevos, SIN cambios de ABI ni de `abapkg-v1` |
| **Relación** | RFC-0002 (la superficie congelada que NO se toca) · RFC-0004 (el enunciado de soundness que NO cambia) · este RFC es el CÓMO |

---

## 1. El problema: la correlación perdida

El dominio actual es **por-variable**: un intervalo por escalar, sin
memoria de RELACIONES. Las consecuencias exactas (medidas en la rc.1):

| Programa | La verdad | Lo que intervalos deciden | Por qué |
|---|---|---|---|
| `x − x` | `0` para todo x | `[lo−hi .. hi−lo]` ≠ 0 | sin correlación — necesitó el CASO ESPECIAL de identidad (M25) |
| `y = x;` con `x where 1..9` | `y > 0 ⇒ x > 0` | y ∈ [1..9], x ∈ [1..9] — **independientes** | la relación y=x se perdió en la asignación |
| `let i = n - 1;` con `n where 2..10` | `i < n` siempre | ambos [1..9]: `i < n` NO demostrable | `i = n − 1` no acota el par (i, n) |
| `x + y` con `x where 0..100, y where 0..100` | ≤ 200 pero `x + y = 100` si… | [0..200] — correcto pero grueso | sin la suma acotada por pares |

La lección del revisor: **cada parche identidad es un síntoma, no una
propiedad del sistema**. M25 es el síntoma; este RFC es la cura.

## 2. El dominio: octágonos como matriz de diferencias acotada

Un **octágono** acota las cuatro formas por par de variables —
`x−y ≤ c`, `x+y ≤ c`, `−x−y ≤ c`, `−x+y ≤ c` — además de los
intervalos por variable (los pares con la propia variable). En Ábada
las coordenadas son **enteros escalados** (el valor real `v·10^escala`),
así que las cotas son `i128` exactos con la escala del par (la escala
común de la alineación — la MISMA álgebra de `interval.rs`).

**Representación**: matriz de diferencias acotada (DBM) `2n × 2n` sobre
las formas `(+x, −x, +y, −y, …)` — celda `(i, j)` = cota superior de
`f_i − f_j`, `None` = sin cota (+∞). Simétrica en contenido; el
**cierre** (tight closure, Floyd–Warshall de diferencias, O(n³)) la
deja en forma canónica: dos octágonos con el mismo conjunto de
soluciones tienen la MISMA matriz — el `==` es decidible y el audit
puede huellarlo.

**Por qué octágonos y NO politopos generales**: decidible sin
simplex flotante, cerrado bajo join/widen con altura finita (la
terminación de los bucles se conserva), costo cuadrático en memoria y
cúbico en el cierre — y compra EXACTAMENTE los casos del §1. El
politopo general es el v1.2+ si el nicho lo pide; el octágono es el
paso con relación valor/costo máxima (el juicio del revisor, adoptado).

## 3. Las transferencias — cada una con su obligación de soundness

El enunciado RFC-0004 §3 **no cambia**: cada transferencia debe
sobre-aproximar el conjunto concreto. Lo que cambia es el conjunto que
se sobre-aproxima (más fino). Las obligaciones locales:

| Transferencia | En el octágono | Naturaleza | Obligación |
|---|---|---|---|
| `y = x` | copia de fila/columna del par | **EXACTA** — la correlación se CONSERVA | sobre-aproximación trivial |
| `y = −x` | swap de formas (+x↔−x) | **EXACTA** | ídem |
| `y = x + c` / `y = x − c` (c literal) | shift de TODAS las cotas que involucran y | **EXACTA** — los afines de coeficiente unitario son cerrados | ídem |
| `y = e` (arbitraria) | se evalúa e por INTERVALOS y se hace join con el octágono previo | conservadora | la unión sobre-aproxima |
| `x − y` en una propiedad | la cota del PAR sale de la DBM | **EXACTA si el cierre la tiene** | la DBM es una sobre-aproximación del cono de soluciones |
| join de ramas / φ de bucles | componentwise min de cotas | conservadora, monotónica | la unión de soluciones ⊆ el join |
| widen de bucles | los umbrales de escalado existentes por variable | conservadora, terminante | ídem + altura finita |
| `mul`, `'div`, `'round`, `saturate` | proyectan a intervalos y re-entran al octágono | conservadora | igual que hoy |

**La regla de oro de la integración**: el dominio `Interval` que existe
NO se elimina — es la **proyección por variable** del octágono
(`project(x)`) y el fallback universal. El tipado (E0501, E0203, los
presupuestos) sigue decidiéndose sobre la PROYECCIÓN: la superficie
E0xxx es literalmente la misma función con intervalos de entrada más
finos. Los contratos (`prove_cmp`) consultan la DBM cuando la
comparación es un par acotado (`x − y ≤ c`) y caen a intervalos si no.

## 4. Lo que compra (los oráculos de m59)

La batería de la correlación — programas que el dominio actual NO puede
demostrar y el octagonal SÍ, con la verdad exacta del generador:

1. **`x − x = 0` demostrado SIN el parche M25** — la identidad deja de
   ser caso especial y pasa a teorema del dominio (m59 vigila que el
   parche pueda RETIRARSE; si el checker sigue verde sin él, el
   síntoma murió).
2. **`y = x;` transfiere el dominio**: `property p(y) : y > 0.00`
   DEMOSTRADA en firma para `x where 1..9` (hoy: obligación).
3. **`i = n − 1` con `n where 2..10`**: `i < n` demostrable → el
   `for` con cota derivada sin anotación extra.
4. **`x + y ≤ c`**: la suma acotada por pares en la firma (hoy [0..200]).
5. **Los oráculos exactos NO cambian**: rk4, cadena_4h, cafe, tanques,
   estimador… — los valores son los mismos (la PROYECCIÓN basta para
   el tipado) y la suite entera pasa byte a byte.

## 5. El plan de despliegue (sin arriesgar la ventana de la rc)

1. **Rama `octagon-domain`** desde el tag vigente (rc.2 o el 1.0).
2. **`abada-domain/src/octagon.rs`** nuevo (cero dependencias — la
   familia del proyecto): DBM + cierre + transferencias + proyección,
   con SU batería de unit tests locales (el cierre, el join, los
   afines exactos, la canonicidad).
3. **m59** — la batería de correlación (§4) contra el checker completo.
4. **m58 gana el modo octagonal**: las MISMAS semillas, la MISMA
   verdad, el checker nuevo — cero falsos aceptos también allí, y el
   corpus de divergencias se audita caso a caso (los veredictos que
   CAMBIAN son exactamente los falsos positivos de la grieta B
   extintos — cada uno se revisa a mano).
5. **Suite completa como red**: 755+ tests, 0 warnings — cualquier
   oráculo que mueva su valor es un fallo del merge, no una mejora
   (los VALORES no cambian: el dominio es más fino, no distinto).
6. **`--bench` antes/después**: el costo del cierre O(n³) por scope
   (n = escalares vivos, típico < 30 → matriz < 2 KB) medido, no
   prometido.
7. **Merge**: a `v1.1.0` — o a una `rc.3` SI y SOLO SI la ventana de la
   rc sigue abierta y la suite + fuzzer + benchmarks están verdes en
   los 3 OS; el freeze no lo impide (solo el poder de la decisión
   cambia), pero la prudencia del reloj manda.

## 6. Costo y límites (honestos)

- **Memoria**: O(n²) cotas por scope — para los módulos del corpus
  (n < 30) es insignificante; el límite práctico de n se documenta con
  el bench (si un scope supera el presupuesto, se degrada a intervalos
  — el fallback del §3 — con nota de manifiesto).
- **Lo no lineal sigue conservador**: mul/div/round no ganan nada — el
  octágono es el nicho de la LINEAL afín, que es donde vivía la
  correlación perdida.
- **Sin cuantificadores ni inducción**: la frontera con los asistentes
  de demostración no se mueve un metro (RFC-0004 §5).
- **La canonicidad** permite huella FNV del octágono para el audit —
  la superficie de confianza gana transparencia, no la pierde.

## 7. Historial

| Versión | Fecha | Cambio |
|---|---|---|
| 0.1 | 2026-12-22 | M58-post: el diseño completo — DBM, transferencias con obligaciones, oráculos de m59, plan de despliegue sin arriesgar la ventana, costos honestos |
| 0.3 | 2026-12-22 | FASE 4: la descarga relacional CRUZA LA FRONTERA — el call site consulta la DBM del LLAMADOR (EnsuresModo::CallSite lleva las expresiones de la llamada; los formales se anotan contra su estado vivo y prove_cmp decide con SUS celdas). `f(i, n)` con `i = n − 1` descarga `menor(a, b)` que ni la firma ni los intervalos posicionales podían; el falso relacional es E0209 honesto con la correlación del llamador; sin correlación, el tipado E0501 rechaza. m59 16/16; suite 783/783 |
| 0.2 | 2026-12-22 | FASES 1–3 EJECUTADAS (todo en main, sin ramas — directiva del usuario): fase 1 = `octagon.rs` en abada-domain (12 tests, enumeración bruta); fase 2 = el replay relacional + hooks Let/Var/Assign/If/While + descarga en firma con args locales (m59 7/7); fase 3 = el TIPADO consulta la DBM (`oct_par_interval`) y el PARCHE M25 está RETIRADO (x − x = 0 es la diagonal), regla de expresabilidad posicional (los args no-Ident/reordenados jamás se enlazan por posición — el falso-acepte latente de la rc.2 muere), el estado vivo también en la propagación fina del retorno. m59 13/13 (60 programas relacionales del generador). El retiro COMPLETO del parche identidad consume m25_cuadrado_y_reflexiva por la DBM — verificado en la suite íntegra 780/780 |
