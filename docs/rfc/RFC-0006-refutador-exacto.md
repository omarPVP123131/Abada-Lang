# RFC-0006 — EL REFUTADOR EXACTO: cuantificadores acotados, certificados y la división del trabajo con los asistentes formales

Estado: DISEÑO APROBADO (decisión del autor, 2026-12-22) · Implementación: fase A pendiente
Referencias: RFC-0004 §5 (la incompletud), RFC-0005 (el dominio octagonal), ESTANDAR-DE-CODIGO

## 1. La PRIMERA DECISIÓN (el autor, literal)

> «Hacer el puente a Lean puede fallar, no lo quiero. Prefiero que el
> matemático use Lean para desarrollar su teorema y Ábada para refutarlo.»

Consecuencias, todas vinculantes:

1. **NO existe puente a Lean** — sin `--emit-lean`, sin importación de
   certificados externos, sin dependencia de mathlib. La fase C del
   borrador anterior queda ELIMINADA del alcance.
2. **La división del trabajo**: Lean = el desarrollo y la demostración
   del teorema. Ábada = la REFUTACIÓN exacta (y el cómputo defendible).
3. **El único traductor entre ambos es el matemático** — un humano que
   lee ambos sistemas. Un humano ve la discrepancia; una capa de código
   de traducción falla en silencio (el argumento que mató la fase C:
   si el emisor genera una obligación vacía, el teorema externo «cierra»
   algo que nunca fue lo que el programa necesitaba — y nadie lo nota).

## 2. Por qué la independencia es más fuerte que el puente

Dos sistemas **aislados por diseño** — sin presupuestos compartidos, sin
código común, sin traducción automática — que coinciden dan evidencia de
una clase que ningún sistema que se auto-verifica puede dar:

- Lean dice **demostrado** (el matemático formalizó la prueba) y Ábada
  NO encuentra contraejemplo en la región acotada que sus presupuestos
  permiten barrer → la confianza es la de dos cortes independientes.
- Ábada dice **REFUTADA, contraejemplo x = …** con decimales exactos →
  el matemático se ahorra semanas de formalizar una conjetura falsa
  (la mitad entera del oficio empirista: los contraejemplos matan más
  conjeturas de las que las demostraciones confirman).

El fallo del puente era real; su ausencia es la característica. La
frontera de RFC-0004 §5 queda en pie y CON CASA: lo ilimitado (inducción
no acotada, estructuras infinitas) vive en Lean y no baja — el matemático
sabe dónde está cada cosa porque el mapa lo dice, no porque un cable lo
traiga.

## 3. La fase A — cuantificadores acotados con enumeración EXACTA

**El constructo** (aditivo a la gramática — los programas existentes no
cambian; keywords inglés por el estándar):

```
property goldbach_pequeño (n : Decimal<6, 0>) :
    all k in 4..10000 · exists p in 2..k, q in 2..k · p + q = k
                             and es_primo(p) and es_primo(q);
```

- `all`/`exists` con dominios ENTEROS finitos (`lo..hi` literales o
  cotas demostrables del dominio — el octágono acota).
- Los predicados del cuerpo son las `property` existentes (el mismo
  lenguaje de cuerpos: comparaciones, and/or/not, llamadas a funciones
  puras).

**La descarga** (nueva rama en `prove_bool`, junto a intervalos y
octágonos):

1. La PODA octagonal: los `k` donde el dominio ya decide P (o ¬P)
   trivialmente NO se enumeran — la DBM decide en bloque.
2. La ENUMERACIÓN EXACTA de la región restante: cada punto se evalúa
   con el mismo motor del intérprete (decimales exactos, cero coma
   flotante) bajo un PRESUPUESTO declarado (la familia honesta del
   `while` de M15: 100 000 evaluaciones por defecto — la constante
   `QUANT_BUDGET`, 100 000 hojas miden el coste por evaluación).
3. Los veredictos: `∀` demostrado (la traza completa cabe en el
   certificado) / `∃` demostrado (el testigo exacto) / **REFUTADA** (el
   contraejemplo exacto) / presupuesto agotado → **E0904** (honesto:
   ni demostrado ni refutado — la frontera, no una grieta).

**Diagnósticos reservados** (fila aditiva RFC-0002 — jamás se tocan los
existentes §10):

| Código | Significado |
|---|---|
| `E0904` | el cuantificador acotado agotó el presupuesto sin veredicto (la cota del barrido se declara en el mensaje) |
| `E0905` | el cuantificador está mal formado (dominio no finito/demostrable, cuerpo no booleano) |

## 4. La fase B — certificados y el kernel verificador independiente

**El certificado** (JSON canónico, determinista):

```json
{ "modulo": "<hash FNV del módulo>", "propiedad": "goldbach_pequeño",
  "clase": "all-exists", "dominio": [[4,10000],[2,10000]],
  "veredicto": "demostrado" | "refutado" | "agotado",
  "testigo": null | {...}, "podados_octagono": 12, "evaluados": 9997,
  "presupuesto": 1000000 }
```

**El kernel verificador** — herramienta SEPARADA (`abada-kernel`, crate
propio, ~500 líneas, cero dependencias de abada-app): re-ejecuta la
enumeración del certificado contra el módulo re-parseado y emite su
propio veredicto. El criterio de de Bruijn: demostración = certificado +
verificador pequeño auditable a mano. La re-verificación es
independiente del checker (otra lectura del mismo código del lenguaje).

**El modo `--refuta`**: el matemático escribe su conjetura como
`property`, el CLI barre el dominio con el presupuesto dado y contesta
DEMOSTRADA / REFUTADA (con el contraejemplo exacto y su traza) /
AGOTADO (con la región no barrida). El fuzzer m58 ya es este motor para
los contratos internos — la fase B lo generaliza al usuario.

## 5. Lo que NO cambia

- La suite 783/783 y sus veredictos exactos: la fase A es ADITIVA (una
  rama nueva de descarga; los cuantificadores no existían antes).
- El fuzzer m58 permanente, el dominio octagonal (RFC-0005), la
  superficie E0xxx §10.
- La frontera honesta (RFC-0004 §5): sin cuantificadores ILIMITADOS,
  sin inducción no acotada, sin tipos dependientes — su casa es Lean y
  el matemático decide cuándo cruzar, leyendo (no traduciendo).

## 6. El flujo de trabajo resultante

| Momento | Herramienta | Producto |
|---|---|---|
| Conjetura | Ábada `--refuta` | contraejemplo EXACTO o región barrida limpia |
| Desarrollo de la prueba | Lean | el teorema demostrado (inducción, lo ilimitado) |
| Producción del cómputo | Ábada | contratos `ensures` + octágonos + C byte-honesto |
| Confianza cruzada | el matemático | dos cortes independientes que coinciden |

## 7. Historial

| Versión | Fecha | Cambio |
|---|---|---|
| 0.1 | 2026-12-22 | El diseño con la decisión del autor: SIN puente a Lean (la fase C eliminada) — Lean desarrolla, Ábada refuta, el traductor es el matemático. Fases A (cuantificadores acotados + poda octagonal + presupuesto) y B (certificados + kernel independiente + `--refuta`); E0904/E0905 reservados |
