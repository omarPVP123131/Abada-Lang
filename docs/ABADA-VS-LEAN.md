# Ábada vs. Lean — dos ideas distintas de "verificado"

Lean (Lean 4, con mathlib) es el asistente de demostración científica de
referencia. Ábada es un lenguaje de dominio para aritmética exacta
verificada. Ambos dicen "verificado" y **no compiten**: la palabra significa
cosas diferentes en cada mundo. Este documento fija la comparación con
honestidad — lo que Lean hace y Ábada no, y viceversa.

---

## 1. La diferencia esencial

| | **Lean** | **Ábada** |
|---|---|---|
| **Qué es** | Asistente de demostración + lenguaje de programación de propósito general (teoría de tipos dependiente, familia CIC) | DSL verificado para programas cuantitativos: dinero, ingeniería, ciencia de datos exactos |
| **Objeto central** | La PRUEBA: `theorem` con `∀`, `→`, inducción; el kernel comprueba términos de prueba | El PROGRAMA: cada `function` se verifica automáticamente contra sus contratos al compilar |
| **Interacción** | Interactivo: tácticas (`exact`, `simp`, `omega`, `nlinarith`), `sorry` como agujero declarado | No interactivo: el verificador ACEPTA o RECHAZA con diagnóstico `E0xxx` (código estable, span, notas, contraejemplo) |
| **Fundamento** | Cálculo de construcciones inductivas; axiomas opcionales (`propext`, `Quotient.sound`, `choice`); lógica clásica disponible | Álgebras concretas decidibles: presupuesto de dígitos, propagación de intervalos sound, álgebra dimensional, `'mod` de forma exacta — sin axiomas ni tácticas |
| **Audiencia** | Matemáticos y científicos formalizando teoremas (mathlib) | Programadores de dominio que necesitan que el dinero y las unidades no se rompan |
| **Producto final** | Un teorema demostrado (y un término de programa con su prueba) | Un binario C99 Zero-heap (o la ejecución exacta del intérprete) |

## 2. Qué verifica cada uno

**Lean** verifica proposiciones UNIVERSales sobre estructuras matemáticas:
"para todo n natural, …". La prueba la CONSTRUYE el usuario (o la táctica);
el kernel la comprueba. Es interactivo por diseño: formalizar un teorema
serio toma semanas y miles de líneas de tácticas. El poder es
prácticamente ilimitado: topología, análisis, teoría de números, la
compilación de `ℝ` como cortaduras de Dedekind, reflexión, autómata de
tácticas propias en Lean meta.

**Ábada** verifica proposiciones CUANTITATIVAS sobre UN programa concreto:
"esta función, para su firma declarada, jamás excede el presupuesto de
dígitos, jamás mezcla metros con segundos, jamás divide por un cero no
controlado, y su intervalo de retorno cabe en el contrato". La verificación
es TOTAL y AUTOMÁTICA — no existe la interacción porque el verificador ES
el compilador. El poder es deliberadamente finito: lo que cabe en las
cuatro álgebras del dominio.

## 3. La aritmética: el corazón de la diferencia

| | Lean | Ábada |
|---|---|---|
| Enteros | `Nat`/`Int` arbitrarios, exactos | Exactos de presupuesto declarado (`Decimal<P, 0>`, `i128`, 38 dígitos) |
| Reales | `ℝ` (constructivo, Dedekind/Cauchy) — para ENUNCIADOS; el cómputo numérico eficiente va por tácticas o `Float` no verificado | **No hay reales** en el Exact: decimales a escala fija; el redondeo es una operación EXPLÍCITA con modo (`'round(f, half_even)`) |
| Flotantes IEEE-754 | Existen en el ecosistema pero NO están formalizados en el núcleo; mezclarlos con `ℝ` exige castings manuales | Universo SEPARADO (`Approx32/64`) con unidades verificadas; la frontera Exact↔Approx es única (`approx()` / `exact_checked`) y la mezcla implícita es E0701 |
| Decimales financieros | El usuario se los construye (estructuras + lemas) — no son primitivos | **Primitivos del lenguaje**: `Decimal<8, 2>[USD] where 0.00 .. 999999.99` |
| Redondeo | Definido por el usuario para sus estructuras | 5 modos del estándar (§3.5), obligaciones en el manifiesto de compilación |

## 4. Unidades y dimensiones

En Lean, las unidades se MODELAN como biblioteca (estructuras con
multiplicación canónica; mathlib tiene análisis dimensional). Funciona, pero
cada instancia, coerción y lema los escribe el usuario.

