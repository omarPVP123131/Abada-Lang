# RFC-0007 — EL DOMINIO AFIN: la correlación con coeficiente arbitrario (v1.1+)

Estado: DISEÑO APROBADO (el autor, 2026-12-22) · Implementación: tras la ventana 1.0
Referencias: RFC-0005 (el octágono — su límite exacto es la motivación), RFC-0004 §5

## 1. El hueco que dejó ver la implementación del octágono

Las transferencias exactas del octágono capturan la forma afín con
coeficiente ±1 (`y := x`, `y := x ± c`, `y := c − x`). La asignación

```
let y = 2.00 * x;
```

se degrada a PROYECCIÓN: la correlación `y = 2x` se pierde y con ella
los pares que de ella se derivan (`y − 2x = 0`, `y ≥ 2·lo`, `y ≤ 2·hi`
multiplicado por la pendiente). Es el límite estructural del octágono:
sus formas son unitarias, el coeficiente vive fuera de su lenguaje.

## 2. El dominio

**Intervalos afines** (la familia de Cliciori/Miné): cada escalar
conocido es la forma

```
x = x₀ + a₁·ε₁ + a₂·ε₂ + … + aₙ·εₙ        (εᵢ ∈ [−1, 1] independientes)
```

- `x₀` — el centro (exacto, i128 a la escala).
- `aᵢ` — coeficientes exactos; cada `εᵢ` es una FUENTE de ruido: un
  parámetro de entrada (`x where 1..9` → ε₁ con a₁ = 4, x₀ = 5), una
  divergencia de `if`, un `while`, la salida no afín de `mul/'div`.
- La forma AFÍN se conserva bajo `+`, `−`, `±c`, y la asignación
  (`y := 2x` → `y₀ = 2x₀`, `aᵢ ← 2aᵢ` — la correlación EXACTA que el
  octágono no puede llevar).

**La convivencia, no la sustitución**: el octágono queda como el
dominio relacional de los PARES (la consulta `x − y ≤ c` de las
propiedades) y el afín como el dominio por VARIABLE (la proyección que
el tipado consume — ahora con correlación). La composición honesta: la
proyección afín alimenta los intervalos del octágono al entrar; el
octágono nunca alimenta al afín (no hay nada que recuperar).

## 3. Las reglas de sonido (donde está el trabajo fino)

| Operación | Regla | La trampa |
|---|---|---|
| `x + y`, `x − y`, `± c` | afín EXACTO (los εᵢ se combinan linealmente) | ninguna — el nicho |
| `y := a·x` (literal a) | `y₀ ← a·x₀`, `aᵢ ← a·aᵢ` — exacto | el DESBORDE del producto a·aᵢ (presupuesto) |
| `x · y` (dos formas) | NO afín: se introduce ε_nuevo con radio = cota del producto residual (Miné §4) | el radio residual se calcula por INTERVALOS del resto — la multiplicación encadenada hincha la forma → **política de limpieza**: joins de εs muertos + consolidación al salir de scope |
| `'div`, `'round`, `sqrt` (Approx aparte) | ε fresco con radio exacto del intervalo | ídem |
| `if` (join de ramas) | unión de formas → ε fresco por divergencia (o JOIN por puntos comunes si los εᵢ coinciden) | la inflación de εs en bucles → el join por PUNTOS COMUNES (Miné) antes que ε fresco |
| `while` | el ANÁLISIS FIJO sobre formas: los εs de divergencia se estabilizan (el widen existente por variable manda) | la terminación la da el widen, no la forma |

**La promesa honesta**: `y = 2x` y sus derivados pasan de obligación a
demostrado; los pares con pendiente distinta de 1 entran al lenguaje de
las propiedades por la vía de la proyección afín. Lo NO lineal sigue
conservador (RFC-0004 §5 no se mueve).

## 4. Los oráculos (la batería m61)

1. `let y = 2.00 * x;` con `x where 1..9`: `y > 0` DEMOSTRADO y
   `y − 2·x = 0` demostrado por dominio (hoy: proyección gruesa).
2. `let z = 3.00 * x - 2.00 * y;` con la correlación completa de la
   línea afín: la cota de `z` sale EXACTA, no por fronteras.
3. Los veredictos exactos de la suite 783+ no cambian (la proyección
   por intervalos vigente es el caso particular a₁ = 0).

## 5. El plan

1. `abada-domain/src/afin.rs` — la forma afín exacta (i128, presupuesto
   heredado), SU batería de enumeración bruta (la familia del octágono).
2. El estado por scope: AfinState convive con OctState (el replay lleva
   ambos; las consultas del tipado prefieren la forma más fina que
   responda).
3. La batería m61 + el fuzzer con el modo afín (divergencias auditable).
4. Merge directo a main (directiva vigente), suite íntegra como red.

## 6. Historial

| Versión | Fecha | Cambio |
|---|---|---|
| 0.1 | 2026-12-22 | El diseño aprobado: la forma afín convive con el octágono; la regla de sonido por operación con sus trampas; oráculos m61; el plan en 4 pasos |
