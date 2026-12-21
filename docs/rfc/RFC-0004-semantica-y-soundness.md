# RFC-0004 — SEMÁNTICA Y SOUNDNESS DE ÁBADA

| | |
|---|---|
| **Estado** | BORRADOR v0.1 — M58 (2026-12-21), pre-1.0 |
| **Autoría** | el proyecto Ábada; motivada por la revisión técnica externa de la rc.1 |
| **Alcance** | los cuatro dominios del checker, las funciones de transferencia, EL ENUNCIADO DE SOUNDNESS, la escala de veredicto y la agenda de dominio (v1.1) |
| **Relación** | RFC-0002 (las reglas, la superficie) · RFC-0003 (la gramática, congelada) · este RFC es el POR QUÉ matemático debajo de ambas |

El criterio del revisor: «sin un enunciado de soundness no hay primer
nivel matemático posible». Este documento lo enuncia. No es una prueba
mecanizada (esa es la agenda v1.1+) — es el ENUNCIADO exacto de lo que
el sistema garantiza y de lo que NO, con cada función de transferencia
expuesta a auditoría.

---

## 1. Los dominios concretos y abstractos

Ábada verifica con **interpretación abstracta**: un dominio abstracto
decidible por variable, con funciones de transferencia que
sobre-aproximan la semántica concreta.

| Dominio concreto | Dominio abstracto | Representación |
|---|---|---|
| valores decimales racionales con escala | **intervalo cerrado de enteros escalados** | `(lo: i128, hi: i128, escala: u8)` — el valor real `v·10^escala` |
| unidades físicas | **vector de exponentes enteros** | `UnitVector` — `[kg, m, s, …] → ℤ` |
| dimensiones de matrices | **pares (filas, columnas) acotados** | `DimExpr` con cotas demostradas |
| el estado de la memoria C | **el frame del intérprete espejo** | `kernel.rs` — el C emitido es probado diferencial contra él (M11/M32) |

La corrección del dominio UNIDADES es estructural (el producto de
exponentes es exacto); la del dominio DECIMAL-INTERVALO es el objeto de
la §3. La del ESPEJO C es empírica y diferencial (la suite la corre en
cada build).

## 2. La semántica concreta (informal pero fijada)

Una expresión pura de universo Exact denota un único valor racional
`(v, s)` (entero × escala) por estado. Un programa con `where` restringe
los estados: el parámetro `x : Decimal<D, S> where a .. b` denota valores
en `[a·10^S, b·10^S]`. La función de evaluación `⟦e⟧(σ)` es la de la
aritmética decimal exacta: `+` y `−` con alineación de escalas exacta,
`×` sin pérdida, `/` solo demostrado sin cero o `checked`, `'round` con
modo explícito, `saturate` con recorte registrado.

## 3. EL ENUNCIADO DE SOUNDNESS (la promesa central)

> **SOUNDNESS-1 (intervalos).** Para cada operador `op` del universo
> Exact con función de transferencia `T_op`, y para todo estado `σ`
> admisible por los `where`:
> ```text
> ⟦e1 op e2⟧(σ) ∈ T_op(⟦e1⟧(σ), ⟦e2⟧(σ))
> ```
> Es decir: **cada transferencia sobre-aproxima el conjunto concreto**.
> Las transferencias exactas (nada se pierde) y las que ensanchan:
>
> | Operación | Transferencia | Naturaleza |
> |---|---|---|
> | `a + b`, `a − b` | alineación a escala máxima (exacta) + extremos sumados/restados cruzados | **EXACTA** |
> | `a × b` | productos de los 4 extremos, min/max | **EXACTA** en i128 (los extremos son enteros) |
> | `a / b` (demostrado sin cero) | `div_outward`: cocientes de extremos redondeados HACIA AFUERA | conservadora |
> | `(a)'div(b, n, m)` | cociente con redondeo explícito, error acotado por el modo | conservadora |
> | `(a)'round(n, m)` | re-escala con redondeo al modo m; el dígito perdido es ESCRITO | conservadora (la pérdida es explícita) |
> | `checked(a)` | convierte el estrechamiento en `Result`; el estrecho es ESCRITO | explícita |
> | `saturate(a)` | recorte a límites REGISTRADO | **NO CERTIFICADA** — presencia ⇒ jamás CONFIANZA COMPLETA (rc.2, grieta C) |
> | `a?` (propagate) | el intervalo del `Ok` | exacta |
>
> En escalas: la alineación y los productos son enteros EXACTOS en
> i128 salvo desbordamiento del presupuesto de dígitos (38), que es
> **error de compilación** (E0102), nunca silencio.

> **SOUNDNESS-2 (contratos).** Si el checker ACEPTA un call site con
> cláusula `ensures p(…)`, entonces la propiedad `p` es verdadera para
> TODO valor denotable por los intervalos reales de los argumentos y —
> si `p` habla de `resultado` — para todo valor del intervalo
> propagado del retorno. El rechazo (E0209) es conservador: puede
> rechazar verdades (incompletitud, §5), jamás certifica mentiras.