En Ábada son **gramática**: `unit N = kg * m / s^2;`, `Matrix<N, 1,
Decimal<8, 3>[kg]>`, genéricos de dimensión con cotas demostradas
(`: Dim in 1..1024`). El checker infiere la unidad de CADA expresión y
rechaza con contraejemplo (E0301/E0401) — sin que el usuario escriba una
sola línea de "teoría".

## 5. Lo que Lean hace y Ábada no (por diseño)

* **Demostrar teoremas generales**: ∀, inducción estructural, topología,
  probabilidades — fuera de alcance. Ábada no tiene `theorem` ni lógica de
  orden superior.
* **Pruebas interactivas y tácticas**: no hay sesión de prueba; el "sorry"
  de Ábada no existe — `assume(...)` es una obligación VISIBLE en el
  manifiesto que dev/test descarga con demostración o inserta como assert
  en runtime.
* **Reflexión y automatización abierta**: mathlib crece porque la
  automatización (tácticas escritas en Lean) crece. Ábada automatiza
  exactamente su gramática de contratos y nada más.
* **Ecosistema matemático**: miles de resultados formalizados y
  revisados. Ábada trae una stdlib de dominio (money, stat, si, linalg,
  random) con oráculos exactos — pequeña y honesta.

## 6. Lo que Ábada trae de fábrica y Lean no

* **`Decimal<P, F>` como sistema de tipos del lenguaje**, con presupuesto
  que la inferencia PROPAGA (+1 de acarreo en sumas) y errores específicos
  (E0101/E0102/E0203/E0205).
* **Backend de producción C99 Zero-heap**: arenas estáticas dimensionadas
  por el solver (E0801), ABI documentada, sin `malloc` — para embebidos y
  sistemas donde el heap está prohibido.
* **Prueba diferencial Rust/C bit a bit** en la propia suite (gcc compila
  el C emitido y el fusible explota si difiere).
* **LSP completo sin dependencias** con la firma INFERIDA en el hover
  (dígitos, escala, unidades e intervalo demostrado — antes del primer
  error), formato canónico con invariante `parse∘fmt∘parse = parse`,
  go-to-definition que salta al archivo del import.
* **Gestor de paquetes** con vendor content-addressed (FNV-1a 64) y lock
  reproducible byte a byte.
* **I/O de datos exacta**: `leer_csv<D, F>` — el CSV externo entra a
  mantisa/escala o es E0802; los datos jamás viajan en flotante ni fingen
  contratos.
* **Determinismo como política**: RNG de período completo con semilla fija
  — la simulación Monte Carlo es reproducible bit a bit (oráculo del
  corpus: π ≈ 3.25 con 16 puntos, exacto siempre).

## 7. Cuándo usar cada uno

* **Lean**: formalizar matemáticas; verificar que un ALGORITMO cumple una
  propiedad ∀; publicar la prueba revisada por la comunidad (mathlib);
  investigación donde la prueba ES el entregable.
* **Ábada**: ejecutar programas donde un centavo o un newton perdidos son
  el bug: nómina, facturación, ingeniería con unidades, simulación que debe
  ser reproducible, pipelines de datos exactos con contrato explícito; y
  generar C embebible sin heap para esos dominios.

**En una frase**: en Lean *la prueba es el programa* (el teorema es el
entregable y se construye interactivamente); en Ábada *el programa es la
garantía* (la verificación es automática y el entregable es la ejecución
exacta). Por eso Ábada no tiene tácticas y Lean no trae `Decimal<8, 2>`
con presupuesto propagado: resuelven preguntas distintas del mismo mundo
"verificado".

---

*Referencias: Lean 4 (cálculo de construcciones inductivas, kernel pequeño
de confianza), mathlib (la biblioteca matemática formal más grande),
proyectos históricos como el Liquid Tensor Experiment que muestran el
modelo de trabajo interactivo. Ábada: RFC-0001/0002/0003, GOLDEN-CORPUS
(vectores 1–177), EVALUACION-MADUREZ.*

---

*Nota M51 (2026-11-27): el documento se llamó `ABACO-VS-LEAN.md` hasta M50;
el renombre Ábaco → Ábada (v0.8.2) alcanza también a los docs VIVOS. El
snapshot histórico `ABACO-VS-LEAN-v0.5.0-m33.md` en Drive conserva su
nombre como hecho histórico (la historia no se reescribe).*