> **SOUNDNESS-3 (monotonía de la propagación rc.2).** El intervalo del
> retorno propagado desde un cuerpo puro con argumentos actuales es ⊆
> el retorno del cuerpo bajo los `where` declarados (que E0501 probó ⊆
> el tipo declarado). Fundamento: los intervalos actuales son subconjuntos
> de los declarados (el call site ya lo contrastó) y las transferencias
> son monótonas en la inclusión (se verifica por construcción en §3:
> extremos componentes).

> **SOUNDNESS-4 (el veredicto, grieta A rc.2).** «CONFIANZA COMPLETA»
> implica: cero `assume` pendientes, cero obligaciones `ensures` sin
> descarga (firma ni call site) y cero `saturate`. La reconciliación es
> exhaustiva: toda obligación registrada en la firma tiene que aparecer
> descargada en un call site REAL del módulo para no ser declarada.

**El alcance de la promesa**: S1–S4 hablan del CHECKER (lo aceptado es
seguro). El ESPEJO C añade la garantía de ejecución por prueba
diferencial byte a byte (empírica, corrida en cada build y en cada
release) — no por teorema aún (§6).

## 4. La escala de veredicto (formal, rc.2)

| Veredicto | Significado exacto | Condiciones |
|---|---|---|
| **CONFIANZA COMPLETA** | todo contrato del módulo está DEMOSTRADO (firma) o DESCARGADO (call site real) | assumes=0 · pendientes=0 · saturate=0 |
| **CONFIANZA PARCIAL** | lo anterior PERO hay recorte de valor explícito | saturate>0 — la pérdida está ESCRITA, no certificada |
| **OBLIGACIONES DECLARADAS** | hay contratos vivos que nadie descargó en este módulo | los call sites externos heredan la obligación; `--prove` intenta descargarlas |
| **FALLA DE VERIFICACIÓN** | el módulo no tipa o viola un contrato | diagnóstico con código estable |

La correspondencia con la escala propuesta por el revisor:
DEMOSTRADO = descargada en firma/call site · OBLIGACIÓN DECLARADA =
pendiente · CONFIADO = `assume` (cuenta aparte, jamás mezclada).

## 5. El mapa honesto de la INCOMPLETUD (lo que el dominio no ve)

1. **Correlación entre variables perdida**: el dominio es por-variable.
   `x − x` requiere el caso especial de identidad (M25); `x + y` con
   `x = y` se sobre-aproxima. Agenda: octágonos (§6).
2. **Sin cuantificadores ni inducción**: cada propiedad es UNA
   comparación lineal (E0208). «Para todo n» no es enunciable —
   la frontera con los asistentes de demostración está trazada en
   `ABADA-VS-LEAN.md`.
3. **El cuerpo impuro cae a la cota declarada** (rc.2): la propagación
   fina exige pureza por construcción; lo impuro es conservador.
4. **El espejo C es evidencia empírica**: diferencial byte a byte, no
   teorema de correspondencia semántica (aún).
5. **Los timeouts/cotas del solver**: la decisión por intervalos es
   siempre terminante (decidible) — pero puede ser amplia hasta la
   inutilidad en programas profundos; ahí el veredicto honesto es
   DECLARADAS, no COMPLETA.

## 6. La agenda de dominio (v1.1+): de intervalos a octágonos

El cambio de mayor valor matemático (punto 2 del revisor): pasar el
dominio de intervalos por variable a **formas lineales / octágonos**
(`x − y ≤ c`, `x + y ≤ c` entre pares) manteniendo decidibilidad y
automatismo:

* compra la correlación perdida (`x − x`, `x + y` acotado, `i + 1 ≤ n`);
* elimina los parches de identidad (cada uno es un síntoma);
* el ENUNCIADO de soundness NO cambia: cada transferencia octagonal
  debe sobre-aproximar el conjunto concreto — el trabajo es probarlo
  por transferencia (la unión de intervalos por variable al proyectar
  el octágono conserva la sobre-aproximación);
* el `join`/`widen` de bucles conserva terminación (la altura del
  dominio octagonal es finita en las cotas enteras de Ábada);
* la representación: matriz de diferencias acotada con diferencias
  entre pares — decisión en tiempo cuadrático por comparación.

Ruta: RFC-0005 (diseño) → rama → suite completa 752+ como red → rc.3
sin tocar gramática ni E0xxx (solo el PODER de la decisión cambia).

## 7. El fuzzer como evidencia estadística (m58)

El test `m58` genera programas con valor verdadero conocido (las
mismas álgebras en el generador, exactas en i128) y exige: S1 jamás
falso acepto · S2 jamás falso rechazo con contraejemplo mentiroso ·
S3 grieta A cerrada · divergencia de intervalos generador/checker =
fallo. **6,715 casos de contrato por corrida** (4,388 aceptados /
2,327 rechazados E0209) + 800 robustez (sopa pura + mutacional
semántico) con cero pánicos + determinismo bit a bit por semilla.
Cada fallo imprime el programa repro completo. Es evidencia
estadística, no prueba — el complemento honesto de §3.

## 8. Historial

| Versión | Fecha | Cambio |
|---|---|---|
| 0.1 | 2026-12-21 | M58: enunciado S1–S4, escala de veredicto, mapa de incompletud, agenda octágonos, §7 fuzzer |
