# RFC-0002: Reglas de Tipado Precisas, Semántica Operacional y Cierre de Decisiones Abiertas

**Autor:** Omar Palomares Velasco (`@omarPVP123131`)
**Estado:** **ESTABLE — v1.0.0-rc.1 (M56, 2026-12-05).** Las reglas de tipado y semántica de este documento son CONTRATO: los códigos de diagnóstico E0xxx/E9xxx y sus mensajes son API PÚBLICA prometida (§10) — romperlos es breaking y exige minor+1 con deprecation avisada. M0–M56 implementados y verdes; esta versión cierra el ciclo v0.9 (M52…M55) y abre el freeze.
**Depende de:** RFC-0001
**Implementación de referencia:** Rust (Semantic Analyzer & Constraint Solver)
**Fecha:** 2026-11-27

---

## 1. Propósito y Alcance

RFC-0001 define la visión y los cuatro contratos del compilador. Este RFC:

1. **Cierra las cinco decisiones abiertas** de RFC-0001 §6 con justificación técnica (§2).
2. **Especifica con precisión** las reglas de tipado insinuadas pero no definidas: adición, literales, división, estrechamiento y presupuesto de dígitos (§3).
3. **Corrige dos inconsistencias** detectadas en el ejemplo de RFC-0001 §3 (§3.8 y Apéndice A).
4. **Añade las secciones faltantes**: universos numéricos Exact/Approx (§2.6), semántica de intervalos con aritmética afín (§4), semántica de valores y memoria (§8), reducciones (§7), validación en frontera (§6), "why not X" (§9), diagnósticos de primera clase (§10) y estrategia de testing (§11).

No se redefine el pipeline ni los pilares: todo lo aquí especificado encaja en el bloque 2 (*Semantic Analyzer & Constraint Solver*) del pipeline de RFC-0001 §4.

---

## 2. Registro de Decisiones (cierra RFC-0001 §6)

| # | Decisión | Resolución |
|---|---|---|
| D1 | Dimensiones no lineales | Aritmética lineal entera (QF-LIA) con solver propio; SMT (Z3) opcional tras flag `--solver=smt` |
| D2 | Matrices dispersas | Solo densas en v0.1; formatos estructurados tipados (banda, triangular, diagonal) como extensión post-M2 |
| D3 | Representación de `Decimal<D,F>` | Enteros escalados por **potencias de 10**: `i64` si `D ≤ 18`, `i128` si `D ≤ 38` |
| D4 | Backend MVP | Transpilación a **C99** con `restrict`, cero dependencias; Cranelift/LLVM post-M2 |
| D5 | Nombre y extensión | Propuestos: **Exacta** (`.exa`), **Ábada** (`.aba`), **Axioma** (`.axm`); decisión final tras verificación de marca |

### 2.1. D1 — Solver de dimensiones propio sobre QF-LIA

* **Gramática de expresiones de dimensión (v0.1):** `e := c | p | e + e | e − e | c · e | min(e,e) | max(e,e) | e / c` (con `c > 0` y división exacta). Esto cubre `2*N + 1`, `N/2`, cotas y reducciones acotadas.
* **Forma canónica:** toda expresión se normaliza a un vector de coeficientes enteros sobre parámetros + constante. Dos dimensiones son iguales si y solo si sus formas canónicas son idénticas.
* **Cotas (`lo..hi`):** generan desigualdades lineales resueltas con *simplex* entero exacto sobre instancias pequeñas (solo en tiempo de compilación, latencia insignificante).
* **Diagnóstico:** al fallar, el solver emite un **contraejemplo numérico** (una asignación de parámetros que viola la ecuación), lo que produce mensajes de error muy superiores a los de un SMT genérico.
* **Escape hatch:** `--solver=smt` delega las obligaciones difíciles a Z3 (QF-LIA). Lo no lineal (`N*N` como dimensión) queda **fuera de alcance en v0.1** con error `E0402` y sugerencia de reformulación.

### 2.2. D2 — Solo densas en v0.1

* `SparseMatrix` con `nnz` dependiente de datos rompe el contrato Zero-Heap (RFC-0001 §5.1): el tamaño de la estructura no sería computable en tiempo de compilación.
* Los **formatos estructurados** (banda, bidiagonal, triangular superior/inferior) sí tienen conteo de elementos computable al compilar: son tipables, apilables en arena y tienen kernels SIMD triviales. Cubren la mayoría de los usos reales (sistemas tridiagonales, matrices de covarianza trianguladas).
* `SparseMatrix` no estructurada queda pospuesta; si se incorpora, será como módulo explícito de heap con su propio contrato de cotas, nunca como el tipo por defecto.

### 2.3. D3 — Enteros escalados por potencias de 10

* Valor representado: `m · 10^−F` con `m` entero con signo. **Escala decimal, no binaria**: solo así `0.1` es exacto y la impresión decimal es trivial.
* `i64` si `D ≤ 18` (ruta rápida de ALU), `i128` si `19 ≤ D ≤ 38`. Un tipo declarado con `D > 38` es rechazado al compilar (`E0101`).
* **Rechazo de alternativas:**
  * *Escalado binario* (potencias de 2): `0.1` no es representable exactamente — viola el pilar 2.2.
  * *IEEE-754-2008 Decimal64/128*: son **decimales flotantes** (con cohortes), semántica distinta a la propuesta y sin aceleración nativa en los objetivos principales (x86-64/AArch64).
  * *BCD*: lento, sin vectorización, innecesario dado que el escalado por 10^F sobre enteros binarios ya es exacto.

### 2.4. D4 — Backend C99 para el MVP

* El contrato de no-aliasing (RFC-0001 §5.2) se traduce literalmente en punteros `restrict` legalmente emitibles, lo que habilita la auto-vectorización de clang/gcc **sin escribir intrinsics**.
* El codegen emite `static_assert` / `_Static_assert` con las constantes dimensionales como defensa en profundidad en el C generado.
* ABI de C = interoperabilidad gratuita con LÚMEN, Zaphyr, Rust y Python (RFC-0001 §5.3).
* Cranelift **no autovectoriza bucles escalares** hoy; sería un paso atrás en rendimiento. Se reconsidera post-M2, cuando el IR esté estable.
* Además, C99 permite *testing diferencial* trivial (compilar el mismo IR con clang/gcc/icc y comparar salidas bit a bit en Exact).

### 2.5. D5 — Nombre (propuesta, pendiente de verificación)

* Candidatos propuestos a votación del equipo:
  * **Exacta** (`.exa`) — captura la promesa central (guiño a *matriz exacta*; evoca el prefijo SI `exa`).
  * **Ábada** (`.aba`) — honra la herencia COBOL del cómputo exacto y decimal.
  * **Axioma** (`.axm`) — enfatiza los contratos del compilador como axiomas verificados.
* **Acción:** verificar colisiones de marca, dominio y repositorio antes de la votación. `.fx` se descarta (connota *effects/fixpoints*); `.num` es genérico y colisiona con paquetes existentes.

### 2.6. Universos numéricos: `Exact` y `Approx`

RFC-0001 no contempla punto flotante binario, pero un lenguaje de cómputo físico/matricial sin IEEE-754 no puede hacer FFT, solvers iterativos ni estadística. Se definen **dos universos explícitos**:

* **`Exact` (universo por defecto):** `Decimal<D,F>` con unidades, dimensiones y verificación de intervalos. Promesa: todo resultado es matemáticamente exacto salvo estrechamientos explícitos, cada uno registrado en el manifiesto de compilación (§4.4).
* **`Approx`:** `f32`/`f64` IEEE-754 **con unidades y dimensiones verificadas igualmente**, pero sin verificación de intervalos y con NaN/Inf posibles. Semántica de reproducibilidad: FMA contract off por defecto (flag para activarlo), orden de reducciones documentado.
* **Regla `E0701`:** la mezcla implícita entre universos está prohibida. Conversiones:
  * `approx(e)` — de `Exact` a `Approx`: total, siempre permitida (redondeo al f64 más cercano).
  * `exact_checked<P,F>(e)` — de `Approx` a `Exact`: retorna `Result`, porque un flotante arbitrario puede ser no finito o no representable en la escala destino.
* Las unidades y dimensiones aplican **idénticamente** en ambos universos (borrado de tipos, costo cero).

---

## 3. Reglas Precisas de `Decimal<D,F>` (universo `Exact`)

### 3.1. Invariantes de representación

* `Decimal<D,F>` representa valores `m · 10^−F` con `|m| < 10^D`, sujeto a `F ≤ D ≤ 38`.
* Dígitos enteros disponibles: `D − F`. Magnitud máxima representable: `(10^D − 1) · 10^−F` *(errata v0.1.1: la fórmula original `(10^(D−F) − 1) · 10^−F` era incorrecta; detectada al implementar el prototipo M0)*.
* Nativos: `i64` (D ≤ 18), `i128` (D ≤ 38). El compilador rechaza en la **declaración** todo tipo imposible (`E0101`).

### 3.2. Literales exactos

* Un literal decimal `d.dd` es **siempre un decimal exacto**, jamás un flotante binario.
* Tipo mínimo implícito: `F = dígitos tras el punto`; `D = dígitos de la parte entera (mínimo 1) + F`. Ejemplos: `1.00` → `Decimal<3,2>`; `0.001` → `Decimal<4,3>`; `42` → `Decimal<2,0>`.
* Un literal sin tipo se adapta a un destino `Decimal<D_t,F_t>` si `F_literal ≤ F_t` (padding exacto con ceros) y sus dígitos enteros caben en `D_t − F_t`. En caso contrario, error `E0201` con sugerencia de redondeo explícito.
* **Regla cultural:** todo literal flotante estilo C (`1e5`, `0.5f`) es error de sintaxis en universo `Exact`; los literales `Approx` usan sufijo explícito (`1e5f64`).

### 3.3. Adición y sustracción

| Operación | Escala | Dígitos | Unidades | Intervalo |
|---|---|---|---|---|
| `a + b` | `max(F_a, F_b)` | `max(D_a−F_a, D_b−F_b) + 1 + max(F_a,F_b)` | vectores idénticos (`E0301`) | `[lo_a+lo_b, hi_a+hi_b]` |
| `a − b` | `max(F_a, F_b)` | idéntico a la suma | vectores idénticos (`E0301`) | `[lo_a−hi_b, hi_a−lo_b]` |

* La alineación de escalas es un desplazamiento decimal **exacto** (multiplicar por potencia de 10), sin pérdida.
* El `+1` en dígitos es la cota de acarreo (over-aproximación conservadora, coherente con la filosofía de intervalos: el compilador deduce cotas, no mínimos exactos).

### 3.4. Multiplicación: resultado exacto y presupuesto de dígitos

* `a × b` produce el resultado **exacto** `Decimal<D_a+D_b, F_a+F_b>`. Unidades: suma de vectores de exponentes. Intervalo: `[min(p), max(p)]` sobre los cuatro productos de fronteras `{lo_a·lo_b, lo_a·hi_b, hi_a·lo_b, hi_a·hi_b}`, con redondeo dirigido hacia afuera si una frontera excede el presupuesto (§4.2).
* Potencia entera `x^n` (`n ≥ 1`): `Decimal<n·D_x, n·F_x>`, sujeta al mismo presupuesto.
* **Presupuesto de dígitos (`E0102`):** el `D` inferido de *cada subexpresión* debe cumplir `D ≤ 38`. Una cadena de multiplicaciones que lo exceda se rechaza en tiempo de compilación; para encadenar, el programador debe estrechar explícitamente los resultados intermedios con `round_<modo><F>`, lo que reinicia el presupuesto al tipo destino.
* Ejemplo del presupuesto: cuatro multiplicaciones encadenadas de `Decimal<10,2>` exceden `i128` (`D` = 10 → 20 → 30 → **40**); la tercera cadena es la última permitida sin estrechamiento.

### 3.5. División: inexacta por naturaleza, política explícita

* **Precondición (`E0601`):** el intervalo del divisor debe excluir el 0 (`0 ∉ [lo_b, hi_b]`), demostrado por el propagador de intervalos. En caso contrario, se exige `checked_div`.
* Sintaxis: `div_<modo><F_out>(a, b)` con `modo ∈ {half_even, half_away, floor, ceiling, truncate}`.
* Tipo resultante: `Decimal<D_out, F_out>` donde `D_out = dígitos_enteros(max |a/b| sobre intervalos) + F_out`, verificado contra el presupuesto.
* El cociente se ejecuta en runtime sobre enteros escalados con algoritmo de dígito de guarda documentado en la spec del runtime; **un solo redondeo**, al modo y escala pedidos.
* *Constant folding:* si ambos operandos son constantes de compilación, el cociente se calcula como racional exacto en el compilador y se redondea una única vez — nunca doble redondeo.

### 3.6. Conversión de escala y estrechamiento

* `round_<modo><F>`: convierte la escala `F → F` y recalcula `D`; aplicado a la misma escala es verificación y no-op.
* **Orden normativo:** primero el estrechamiento de **escala** (redondeo), luego el de **rango** (`saturate` / `checked` / `assume`). Toda asignación que requiera ambos debe redactarlos en ese orden; el compilador rechaza `saturate(round_half_even<2>(x))` escrito al revés (`E0204`).
* Estrategias de rango:
  * `saturate(e)` — recorta a `[min, max]` del destino. **Registrado en el manifiesto de compilación.** Advertencia normativa: en dominios financieros, `saturate` suele ser semánticamente incorrecto (recortar un total en lugar de reportar el error); `checked` debe ser la opción por defecto en ese dominio.
  * `checked(e)` — retorna `Result`/`Option`, fuerza manejo explícito en el llamador.
  * `assume(e)` — contrato con semántica precisa definida en §4.4.

### 3.7. Regla de asignación, parámetro y retorno

Una expresión `e : Decimal<D_e,F_e>[U_e]` con intervalo inferido `I_e` es asignable a un destino `Decimal<D_t,F_t>[U_t]` con rango `R_t` si y solo si:

1. `U_e == U_t` (vectores de unidades idénticos) — si no, `E0301`.
2. Mismo universo (`Exact` vs `Approx`) — si no, `E0701`.
3. **Escala:** si `F_e ≤ F_t`, padding exacto automático; si `F_e > F_t`, la expresión debe estar envuelta en `round_<modo><F_t>` — si no, `E0203`.
4. **Rango:** `I_e ⊆ R_t`; si no, debe aplicarse `saturate`/`checked`/`assume` — si no, `E0501`.

El diagnóstico indica cuál de las dos condiciones falló y sugiere el envoltorio mínimo.

### 3.8. Corrección del ejemplo de RFC-0001 §3

* `masas * acel` infiere el resultado exacto `Decimal<14,6>[N]` con intervalo `[−1_000_000.000000, 1_000_000.000000]`.
* El retorno declara `Fuerza = Decimal<12,4>`: la escala 6 → 4 **exige redondeo explícito** (regla §3.7.3). El original `return masas * acel;` es un error `E0203` según las propias reglas del RFC-0001 §2.2.
* Corrección: `return round_half_even<4>(masas * acel);`. El intervalo ya cabe en el rango representable de `Fuerza` (máx. `99_999_999.9999`), por lo que **no** se requiere `saturate`.
* RFC-0001 §3 se enmienda según el Apéndice A de este documento.
### 3.9. Módulo Ada exacto: `x'mod(m)` (M13, cierra O-4)
* `x'mod(m)` retorna el módulo ADA: `r = x − m·⌊x/m⌋` — el SIGNO siempre lo pone el divisor y `|r| < |m|`, calculado EXACTO sobre el dominio entero común (sin redondeo ni modo: el módulo no los necesita). Identidades: `(-7)'mod(3) = 2`, `(-7)'mod(-3) = -1`, `7'mod(-3) = -2`. El resto con signo del dividendo (C `%`, Ada `rem`) queda fuera de v0.4: los tramos financieros piden el módulo, no el resto.
* Precondición (E0601, misma norma que `'div`): `0 ∉ intervalo(m)` demostrado por el propagador; dentro de `checked` el intervalo es conservador (el alineado de `[lo_m, hi_m]`) y `m = 0` aborta en runtime.
* Tipo: escala `F_out = máx(F_x, F_m)` (alineación por padding exacto); `D_out` por `needed_digits` sobre el intervalo sound del residuo: `m > 0 → [0, hi_m]`, `m < 0 → [lo_m, 0]` — el residuo PUEDE ser 0 y el intervalo lo dice: usarlo como divisor de `'div` vuelve a exigir demostración (E0601 si no la hay).
* Unidades: `x` y `m` idénticas (E0301); el resultado las hereda. Alcance: solo escalares Exact (matriz → E9990).
* Sintaxis (RFC-0003 §5): el unario va detrás del postfix — `-7'mod(3)` es `-(7'mod(3))`; las identidades se escriben `(-7)'mod(3)`.

### 3.10. El byte indivisible para siempre (M55, la decisión UTF-8)

**LA DECISIÓN (frontera de identidad, no de features):** `Char` es UN
byte exacto (0..255, universo Exact) **PARA SIEMPRE**; una cadena `CStr`
es una secuencia UTF-8 de bytes; el lenguaje **NUNCA** segmenta grafemas
ni decodifica UTF-8 por su cuenta. La segmentación en grafemas
(cluster percibido por el usuario) pertenece a una **biblioteca del
usuario**, jamás al núcleo ni a la ROM. Esta decisión CONGELA la
frontera: cambiarla post-1.0 exige un RFC de compatibilidad (la misma
norma de la gramática congelada).

**Las cinco razones (todas del proyecto):**

1. **La identidad.** «El byte indivisible» está en la lista de lo que NO
   cambia jamás (CAMINO 1.0). El `Char` grafema la rompería por diseño.
2. **Cero dependencias (RFC-0003 §0).** Los grafemas exigen tablas de
   Unicode: enormes y MÓVILES (Unicode se versiona y los clusters de
   grafemas cambian entre revisiones). Una tabla versionada mata el
   determinismo byte a byte que la suite entera certifica.
3. **El espejo C exacto.** `strlen`/`strcmp` son byte a byte PRECISOS
   porque el byte es el átomo; un grafema no tiene espejo en la frontera
   C sin decodificar (y el NUL debe seguir ausente de las cadenas para
   que el espejo sea completo: el render termina donde C terminaría).
4. **La honestidad.** `largo(s)` dice BYTES y nunca miente; un `Char`
   grafema haría cada medida dependiente de una segmentación ELEGIDA
   (lo percibido por el usuario no está bien definido entre versiones
   ni entre locales). El byte es el único átomo sobre el que el idioma
   puede decir la verdad sin paquetería.
5. **UTF-8 ya funciona.** Las cadenas del corpus SON UTF-8 reales
   («Ábada» = 6 bytes: 195 129 98 97 100 97); `texto()` compone bytes
   verbatim; `byte(s, i)` entrega los bytes crudos (á = 195, 161). Lo
   único fuera de la frontera es FINGIR que un byte es un carácter.

**Las consecuencias congeladas (invariantes — la suite m55 las vigila):**

* El literal de carácter `#a` es ASCII-only **para siempre**: `#á` son
  DOS bytes UTF-8 y el byte es indivisible → error de sintaxis `E0900`
  (los literales se leen, los bytes se computan con `char(n)`).
* El dominio de `char(n)`/`codigo(c)` es el byte COMPLETO 0..255:
  `char(128)` y `char(255)` son bytes legítimos (no codepoints); fuera
  de 0..255 es `E0903` estático — el byte es el universo entero de
  `Char`.
* El set de escapes de los literales es **CERRADO** (`\"`, `\\`, `\n`,
  `\t`): añadir escapes (como `\u` o `\x`) es un cambio breaking que
  exige RFC — no se hace en ediciones menores.
* La comparación de cadenas es **byte-lexicográfica** (`strcmp` espejo)
  para siempre: el diccionario del byte dice la verdad sobre sus bytes,
  no sobre las letras.
* `NUL` (byte 0) existe como valor (`char(0)`) pero jamás dentro de una
  cadena: los literales lo rechazan y el render termina donde C
  terminaría — así el espejo `strlen`/`strcmp` es EXACTO.
* `largo(s)` cuenta BYTES (UTF-8 honesto) para siempre: jamás letras,
  jamás grafemas, jamás una «longitud percibida».

**Qué SÍ está permitido y sigue funcionando:** las cadenas transportan
UTF-8 arbitrario (el corpus completo lo demuestra); componer con
`texto()`, medir con `largo`/`byte`, leer bytes con `codigo`; la
segmentación o clasificación de Unicode — si algún día se necesita —
llega como paquete del usuario (M31/M46) operando sobre los bytes con
`byte(s, i)`, sin tocar el núcleo.

---

## 4. Semántica de Intervalos (refinamiento del pilar 2.3)

### 4.1. Representación interna: aritmética afín

* El propagador usa por defecto **aritmética afín** (símbolos de ruido) sobre decimales exactos, que preserva correlaciones: `x − x` infiere exactamente `[0,0]`, no `[−20,20]` como la propagación ingenua. Esto evita la explosión exponencial de intervalos en cadenas largas de operaciones.
* Se degrada a intervalos clásicos tras `k` términos de ruido (por defecto `k = 16`, configurable) o en puntos de fusión de bucles. Ambas representaciones son **exclusivamente de compilación**: costo cero en runtime.

### 4.2. Fronteras exactas y redondeo dirigido

* Toda frontera es un decimal exacto. Cuando un producto de fronteras excede el presupuesto de dígitos (§3.4), se redondea **hacia afuera** del intervalo al decimal representable más próximo, y la operación queda registrada como nota de compilación.

### 4.3. Bucles y acumulaciones

* Para un bucle con cota de iteraciones `N` computable por el solver de dimensiones (D1), el acumulador de `sum` infiere `[N·lo, N·hi]`; los productos infieren potencias de las fronteras. La cota `N` proviene de la forma canónica dimensional — **el solver de dims y el propagador de intervalos comparten el mismo motor**.

* **M15 — iteración honesta (`while`):** el bucle `while cond loop … end loop` se verifica SIN demostrar el conteo. La cabecera se evalúa desde el **PEOR CASO** (rango declarado de los `var` mutables del cuerpo; sin estrechamiento post-bucle — el bucle puede no ejecutarse ni una vez) y la terminación se registra como **obligación de prueba** en el manifiesto (R7, kind "terminación"): el acumulador que crece exige `assume`. En runtime el IR lleva un contador de iteraciones con presupuesto MAX_ITER = 1 000 000 (φ del contador + φ de acumuladores + `Assert` en la cabecera, espejo del `for`); agotarlo → `E0710`. Nada itera para jamás: `while true` es un programa con falla demostrable en la iteración 1 000 001.

### 4.4. Semántica precisa de `assume`

* `assume(e)` estrecha el intervalo inferido al rango declarado del destino y emite una **obligación de prueba** registrada en el manifiesto de compilación (archivo, línea, rango asumido).
* Perfiles de build:
  * `dev` / `test`: se inserta un *assert* en runtime en el punto del `assume` (pánico con el código de diagnóstico).
  * `release`: el chequeo se omite, pero el manifiesto lo registra — ningún `assume` es jamás silencioso.
  * `--prove` (implementado en M4): descarga las obligaciones lineales demostrables con el **proverbio propio de intervalos exactos** (alineación a la escala máxima y contraste contra 0; literales flotantes se demuestran por valor). Las descargadas al compilar desaparecen del manifiesto; la restante queda como obligación para dev/test. Sin dependencias externas: Z3 permanece PROHIBIDO en el prototipo (cero deps, RFC-0003 §0); `--solver=smt` de D1 sigue siendo la puerta especificada si el corpus futuro lo exigiera.
* Si el intervalo ya está contenido en el rango, el `assume` se auto-descarga con una nota de compilación.
* La misma obligación cubre la **terminación de `while`** (M15, §4.3): el assert de la cabecera contrasta el contador de iteraciones contra el presupuesto; su violación ES `E0710` (perfil dev/test).
* Esto alinea `assume` con la semántica de SPARK y elimina el agujero de solidez de la propuesta original.

---

### 4.5. Propiedades nombradas: `property` / `ensures` (M34, el destilado de Lean)

En Lean el usuario CONSTRUYE la prueba con tácticas y el kernel la
comprueba. Ábada destila la IDEA sin el modelo interactivo: la propiedad se
NOMBRA y el SOLVER de intervalos es la única táctica — la descarga es
automática, decidible y con contraejemplo.

```
property no_negativo (x : Decimal<8,2>[USD] where 0.00 .. 99999.99) : x >= 0.00[USD];

export function liquidar (base : Salario) -> Decimal<10,2>[USD]
    ensures no_negativo(base);
```

Reglas precisas:

1. **Cuerpo decidible**: el cuerpo de una `property` es UNA comparación
   lineal (`Cmp`): `==, !=, <, <=, >, >=` entre expresiones Exact. Cualquier
   otra forma es **E0208** (no es descargable por intervalos).
2. **Descarga en la FIRMA**: los argumentos de la cláusula (`ensures
   no_negativo(base)`) son expresiones del espacio del CALLEE; el checker
   los infiere con los intervalos DECLARADOS (`where`) y decide con el
   solver. Si se demuestra → nota `property N DEMOSTRADA en la firma` en el
   manifiesto; si no → nota de OBLIGACIÓN (no es error: el `where` completo
   puede ser demasiado grueso para la relación).
3. **Descarga en CADA CALL SITE**: la propiedad se instancia
   POSICIONALMENTE con los intervalos REALES de los argumentos de la
   llamada (más finos que el `where` — el dato que atraviesa el Flujo C).
   Un call site que no la satisface es **E0209** con contraejemplo:
   intervalos exactos enlazados + cuerpo, con el span de la llamada en el
   módulo llamador.
4. **El contrato viaja con la firma**: `EnsuresItem` es autocontenido
   (propiedad resuelta + args) dentro de `FnInfo` → `inject_external` lo
   cruza a los importados: el módulo que importa TAMBIÉN contrata.
5. **Universo**: solo Exact; los argumentos Approx hacen la cláusula no
   descargable (los intervalos no existen allí).
6. **Errores de contrato**: **E0206** propiedad desconocida (módulo-local:
   las propiedades no se exportan en v0.5), **E0207** aridad de la
   instanciación, **E0208** cuerpo no decidible, **E0209** violación en
   call site, **E0210** propiedad duplicada.
7. **Sin runtime**: la descarga es estática; el binario no lleva asertos
   extra. Lo que la firma demostró vale para todo call site futuro.

## 5. Unidades (refinamiento del pilar 2.4)

### 5.1. Álgebra

* Vector disperso de **exponentes enteros** sobre unidades base; las derivadas se expanden a la declaración (`N = kg^1·m^1·s^−2`).
* Igualdad de vectores para suma/resta; suma/resta de vectores para multiplicación/división; exponentes enteros para potencias.
* Los exponentes **racionales** (unidades logarítmicas, dB) quedan fuera de alcance v0.1: rompen la factorización única que hace trivial la igualdad de vectores. Post-1.0 como extensión.

### 5.2. Divisas y procedencia (mejora sobre RFC-0001 §2.4)

* Las divisas son unidades ordinarias para el álgebra (`USD/EUR` es una unidad compuesta válida). Lo **no algebraico** de los tipos de cambio se captura con **tipado de procedencia**: toda tasa proviene de una `Fuente<T>` etiquetada (proveedor, fecha), y el checker exige consumir una fuente para producir una tasa. La pregunta "¿de dónde salió este tipo de cambio?" pasa a ser un error de compilación.

```text
-- Errata v0.3.1 (RFC-0003 §8, aplicada): las cotas where SON la demostración
-- que el compilador consume para aceptar el retorno sin checked.
type MontoEUR            = Decimal<12, 2>[EUR]       where 0.00 .. 10000000.00;
type TipoCambioUSDperEUR = Decimal<12, 6>[USD / EUR] where 0.000001 .. 100.000000;

fn convertir_eur_a_usd(
    monto: MontoEUR,
    fx:    Fuente<TipoCambioUSDperEUR>       -- procedencia obligatoria
) -> Decimal<12, 2>[USD] {
    let bruto = monto * fx.valor();          -- exacto: Decimal<24, 8>[USD]
    return bruto'round(2, half_even);        -- F: 8 -> 2, rango ≤ 10^9 demostrado por las cotas where
}
```

### 5.3. Borrado verificado

* Las unidades ocupan cero bytes en runtime. El codegen lo **demuestra** emitiendo `_Static_assert(sizeof(T) == sizeof(underlying))` en el C generado.

---

## 6. Validación en la Frontera ("one check at the border")

* Las funciones exportadas vía FFI reciben pares `(ptr, len)` crudos; el envoltorio generado valida `len` contra la cota dimensional **exactamente una vez**, convierte a la representación interna y todo el código interior queda libre de chequeos en runtime (demostrable por construcción y auditable en el manifiesto).
* Las dimensiones acotadas `Matrix<1..1024, 3, T>` se materializan en slots de arena con capacidad `hi`; el compilador emite un **reporte de presupuesto de memoria estática** (bytes de stack + arena por función exportada). Exceder un presupuesto declarado por módulo es error `E0801`.
* Datos externos no verificados son **intipables** sin pasar por la frontera: el sistema de tipos garantiza que no existe ruta de datos que eluda la validación.

---

## 7. Reducciones y Composición Matricial

| Operación | Dimensión | Unidad | Intervalo |
|---|---|---|---|
| `sum(M)` | (R,C) → (1,1) | invariante | `[N·lo, N·hi]`, `N` = cota de elementos (§4.3) |
| `sum_axis(M, eje)` | (R,C) → (1,C) / (R,1) | invariante | idem, `N` = cota del eje |
| `dot(v, w)` | (1,R)·(R,1) → (1,1) | invariante | idem |
| `map(f, M)` | (R,C) → (R,C) | aplica el álgebra de `f` | imagen de `f` sobre el intervalo |
| `transpose(M)` | (R,C) → (C,R) | invariante | invariante |
| `matmul(A, B)` | exige `cols(A) == rows(B)` | producto de unidades | `[K·min(ab), K·max(ab)]` con `K = cols(A)` |

Las reglas de elemento (`map`, `zip`) exigen dimensiones idénticas; `matmul` usa la cota `K` del solver de dimensiones para el intervalo de la suma acumulada.

---

## 8. Semántica de Valores y Memoria

* **Paso por valor:** el compilador decide movimientos y copias. El lenguaje de superficie **no tiene tipos de referencia**: la prohibición de aliasing (RFC-0001 §5.2) se cumple estructuralmente, no por análisis.
* **SSA:** cada valor se define una vez; los bucles usan acumuladores con tipado fijo por las reglas §4.3/§7.
* **Zero-Heap:** arenas estáticas dimensionadas por el solver; reporte de presupuesto por módulo; `E0801` al excederlo.
* **M15 — escritura a elemento (`M[i, j] := x`):** en sitio sobre una matriz `var` con almacenamiento **LOCAL** (inicializada con literal de matriz). Asignar un parámetro u otra matriz COMPARTE almacenamiento en el C emitido (puntero): la escritura sobre esos alias se rechaza (E9990, "exige almacenamiento LOCAL") — la copia elemental (literal construido elemento a elemento) es el camino soportado en v0.4. Índices con las mismas reglas que la lectura (E0403/E0402); límites defendidos en runtime en ambos backends (intérprete y C con `aba_abort`). Índices dinámicos `lit ± var-de-bucle` en escritura: M16.
* Sin punteros, sin `&mut`, sin GC — el IR es SSA puro sobre valores, lo que hace el backend trivialmente serializable y verificable.

---

## 9. Why Not X

| Alternativa | Qué ofrece | Por qué no basta |
|---|---|---|
| **Ada / SPARK** | Rangos nativos, decimal fijo nativo, verificación formal con GNATprove | Sin dimensiones matriciales en el tipo, sin álgebra de unidades nativa, sin inferencia automática de intervalos; requiere anotación manual extensa |
| **F# (units of measure)** | Álgebra de unidades con inferencia, muy ergonómica | Runtime .NET con GC, flotantes IEEE por defecto, sin punto fijo exacto, sin dimensiones, sin intervalos |
| **Rust + nalgebra + rust_decimal + uom** | Seguridad de memoria, dims por const generics, decimal | Tres sistemas de tipos que no conversan entre sí; const generics sin aritmética; sin inferencia de intervalos; el borrow checker no garantiza no-aliasing para SIMD |
| **Julia + Unitful.jl** | Unidades y matrices elegantes | Dinámico, GC, dispatch en runtime; ideal para exploración, no para certificación estática |
| **Fortran moderno + herramientas externas** | Rendimiento vectorial de referencia | Sin rangos, sin unidades, sin punto fijo exacto; la seguridad depende de disciplina externa al lenguaje |

**Conclusión:** no existe una alternativa que integre los cuatro contratos con inferencia automática y costo cero en runtime. El diferenciador es la **integración en un único solver con buenos diagnósticos** — no cada pieza aislada.

---

## 10. Diagnósticos como Workstream de Primera Clase

* **CONGELADO (v1.0.0-rc.1): los códigos E0xxx/E9xxx y sus mensajes son
  API PÚBLICA PROMETIDA.** Desde `v1.0.0-rc.1` añadir códigos es
  compatible; cambiar el significado de uno existente, renumerarlo o
  quitarlo es BREAKING (minor+1 con deprecation avisada). El catálogo
  del Apéndice B y la sugerencia canónica por código (M41) son parte
  del contrato — la suite (m41, m56) los vigila.
* El solver es el producto; sus errores son la interfaz de usuario. Códigos estables (Apéndice B), spans precisos, y todo error incluye: la ecuación fallida, los valores que el solver conocía y hasta 3 correcciones sugeridas.
* `--explain E0301` imprime la derivación completa (cómo se expandió `N` a vectores base y dónde difieren).
* Salida estructurada `--diag=json` para IDEs; LSP post-M1.

Ejemplo de diagnóstico dimensional:

```text
error[E0401]: las dimensiones no se unifican en la multiplicación
  --> dinamica.exa:15:12
   |
15 |     return acel * masas;
   |            ^^^^^^^^^^^^ se exigía cols(acel) == rows(masas): 3 ≠ N_PARTICULAS
   |
   nota: acel:  Matrix<1, 3, Aceleracion>      → cols = 3
   nota: masas: Matrix<N_PARTICULAS, 1, Masa>  → rows = N_PARTICULAS (no unificado)
   ayuda: la multiplicación matricial exige cols(A) == rows(B);
          ¿querías `masas * acel` (produce Matrix<N_PARTICULAS, 3, _>)?
```

Ejemplo de diagnóstico de unidades:

```text
error[E0301]: los vectores de unidades no coinciden en la suma
  --> fusion.exa:8:20
   |
8 |     let x = pos + vel;
   |             ^^^  ^^^  unidades [m] ≠ [m/s]
   |
   nota: pos: Decimal<8,3>[m]      → vector (m: 1)
   nota: vel: Decimal<8,3>[m / s]  → vector (m: 1, s: -1)
   ayuda: para combinar magnitudes de distinta dimensión, expresa la relación
          explícitamente (p. ej. `pos + vel * dt` con `dt: Decimal<_,_>[s]`).
```

---

## 11. Estrategia de Testing

* **Intérprete de referencia del IR** (independiente del backend) como oracle.
* **Testing diferencial:** el mismo programa ejecutado en el intérprete y en el C99 emitido; comparación bit a bit en `Exact`, tolerancia documentada en `Approx`.
* **Golden corpus:** programas aceptados y rechazados con *snapshots* de diagnósticos; todo cambio de diagnóstico se revisa en PR.
* **Propiedades del solver** (verificación propiedad-propiedad): unificación conmutativa e idempotente; intervalos monótonos (más información nunca agranda el intervalo); fuzzing de expresiones de dimensiones.
* **Kani** para verificar el runtime en Rust del solver y de la frontera FFI.

---

## 12. Plan de Hitos (actualizado tras D4)

| Hito | Semanas | Entregable |
|---|---|---|
| Hitos | Sem. | Alcance | Estado (2026-11-27) |
|---|---|---|---|
| **M0** | 0–2 | Álgebras en papel + prototipo del type-checker en Rust sin parser (AST manual) que emite `E0301`/`E0401`/`E0501` reales | ✅ 10/10 corpus, 8 mutaciones rechazadas |
| **M1** | 3–6 | Lexer/parser completo, solver de dimensiones con formas canónicas, diagnósticos estructurados `--diag=json` | ✅ 28 tests, los 3 `.aba` reales desde disco |
| **M2** | 7–10 | IR SSA + intérprete de referencia + backend C99 de `Exact`; golden corpus v1 | ✅ 22 vectores bit a bit oráculo↔C99 |
| **M3** | 11–14 | Frontera FFI, manifiesto de supuestos, presupuesto de memoria estática, primer módulo real | ✅ 13 tests, `gen/demo_real.c` corre |
| **M4** | 15+ | Universo `Approx` y mezclas controladas; `--prove` | ✅ 24 tests (124 total) — `--prove` por intervalos exactos, SIN Z3; golden Approx con tolerancia documentada (§11) |

**Nota M4:** el requisito original decía "`--prove` con Z3"; la implementación lo supera sin dependencias: las obligaciones lineales del corpus se demuestran por razonamiento de intervalos exactos (alineación a escala máxima + literales flotantes por valor). La decisión "Z3 prohibido — cero dependencias" de RFC-0003 §0 manda sobre D1.

**M5 (extensión post-plan, 2026-11-27):** optimizaciones semánticamente transparentes sobre el IR (folding exacto verificado, CSE con mapa de alias sobre SSA lineal, DCE con lista blanca sin trampas). Aceptación: el golden corpus con salida **idéntica** opt vs no-opt en oráculo y C99 emitido — D4 "el oráculo como contrato", ahora en su papel de contrato de optimización. 138 tests verdes.

**M6 (extensión post-plan, 2026-11-27):** linking multi-módulo real. `import statslib.*;` descubre la clausura contra archivos hermanos `<dir>/<segmento>.aba` (recursivo, cota de profundidad 8; ciclo → `E0100`; `module X;` debe cuadrar con el archivo; SOLO `std.*` es declarativo — un import real con archivo ausente es `E0100`, nuevo código del Apéndice B). Las firmas `export` de las dependencias se INYECTAN en el entorno del principal con comparación estructural de tipos resueltos; lo privado o genérico queda oculto y llamarlo da `E9990` con hint nombrando al módulo. La sombra local manda (checker y linker deciden igual). El IR se fusiona con nombres calificados `{módulo}.{fn}` — símbolos C únicos `aba_{main}_{mod}_{fn}` vía `san()` — y el C emitido compila y enlaza (prototipos adelantados de todas las funciones del módulo fusionado). Biblioteca de aceptación: `examples/statslib.aba` + `examples/cliente.aba` (GOLDEN vectores 41–47). 154 tests verdes.

**M7 (extensión post-plan, 2026-11-27):** stdlib embebida en el binario — `std.*` deja de ser declarativo (M6) y resuelve contra la ROM que viaja DENTRO del ejecutable (`checker/stdlib/*.aba` vía `include_str!`, cero deps, binario único). `std.money` (Exact, sin unidades, sin genéricos): `centavos` (half-even), `trunca` (hacia cero), `aplica_tasa` (un redondeo final), `mitad` (divisor literal demostrado ≠ 0); `std.si` mínimo (el corpus M0 ya importaba `std.si.*` como placeholder). Un `std.*` no registrado es `E0100`. La gramática acepta `module std.money;` (nombres punteados, RFC-0003 0.4.1). Las cláusulas `where` ENCADENAN entre módulos: la demostración de rango del llamador es la que acepta la llamada a la stdlib (sin ella, E0501). La sombra local manda también sobre std. Cliente de aceptación: `examples/stdcliente.aba` (GOLDEN vectores 48–53). 172 tests verdes.

**M8 (extensión post-plan, 2026-11-27):** genéricos cross-módulo — se levanta la limitación documentada en M6. Las firmas genéricas exportadas cruzan con su `GenericParam` (nombre + cota `1..K`) intacto; C se liga por unificación con las dims REALES de los argumentos y las cotas del callee SE CONTRASTAN en cada llamada: ligadura concreta fuera de `[lo,hi]` → `E0402` ("la ligadura C=20 viola la cota declarada 1..16 de sumaN"); paso simbólico exige que la cota del llamador SUBSUMA la del callee — el cierre de soundness que faltaba también intra-módulo (antes nada contrastaba). Hueco flotante cerrado: `assignable_fval` comparaba dims por igualdad y nunca ligaba genéricos con matrices flotantes concretas. La ROM también exporta genéricos (`std.money.sumatoria<C in 1..10>`). Los alias NO cruzan módulos (M6 inyecta firmas, no tipos): el llamador declara el suyo estructuralmente idéntico. IR y backend sin cambios estructurales (las dims ya viajaban como argumentos runtime desde M3). GOLDEN vectores 54–57. 183 tests verdes.

**M9 (extensión post-plan, 2026-11-27):** stdlib v2 — la ROM crece a 3 módulos. `std.stat`: media flotante GENÉRICA (`media<C in 1..64>`) cuyo conteo `n : Approx64` viaja como parámetro dimensionless — el álgebra de unidades flotantes ya lo trata (`[s]/[] = [s]`, sin conversión Dim→valor); varianza por la fórmula computacional `E[x²] − m²` vía matmul (`v'*v`) → `[s^2]`; media EXACTA (`media_exacta<C in 1..8>`) con UN `'div` cuyo divisor `Conteo = Decimal<3,0> where 1..999` demuestra ≠ 0 POR TIPO (R3 sin checked; la cota ENCADENA al llamador — sin acotar es `E0501`) y retorno honesto `Decimal<13,6>` (con n=1 la media es la suma completa: 13 dígitos demostrado por intervalos). `std.si`: prefijos SI exactos (`kilo/mega` ×10³/×10⁶ con `'round` identity; `mili/micro/centi` ÷10^k con escala destino ampliada — exactos sin pérdida; divisores LITERALES demostrados por forma). Limitación documentada: unidades CONCRETAS `[s]` en las firmas de la stdlib (monomorfismo; params `[*]` transparentes = candidato M10). GOLDEN vectores 58–63. 195 tests verdes.

**M10 (extensión post-plan, 2026-11-27):** parámetros `[*]` transparentes a unidades — se levanta la limitación de M9 para el universo Approx. `Approx64[*]` y `Approx64[*^2]` declaran unidad comodín: una pseudo-unidad `*` que viaja SIMBÓLICA en el `UnitVector` (exponentes con la misma álgebra — `[*]/[]=[*]`, `[*]·[*]=[*^2]`, `[*^2]−[*^2]=[*^2]`), por lo que el CUERPO de la función se verifica sin unidad concreta. La unidad CONCRETA del primer argumento aplicable liga `*` en cada llamada (`infer_call` → `substitute_wild`: `[*^k] → bound^k`) para TODA la firma: params forzados a la misma unidad y retorno heredado con sus potencias (`varianza` ligada a `[m]` retorna `Approx64[m^2]`). Las mezclas siguen `E0301` ("m ≠ s") — la instanciación no las esconde. `std.stat.media/varianza` pasan a `[*]`: datos `[s]` y `[m]` consumen la MISMA función de la ROM (un solo símbolo C: las unidades se borran tras el checker). Alcance: solo Approx (Decimal con unidad implica escala y ABI — v0.5). GOLDEN vectores 64–67. 205 tests verdes.

**M11 (extensión post-plan, 2026-11-27):** conversión Dim→valor — builtins contextuales `rows(e)`/`cols(e)` que materializan la dimensión REAL como `Decimal` exacto dimensionless con intervalo `[max(1,lo), hi]` demostrado por `eval_bounds` de la cota (`Dim in lo..hi` o dim literal; la base 1 garantiza lo ≥ 1). En Exact ese intervalo ES la demostración R3: `sum(v)'div(rows(v), 6, half_even)` sin checked (0 ∉ [1,8]); en Approx atraviesa `approx()` (explícito, R4) — la división flotante no verifica cero estáticamente (E0601 es runtime) y rows ≥ 1 nunca la dispara. Los ops IR `RowsOf`/`ColsOf` (presentes en listing/interp/backend desde M2 SIN productor) se generan por fin (`Kind::Dec` escala 0). `std.stat` v4: `media`/`varianza`/`media_exacta` sin el conteo explícito `n` — la restricción artificial documentada en M9 desaparece y el tipo `Conteo` se retira (el encadenado `where` sigue cubierto por `std.money` Tasa). GOLDEN vectores 68–71 (los 58–59 y 65–66 evolucionan: sin n). 214 tests verdes.

**M12 (extensión post-plan, 2026-11-27):** `CStr` — cadenas de frontera para el ABI C (O-5, último punto abierto de RFC-0003; motivación original: `aba_error_message`). Alcance honesto: SOLO literales inmutables de fuente (escapes `\"`, `\\`, `\n`, `\t`; otro escape o cadena sin cerrar → E0900) y SOLO hacia afuera: un parámetro `CStr` se rechaza al construir la firma (E9990, "solo como RETORNO"); el literal SOLO retorna/asigna a `CStr` (E0301 "solo asigna/retorna a CStr" en otro destino) y ningún valor calculado puede volverse `CStr` (E0301 — el literal es la única fuente). IR: `Ins::StrLit` (`Kind::Str`) con listing de texto crudo y retorno `-> cstr`; intérprete `Val::Str`; ABI: retorno `const char *`, driver generado imprime con `fputs`, y el catálogo del Apéndice B VIAJA en el C emitido como `abada_{modulo}_error_message(int)` — calificado por módulo para que varios `.c` enlazados juntos no colisionen (regresión capturada en m12) — con fallback "error desconocido". La alternativa (engordar la ROM con `std.text`/`std.fmt`) queda documentada y se rechaza en esta versión. GOLDEN vectores 72–78. 228 tests verdes.

**M13 (extensión post-plan, 2026-11-27):** atributo `x'mod(m)` (O-4, cierra el último punto de lenguaje postergado de RFC-0003 §9) — módulo ADA exacto: r = x − m·⌊x/m⌋ con el signo del divisor y |r| < |m|, sobre el dominio entero común SIN redondeo (escala F_out = máx(F_x, F_m) por padding exacto). Precondición E0601 demostrada (0 ∉ intervalo(m); dentro de checked el intervalo es conservador y el runtime defiende la frontera); intervalo resultado sound por forma ([0, hi_m] / [lo_m, 0] — el residuo puede ser 0 y usarlo como divisor re-exige demostración); unidades idénticas (E0301); solo escalares Exact (matriz → E9990). IR `Ins::Mod` FUERA de la lista blanca del DCE (puede abortar); C emite el helper `aba_imod` (cociente trunc + corrección de signo). El resto con signo del dividendo (Ada `rem`) queda fuera de v0.4. GOLDEN vectores 79–82. 241 tests verdes.

**M14 (extensión post-plan, 2026-11-27):** biblioteca matemática mínima — se cierra la deuda de spec de RFC-0003 §2 y el hueco científico del universo flotante. `dot(a, b)`: producto punto = suma del Hadamard (azúcar en el lower, SIN IR nuevo); dims idénticas exigidas (E0401), unidades multiplican ([m]·[m]→[m²]), conteo exacto demostrado por cotas — el intervalo del producto CORRIGE la firma del llamador (el dot de `Decimal<6,2>` exige retorno `Decimal<13,4>`: ±299 999 400.0003 no cabe en 12 dígitos, y el checker lo dicta). `sum_axis(m, eje)`: eje 0 suma filas → vector fila 1×C, eje 1 suma columnas → columna R×1; el conteo de cada salida es la cota del dim colapsado (E0402 si no demostrable); IR `Ins::SumAxis` + helper C `aba_matsumaxis(_f)`; el índice de dims del emisor (`mat_dims_expr`) aprendió el brazo — lección: TODA instrucción productora de matrices necesita brazo allí o el emisor salta la función. Math Approx: `sqrt` exige exponentes PARES en la unidad ([m²]→[m] — la unidad se divide, ningún otro lenguaje lo verifica), `exp`/`ln`/`sin`/`cos` exigen argumento dimensionless (las unidades no atraviesan la transcedental, E0301); el Exact NO tiene transcendentes en v0.4 (E9990 — atraviesa `approx()` explícito, R4); C vía `<math.h>` + `-lm` documentado. `'abs` flotante preserva unidad y dims. `map` queda POSTERGADO explícito (funciones de primera clase). GOLDEN vectores 83–87. 253 tests verdes.

**M15 (extensión post-plan, 2026-11-27):** iteración honesta — la brecha que separaba "verificador" de "herramienta": ordenamiento y acumuladores libres. `while cond loop … end loop`: la condición debe ser `Boolean` puro; NO se exige cota demostrable — la cabecera se verifica desde el PEOR CASO (rango declarado de los `var` mutables, sin estrechamiento post-bucle) y la terminación es una OBLIGACIÓN en el manifiesto (R7, kind "terminación"). El IR baja como espejo del `for`: φ del contador (entry 0, latch +1) + φ de acumuladores + `Assert c ≤ MAX_ITER` (1 000 000) en la cabecera — el runtime emite `E0710` al agotarlo (`while true` falla en la iteración 1 000 001, no cuelga). Escritura a elemento `M[i, j] := x`: en sitio sobre matrices `var` con almacenamiento LOCAL (init con literal de matriz); asignar un parámetro/otra matriz COMPARTE memoria en C — el checker lo rechaza (E9990) y exige copia elemental. Elemento con `assignable_val` propio (Exact-only: FReal/FVal → E9990), índices con reglas de lectura (E0403/E0402) y límites en runtime en intérprete (E0403) y C (`aba_abort`). Limitación documentada: índices dinámicos `lit ± var` en escritura → M16 (destranca mediana M17, Jacobi/Newton). GOLDEN vectores 88–90. 266 tests verdes.

**M16 (extensión post-plan, 2026-11-27):** `std.linalg` exacta — el `Result` alcanza a las MATRICES. `Result<Matrix<…>>` de primera clase: retorno de funciones, sufijo `?` cruzando módulos (cliente → ROM) y binding del PAYLOAD (`var m = f()?`). Cada `checked` de asignación/enlace usa el rango del TIPO DECLARADO del destino (`checked_override`) — no el del retorno de la función (semántica M3, que seguía vigente para el `return checked(x)`). φ-fusión en `if` para `var` escalares Y MATRICES: el predecesor REAL del bloque de unión es la salida del bucle interno (con bucles anidados en la rama); las matrices participan como en los bucles (escritura en sitio, buffer privado por tmp porque `P := Q` baja a `CopyMat`). Copia por valor de matrices en la frontera (`var y = v` → `aba_copy_mat`; mutar la copia no toca al parámetro — se retira la prohibición de alias M15 para el init-copy; escribir sobre el PARÁMETRO sigue E9990). ONE CHECK AT THE BORDER también al ENTRAR al intérprete: los argumentos de `--exec`/`run_entry` se alinean a la escala declarada del parámetro (matrices incluidas). ABI C: `Result<Matrix>` = `aba_res f(…, aba_i128 *restrict out)` (payload por `out`, canal Err por el retorno); divisor-cero GUARDADO en C — el div pelado que alimenta directamente a un `checked` no se emite y el guard computa con `err = 601` (singular → Err, NUNCA abort); firma sin coma colgante cuando no hay params; `mat_dims_expr` con brazos param y φ (guarda anti-ciclo). ROM `std.linalg`: `solve<C : Dim in 1..8>(A, b)` — Gauss-Jordan exacto `Decimal<12,6>`, bucles anidados 3 niveles + `if i /= k` con bucle dentro, `'div` por pivote en `checked` (singular → `Err(E0601)`; desborde del elemento → `Err(E0501)`). Limitaciones honestas: `case … when Ok/when Err` sigue E9990 (v0.5); dominancia diagonal DEMOSTRADA → sin checked (v0.5); unidades en matrices-Result del ROM (v0.5). GOLDEN vectores 91–95. 282 tests verdes.

**M17 (extensión post-plan, 2026-11-27):** raíz EXACTA con intervalo demostrado + estadística de orden. `x'sqrt(F, modo)` — atributo sobre Exact (escalar y elemento a elemento en matrices): N = x·10^(2F) EXACTO (precondición demostrada 2F ≥ escala(x) → `E0203`), r = ⌊√N⌋ por búsqueda binaria (u128, sin ramas de overflow) y el umbral entero **N ≥ r²+r+1** decide el redondeo SIN empates — (r+½)² = r²+r+¼ jamás es entero, así que la comparación entera ES la demostración de que q es el sqrt CORRECTAMENTE redondeado (intervalo que ENCIERRA: r² ≤ N < (r+1)²). x posiblemente negativo → `E0602` (nuevo código en el Apéndice B); unidad con exponentes PARES ([m²]→[m], `E0402`). Índices GENERALES demostrados: cualquier expresión Exact con intervalo ENTERO ⊆ [1, dim] indexa (`var` con intervalo probado, `(n+1)'div(2, 0, floor)`, lit ± var-bucle) — IR `Ins::ToInt` (Dec escala-0 → int64) y el runtime conserva su defensa `E0403` de límites reales. ROM `std.stat` v5: `mediana<C in 1..64>` (orden por SELECCIÓN con swaps en sitio — M15 destranca — sobre copia por valor — M16; par central promediado con `'div(2)` demostrado; índice `pos` con intervalo [1, C] demostrado), `minimo`/`maximo` de un pase. Limitación honesta: el intervalo del producto NO rastrea identidad de expresiones (dot(v,v) puede "parecer" negativo → `'abs` documenta Σx² ≥ 0 de forma sound). Cliente de aceptación: `examples/analisis.aba`. GOLDEN vectores 96–100. 296 tests verdes.

**M18 (extensión post-plan, 2026-11-27):** math flotante COMPLETA + tooling. Seis builtins nuevos del universo Approx: `tan`/`asin`/`acos` (1 argumento, códigos 6–8 de `Ins::MathFn`) y `atan2`/`pow`/`hypot` (DOS argumentos, IR nuevo `Ins::MathFn2` con códigos 9=atan2 10=pow 11=hypot). Reglas heredadas de M14 y extendidas: todo lo transcedental es Approx (E9990 sobre Exact — R4); `atan2`/`pow` exigen argumentos dimensionless (el radián es adimensional en SI — los ángulos van SIN unidad, E0301); `hypot` exige catetos HOMOGÉNEOS — unidades IGUALES — y las COMPARTE ([m]·hypot(3[m],4[m]) = 5[m]; heterogéneos → E0301) — es la única transcedental con unidad de resultado no-trivial y espeja la identidad pitagórica que estabiliza. Ancho: F32 solo si AMBOS argumentos son F32; la mezcla promociona a f64 y el resultado toma el MÁXIMO de los anchos (la llamada es frontera de promoción explícita, no viola E0701). `Ins::MathFn2` entra en los helpers dst()/srcs() del IR, listing (`v9 = hypot(v7, v8)`), intérprete (f64 de Rust: `atan2/powf/hypot`) y C (`atan2/pow/hypot` de libm con sufijo `f` solo si ambos F32; `-lm` documentado). Tooling: `--emit-json` (src/ir/json.rs — espejo del listing en JSON escrito a mano, el crate sigue sin dependencias: función/params/ret/dims/bloques con φ/instrucciones-texo/término; estructura el SSA sin reinterpretarlo) y `--bench <file> <fn> [N]` (ns/iter del oráculo con warmup — comparar versiones, no certificar números). Frontera del oráculo EXTENDIDA: `--exec` con literales Exact sobre parámetros Approx64/32 los convierte a su f64 MÁS CERCANO (el mismo redondeo de `approx()` — texto decimal → parse f64). Cliente de aceptación: `examples/geo.aba` — vector CRUZ DE UNIVERSOS: `pow(7.5, 0.5)` flotante = `'sqrt` EXACTA (M17) sobre el RMS de [1,2,3,4]: 2.738613 por ambos caminos. GOLDEN vectores 101–105. 310 tests verdes.

**M19 (extensión post-plan, 2026-11-27):** raíz N-ésima EXACTA + INVERSA en `std.linalg` + fix P3-Mul. `x'nroot(n, F, modo)` — la GENERALIZACIÓN del umbral de M17 SIN empates de PARIDAD: N = x·10^(nF) exacto (precondición demostrada nF ≥ escala(x) → `E0203`; grado n ≥ 2 → `E9990`), r = ⌊N^(1/n)⌋ por búsqueda binaria con `checked_pow` (overflow = "demasiado grande" — correcto para la búsqueda y el umbral), y el umbral **2N ≥ rⁿ+(r+1)ⁿ** decide el redondeo SIN empates: rⁿ y (r+1)ⁿ son powers de enteros CONSECUTIVOS → paridad distinta → su suma es IMPAR, 2N es PAR → 2N = rⁿ+(r+1)ⁿ es IMPOSIBLE. Si (r+1)ⁿ (o la suma) desborda u128 entonces es > 2N seguro → piso. Unidad: exponentes MÚLTIPLOS de n → cocientes ([m⁶] n=3 → [m²], `E0402`); x posiblemente negativo → `E0602` (reutilizado — sin código nuevo). IR `Ins::NrootMode` (elementwise en matrices, espejo de SqrtMode) + helpers C `aba_powfits/aba_nroot/aba_nroot_round/aba_mat_nroot`. `std.linalg.inversa<C in 1..8>`: Gauss-Jordan sobre [A | I] con el pivote en `checked` (singular → `Err(E0601)`, NUNCA abort; desborde → `Err(E0501)`); identidad construida sobre copia (M16) puesta a cero elemento a elemento (M15). REGRESIÓN P3-Mul (descubierta por el cliente): en Mul/Div el literal es un COEFICIENTE adimensional — `2.0 · x[m] = 2·x` con unidad [m], NO [m²]; `adopt_flex` (P3) solo aplica a Add/Sub/comparaciones (el comentario del código YA lo documentaba y lo violaba). Cliente de aceptación: `examples/mecanica.aba` — el cruce de caminos: `por_inversa` (A⁻¹·f) == `por_solve` (gaussiana M16) == [0.800000; 1.400000]. GOLDEN vectores 106–110. 323 tests verdes.

**M20 (post-MVP, 2026-11-27):** AUTOVALORES de matrices SIMÉTRICAS por Jacobi CÍCLICO — `std.linalg.jacobi<C in 1..6>(A) -> Result<Matrix<C, C, Decimal<14, 8>>>` (primer hito post-MVP; bajo la regla permanente de commits+paquete+Drive). La diagonalización usa el inventario completo: bucles con cotas (M3/M11) sobre TODOS los pares p<q × 8 barridos fijos (cíclico — sin convergencia temprana ni presupuesto oculto), escritura en sitio (M15) sobre copia por valor (M16), rotación con la raíz EXACTA `'sqrt` (M17): t = signo(θ)/(|θ|+√(θ²+1)), c = 1/√(t²+1) — half_even a escala 8 en CADA paso (el error es decimal visible en el tipo, sin arrastre binario); el intervalo de th² exige `'abs` (el producto NO rastrea identidad — la limitación documentada en M17, aplicada dos veces); guard `if P[p, q] /= 0` salta pares ya diagonalizados (una matriz DIAGONAL pasa INTACTA — la rama con el divisor checked NUNCA se ejecuta con 0) y la división de riesgo va en `checked(...)?` (singular → Err(E0601), patrón solve/inversa). Coeficiente P3-Mul (M19) en `2.0·x`. Retorno: P = Jᵀ·A·J DIAGONALIZADA completa — la diagonal SON los autovalores y el fuera-de-diagonal residual ES la estimación de convergencia, VISIBLE (diseño: un `Matrix<C, 1>` no es inicializable desde A en el lenguaje — E0401 — y esa fricción produjo el mejor contrato). Orden de λ según el signo de θ (θ<0 → λ grande en p; θ>0 → en q). La TRAZA se preserva EXACTA (similitud ortogonal). Honestidad: exige A simétrica (el llamador); AUTOVECTORES (acumular J) → v0.5. Cliente de aceptación: `examples/eigen.aba`. GOLDEN vectores 111–115. 330 tests verdes.

**M21 (post-MVP, 2026-11-27):** AUTOVECTORES — acumulación de las rotaciones de Jacobi — `std.linalg.jacobi_eigen<C in 1..6>(A) -> Result<Matrix<C, C, Decimal<14, 8>>>`. V empieza como la IDENTIDAD, construida con el truco de `inversa` (M19: la copia de A hereda el tipo C×C genérico; los SetIndex de M15 la llevan a I), y cada rotación se POST-multiplica (V ← V·J: las columnas p y q se mezclan con (c, −s, s, c) — las FILAS/columnas de P se actualizan como en M20). Al final A = V·Λ·Vᵀ: las COLUMNAS de V son los AUTOVECTORES, alineados con la diagonal de `jacobi(A)` (ambas funciones recorren la MISMA secuencia determinista de rotaciones — el pareo es por posición). Ortonormalidad POR CONSTRUCCIÓN: cada J es ortogonal y el producto de ortogonales es ortogonal — el cliente la verifica EXACTA (‖col1‖²+‖col2‖² = 2.00000000): el redondeo half_even a escala 8 de cada paso arrastra ±ulp, NO deriva de base. El mismo guard honesto de M20: si P[p, q] = 0 NO hay rotación (una matriz diagonal retorna V = I — los autovectores canónicos) y el divisor vive en `checked(...)?`. Signo de θ determina qué columna lleva el λ grande (espejo del M20). Cliente de aceptación: `examples/eigen.aba` (vectores_2x2 = [0.85065081, −0.52573111; 0.52573111, 0.85065081] — el par clásico). GOLDEN vectores 116–120. 337 tests verdes.

**M22 (post-MVP, 2026-11-27):** PERCENTILES Y MODA — la estadística de orden de M17 se completa en `std.stat`: `ordena` (privada, selección espejo de mediana, C ≤ 64), `percentil<C : Dim in 1..64>(v, p)` — nearest-rank ⌈p·n/100⌉ con el CONTRATO EN EL TIPO (`type RangoPct = Decimal<2, 0> where 1 .. 99`: llamar con p fuera de [1, 99] es E0501 EN LA LLAMADA, span en el return del cliente — el tipo manda, sin clamps) y `moda<C : Dim in 1..64>(v)` — la racha más larga del ordenado (primera/última posición por escaneo j, asignaciones φ-mergeables sin contadores M15; en empates el PRIMER valor modal, el menor; el guard `if i > 1` era un bug latente que saltaba la racha de S[1] → eliminado). TRES lecciones de demostrabilidad: (1) min/max por identidad 'abs NO es demostrable por intervalos independientes (el propagador pierde la CORRELACIÓN entre sumando y |diferencia| — el intervalo del mínimo llegaba a −480 → E0403 en el subíndice); (2) el intervalo de 'div ERA MODE-BLIND ([⌊lo⌋, ⌈hi⌉] de TODOS los modos — sound pero no prueba techos: ⌈0.01⌉ = 1 caía a ⌊0.01⌋ = 0): **el checker ahora es MODE-AWARE** (espejo de 'sqrt M17 — la imagen del modo sobre cada combo, exacta y sound por monotonía) y el techo queda demostrado puro ([⌈1/100⌉, ⌈6336/100⌉] = [1, 64] con pc = p·n ∈ [1, 6336]); (3) el alcance lineal v0.1 limita las dims a 64 (E0402 con C ≤ 65). Bonus del hito: el runtime promueve el entero a Decimal<0, 0> en TODA aritmética y comparación mixta Int↔Dec (el unificador del checker ya aceptaba la mezcla — el runtime la ejecuta). Cliente de aceptación: `examples/estadistica.aba` (p25 → 2.000000 ⌈1.25⌉=2; p50 → 2.000000 ⌈2.5⌉=3; p99 → 4.000000 ⌈4.95⌉=5; p1 → 1.000000 ⌈0.05⌉=1 — el caso que hundía el modo ciego; moda → 2.000000; todos-distintos → 5.000000 el menor; singular → 42.000000). GOLDEN vectores 121–127. 349 tests verdes.

**M23 (post-MVP, 2026-11-27):** DOMINANCIA DIAGONAL DEMOSTRADA — la división SIN checked — `std.linalg.barrido_gs<C : Dim in 1..8>(diag, fuera, b, x) -> Matrix<C, 1, Decimal<14, 6>>`: UN barrido de Gauss-Seidel EN SITIO sobre la PARTICIÓN D + F del sistema, con los where-tipos de la ROM `DiagDomo = Decimal<12, 4> where 10.0000 .. 100.0000` (d ≥ 10 > 0) y `FueraDomo = Decimal<12, 4> where -1.0000 .. 1.0000` (|f| ≤ 1): C ≤ 8 ⇒ Σ_j |f_ij| ≤ 8 < 10 ≤ d_i — la dominancia estricta queda DEMOSTRADA POR INTERVALOS (la hipótesis del teorema de convergencia de Gauss-Seidel para dominantes estrictas; factor ≤ 0.7 por pasada). El divisor `diag[i, 1]` CONSERVA la cota a través del acceso al elemento (inferido [10.0000 .. 100.0000] — verificado en el hito con ventana E0501) y el 'div es PLANO: sin Result, sin rescate — el contraste es quirúrgico (el MISMO 'div con divisor plano es E0601: la única diferencia entre verificar y fallar es el TIPO). El barrido CONTRAE el intervalo de x — (b_max + 8·|x|)/10 < |x| declarado (10 > 8): el tipo del retorno ES el punto fijo y la pasada no puede divergir. Hallazgo de gramática: los límites de bucle exigen genéricos Dim (E0402 con un escalar where-typed) — un driver k-sweeps es imposible y el DESPLIEGUE explícito de barridos es el patrón honesto para la evolución de datos entre pasadas (cada pasada, intervalo demostrable en una vuelta; espejo de los 8 barridos literales de jacobi M20). Cliente de aceptación: `examples/iterativo.aba` (barrido_1 → [0.333333; 0.495833; 0.600854] exacto a mano; barrido_3 → [0.330201; 0.488362; 0.600860] — convergencia visible; borde C = 8 con Σ|f| = 8 < 10 por un dígito: x_i = 0.1·0.9^(i−1)). GOLDEN vectores 128–132. 357 tests verdes.

**M24 (post-MVP, 2026-11-27):** RNG DETERMINISTA EXACTO + 'mod DE FORMA EXACTA — `std.random` (nuevo módulo ROM): LCG clásico ANSI C x' = (1103515245·x + 12345) mod 2^31 con las pruebas EN EL TIPO: período completo 2^31 por Hull-Dobell (c = 12345 impar coprimo con 2^31; a − 1 divisible por 4); sin punto fijo degenerado (x = 0 → c ≠ 0 — Park-Miller sí absorbería); el producto alcanza 2.37×10^18, DEMOSTRADO por Decimal<19, 0>; `semilla` normaliza cualquier entero al dominio (Ada mod ≥ 0 incluso con x < 0, M13). EL CHECKER GANA LA FORMA EXACTA DE 'MOD (espejo del MODE-AWARE de M22): el intervalo de x 'mod(k) era [0, hi_m] — sound pero flojo por 1 ulp; ahora es [0, hi_m − 1] porque |r| < |m| es ESTRICTO: dado (x 'mod(6) + 1 ∈ [1, 6]), moneda (∈ [0, 1]) y azar_pct (∈ [0, 99]) quedan con rangos where DEMOSTRADOS sin clamps. Lección del where honesto: el contrato del retorno es el RANGO PROBADO, no el aspiracional (uniformo01 → `where 0.0 .. 0.99999999`, no [0, 1): 1.0 no es representable en Decimal<8, 8> — 8 dígitos totales, 8 decimales — y un contrato flojo rompe la asignación en el cliente con E0501 del intervalo del CONTRATO, no del valor). Limitación documentada: los where-tipos de la ROM no se usan en firmas de cliente (E9990) — el cliente declara los suyos, comparación ESTRUCTURAL (patrón Tasa de stdcliente). Honestidad sobre la calidad, no escondida: los bits bajos del LCG clásico alternan paridad en estados consecutivos (el oráculo lo MUESTRA: monedas = 0,1,0,1,0,1,0,1) y el sesgo de módulo es ≤ 1 parte en ~358 millones para k = 6. Cadena del oráculo (python, x0 = 1): 1103527590 → 377401575 → 662824084 → 1147902781 → 2035015474 — bit a bit con el intérprete y con el C emitido. Cliente de aceptación: `examples/aleatorio.aba` (cadena5, dados_5, monedas_8, conteo_caras = 4, media_uniformes = 0.48719818 — half_even del empate 5 —, porcentaje = 84, siembra = 20261127). GOLDEN vectores 133–137. 369 tests verdes.

**M25 (post-MVP, 2026-11-27):** IDENTIDAD DE EXPRESIONES — el intervalo rastrea al MISMO identificador (la limitación documentada desde M17 se cierra): `x − x = 0` EXACTO (el intervalo se contrae al punto), `x·x = x²` con la IMAGEN de t ↦ t² sobre [lo, hi] — [lo², hi²] (lo ≥ 0), [hi², lo²] (hi ≤ 0) o [0, max(|lo|,|hi|)²] (straddle; el producto de fronteras de num_mul incluía el combo cruzado lo·hi, que "parecía" negativo), `v ∘ v` cuadrado elemento a elemento ≥ 0 (Hadamard) y `dot(v, v) = Σv² ≥ 0` (la reducción de un cuadrado conserva lo ≥ 0 — el conteo escala positivo). SHALLOW y sound: mismo nombre = misma variable en el ámbito; NO se intenta igualdad estructural profunda — la identidad NO se presume para identificadores distintos (el contraste de soundness es exacto: dot(v, v) cabe en un contrato `where 0.0 ..`, dot(v, w) es E0501; ídem x·y y x − y). PAYOFF REAL en la ROM: los CINCO workarounds 'abs sobre cuadrados quedan JUBILADOS — jacobi/jacobi_eigen (`(th·th)'abs` y `(t·t)'abs`, ×2 cada uno) y `raiz_media` (`dot(v, v)'abs`, M17) — sin mover un bit de los GOLDEN (la suite M17/M20/M21 sigue verde: el 'abs sobre un cuadrado era numéricamente un no-op, solo era demostrativo). Cliente de aceptación: `examples/analisis.aba` += `energia_no_negativa` (dot(v, v) en un contrato `where 0.0 .. 4000000000000.0` — E0501 antes de M25; [3; −4; 1; 2] → 30.000000000000). GOLDEN vectores 138–142. 378 tests verdes.

**M26 (post-MVP, 2026-11-27):** FORMATEADOR CANÓNICO — el mismo lenguaje, una sola forma — `--fmt <archivo>` (primer hito de TOOLING): parsea y re-emite el AST en forma canónica (module/imports/units/types/consts/functions; una sentencia por línea con indentación de 4; espacios ` op `; paréntesis RE-DERIVADOS por precedencia — el AST no los guarda y el emisor reporta el nivel real de cada subexpresión para envolver exactamente los que la gramática exige: el formateador NO puede cambiar el significado). El INVARIANTE, probado sobre el corpus COMPLETO (15 ejemplos + 5 módulos ROM): `parse(fmt(parse(x))) == parse(x)` (igualdad estructural sin spans — utilidad strip_spans en lang/fmt.rs) y `fmt(fmt(x)) == fmt(x)` (idempotencia). Decisiones canónicas: imports siempre con wildcard (el parser normaliza `import X;` y `import X.*;` al MISMO AST); unidades con orden de términos PRESERVADO (el signo del exponente decide `*` vs `/`); dims con signo explícito (`C - 1` — el Display de DimExpr no hace round-trip con constantes negativas); genéricos con la cota de género OBLIGATORIA (`N : Dim` — la gramática no acepta el nombre desnuo, bound None reparsea idéntico); flotantes con punto garantizado (`2.0f64`). Los COMENTARIOS no viven en el AST — la forma canónica es el AST (limitación honesta: preservación vía trivia del lexer queda v0.5). Verificación y runtime PRESERVADOS: los formateados verifican (incl. el par cliente/statslib como hermanos formateados en el mismo directorio) y computan bit a bit. Cliente: el corpus entero. GOLDEN vectores 143–147. 384 tests verdes.

**M27 (post-MVP, 2026-11-27):** BASE DE LSP — el producto del checker, expuesto — `abada_checker lsp` habla JSON-RPC 2.0 sobre stdio con framing `Content-Length`, SIN dependencias (parser y emisor JSON propios, ~200 líneas, como `--diag=json`). El servidor NO dice nada nuevo: (1) `textDocument/publishDiagnostics` publica los diagnósticos E0xxx con el span del lexer convertido a rango LSP (1-based chars → 0-based; el fin del rango es el FIN DE LÍNEA del span — el checker conoce posición pero no longitud de token); el módulo PRINCIPAL se verifica EN MEMORIA (lo que ve el editor, no lo que dice el disco) vía `link::clausura_de` — nuevo puerto de app/link.rs: clausura de imports para un módulo ya parseado, hermanos desde el directorio del URI en disco — y `std.*` desde la ROM; (2) `textDocument/formatting` devuelve la forma canónica de M26 (`fmt_module`) como TextEdit de documento completo (buffer roto → null: sin texto canónico que ofrezca); (3) `textDocument/documentSymbol` enumera las funciones con su span (units/types/consts no tienen span en el AST — v0.5 con trivia). Sincronización FULL (textDocumentSync: 1): cada didChange trae el buffer completo y RE-PUBLICA (el vacío limpia). El servidor no tiene errores propios — si un diagnóstico está mal, está mal el checker (y eso lo cubre el resto de la suite). E2E: los tests hablan al binario real por stdio como lo haría un editor. GOLDEN vectores 148–152. 394 tests verdes.

**M28 (post-MVP, 2026-11-28):** HOVER + COMPLETIONS — el editor ya no solo VE el producto, lo EXPLICA — `textDocument/hover` responde con lo que el checker YA SABE en el punto del cursor: la firma completa de una función (local o de dependencia/ROM, con genéricos, unidades y export resueltos — `export function mediana<C : Dim in 1..64>(v : Matrix<C, 1, Decimal<12, 6>>) -> Decimal<13, 6>` + origen), el tipo de un parámetro, un alias de tipo, una unidad, una constante, y lo más valioso: la firma INFERIDA de un `let` sin anotación (dígitos, escala, unidades e intervalo demostrado — el mismo conocimiento que E0501 muestra en sus notas, aquí SIN esperar al error: `let y = x + x` con x : Decimal<8, 3>[kg] en [0..500] → `Decimal<9, 3>[kg] — intervalo [0.000 .. 1000.000]`; `'round(3)` ESTRECHA el presupuesto: Decimal<7, 3>). La re-inferencia usa el MISMO FnCtx del checker (bindings en orden hasta la línea del cursor; solo sentencias de nivel superior — v1; los errores de binding ya los reporta el checker y aquí se ignoran). Keywords de la gramática con ayuda estática; fuera de todo símbolo → null; buffer roto → null (los diagnósticos ya dijeron por qué). `textDocument/completion` devuelve el module-scope del entorno (funciones kind 3 — INCLUIDAS las de la ROM inyectada, tipos 22, constantes 21, unidades 11) más keywords (14) y las envolturas de rango checked/saturate/assume. Resolución del token: el LEXER (Tok::Ident/Kw con span 1-based → 0-based LSP; `Tok::display()` viene en markdown con backticks — el hit-test usa el lexema pelado). HALLAZGO documentado: los consts con anotación requieren tipo NOMBRADO (`const N : Peso` sí; `const N : Decimal<4, 2>` es E0900) — el alias cubre el caso genérico. GOLDEN vectores 153–157. 402 tests verdes.

**M29 (post-MVP, 2026-11-29):** DEFINICIÓN + RESALTADO + RE-PUBLICACIÓN — la línea del editor del marquee queda completa — `textDocument/definition` → Location o null con el orden de resolución del NOMBBRE que YA usa el checker: binding local (param/let/var de la función que encierra) → función local → función de un HERMANO (salta al archivo en disco — el dep ya viene parseado con su path en la clausura de link::clausura_de: el Location apunta al URI file:// del importado) → decl de type/unit/const (el token Ident que sigue a Kw(Type|Unit|Const) en la misma línea del escaneo de tokens) → null (la ROM no tiene archivo: `std.*` vive embebido — la única "definición" alcanzable es la firma que el hover muestra). Los spans de las declaraciones apuntan al KEYWORD — el rango devuelto es el del TOKEN del nombre (primer Ident en o después de la línea de la decl). `textDocument/documentHighlight` → TODAS las ocurrencias del identificador bajo el cursor, kind 1 (Text): resaltado LÉXICO y honesto — el checker no construye un mapa de referencias (v0.5 con scopes reales); sobre un keyword → []. `workspace/didChangeWatchedFiles` → re-publica los diagnósticos de TODO lo abierto: la clausura se re-descubre desde el DISCO en cada pase, así que un hermano que cambia rompe (o arregla) el buffer abierto aunque el editor no lo haya tocado. GOLDEN vectores 158–162. 411 tests verdes.

**M30 (post-MVP, 2026-11-30):** I/O DE DATOS ESTRUCTURADA — la primera puerta de datos del lenguaje — `leer_csv<D, F>("ruta", R, C) -> Matrix<R, C, Decimal<D, F>>` (builtin en los TRES niveles, como sum/dot: infer por nombre → `Ins::LeerCsv` con ruta/dims/digits/scale como PAYLOAD → intérprete y backend C con el MISMO parser exacto — decisión documentada del MVP: testing diferencial). Reglas: (1) la ruta y las dims son CONSTANTES de compilación (solo literales — el IR las lleva en la instrucción; E9990 si no); (2) los genéricos `<D, F>` declaran el ELEMENTO (E0101 si imposible); (3) el parser de celdas es EXACTO — `[+|-] dígitos [. dígitos]`, SIN exponente: el dato externo jamás viaja en flotante; la mantisa se alinea a la escala declarada y el presupuesto es de dígitos TOTALES (|mantisa| ≤ 10^D − 1 — hallazgo de la propia batería: Decimal<8,3> admite 99999.999, no 9999.999); (4) el INTERVALO del resultado es el presupuesto COMPLETO del elemento — los datos externos NO son confiables: una anotación con `where` estrecho difiere de la inferencia → E0205 (R10: lo que el compilador sabe no se reescribe — los datos cargados no pueden fingir un contrato); el usuario canaliza con checked/saturate/assume. (5) En runtime el archivo que no cuadra (ausente, dims distintas, celda no decimal, escala o presupuesto excedido) es **E0802 — datos externos incompatibles** (nuevo código, Apéndice B), con contraejemplo en el mensaje ("el archivo tiene 3 filas, se declararon 4"). El C emitido escribe por el buffer (`aba_i128 *d`) — la prueba diferencial M11 compila el C con gcc y CAZÓ la violación de const del primer intento (aba_mat.d es `const`). Cliente: `examples/cargador.aba` + `examples/datos.csv` — 8 celdas de a centavos → `sum` → **34.875 exacto**. GOLDEN vectores 163–167. 423 tests verdes.

**M31 (post-MVP, 2026-11-30):** GESTOR DE PAQUETES (O-6) — el ecosistema de módulos sale del directorio — paquetes de módulos `.aba` con CERO dependencias: `abada.pkg` (manifiesto: pkg/version/entry?/deps con name+version+path), `vendor/` (caché local: un `<nombre>.aba` por dep) y `abada.lock` (resolución FIRMADA por contenido — huella FNV-1a 64 por dep, entradas ordenadas por BTreeMap: la misma entrada produce los MISMOS bytes SIEMPRE). Comandos: `abada_checker pkg init|install|verify <dir>` — install vendoriza (parsea la dep, EXIGE que declare el `module` de su nombre y copia al vendor); verify re-computa los hashes (PKG-E0200 con AMBAS huellas si el vendido fue manipulado) y, si el manifiesto declara `entry`, verifica el PROYECTO completo con el checker (PKG-E0300). La INTEGRACIÓN con el lenguaje está en link.rs (M6): cuando un import no encuentra hermano directo, se busca `<ancestro>/vendor/<nombre>.aba` caminando hacia arriba (máx 4) — los vendidos participan de la clausura como cualquier módulo, los imports del vendido resuelven desde SU directorio (auto-contenido) y el LSP hereda la resolución. Errores del gestor con prefijo estable (RFC-0003 v0.4.23): PKG-E0100/E0101/E0102/E0103/E0200/E0201/E0300. Cliente de aceptación: paquete demo con dep helper — el main SIN hermano verifica (la única resolución posible es vendor/) y `--exec` produce **5.00 exacto** (duplica honesto: x + x infiere Decimal<5, 2> — el propio --exec, que verifica deps standalone, obligó a la honestidad del vendido). GOLDEN vectores 168–172. 432 tests verdes.

**M32 (post-MVP, 2026-11-30):** SIMSTAT SOBRE STD.RANDOM — la deuda documentada desde M24 se paga — el anfitrión de estadística de simulación ya no finge azar: Monte Carlo REAL consumiendo la ROM `std.random` (LCG clásico ANSI C, semilla FIJA 1 — la reproducibilidad ES la honestidad de la simulación; misma semilla → mismos oráculos BIT A BIT). Tres funciones nuevas en `examples/simstat.aba` (las 7 originales del corpus M4/M17/M18 intactas, oráculos incluidos): `uniformes16` (x1..x16 de la MISMA secuencia documentada de aleatorio.aba, mantisa mod 10^8 a escala 8 — el primer uniforme documenta la continuidad: x1 = 1103527590 → 0.03527590), `media_uniformes16` (el pipeline del archivo entero: Exact → approx → estadística f64 con suma en orden de datos — oráculo del anfitrión: 0.5528004550000001, el show del IR imprime el f64 COMPLETO) y `estima_pi` (16 puntos x² + y² < 1 en EXACTO, conteo en var Exacta, 4·13/16 = **3.25** exacto — la estimación es GRUESA con 16 puntos; el oráculo es sobre la DETERMINISTICIDAD del experimento, no su calidad). HALLAZGOS DEL CAMINO: (1) el check de corpus en los tests m4/m5 era de MÓDULO DESNUDO — migrado a check de PROYECTO (clausura como el CLI: discover + project_env + check_project); el --exec que verifica deps standalone ya obligaba a esto; (2) gcc CAZÓ un bug real del backend C jamás ejercitado: llamadas a funciones SIN parámetros emitían `fn(, b0)` (el buffer se concatenaba con join incondicional) — fix: el buffer va como ÚLTIMO argumento, patrón del brazo ResMat. GOLDEN vectores 173–177. 439 tests verdes.

**M33 (post-MVP, 2026-11-30):** REFACTOR ARQUITECTÓNICO — workspace de 7 crates (abada-domain · abada-lang · abada-syntax · abada-app · abada-ir · abada-tools · facade abada_checker) con dependencias unidireccionales hoja→raíz y el facade re-exportando los nombres históricos (la API pública y los 33 archivos de tests NO cambian). SIN CAMBIOS SEMÁNTICOS: la aceptación del hito es que la suite completa queda intacta (439/439 con --workspace: 391 de m0…m32 + 48 unittests inline que ahora viven en cada crate; 0 warnings; humo 16/16). El refactor EXHIBIÓ y corrigió tres fugas de capa que el monocrate escondía: (1) RMode (modos de redondeo §3.5) vivía en ir/kernel y lo usaba el DOMINIO → abada_domain::rmode (el IR re-exporta); (2) fmt_val vivía en app/infer y la usaba el LEXER → abada_domain::decimal (infer re-exporta); (3) parse_module vivía en el mod.rs de syntax → ahora es el punto de entrada documentado del crate. Documentación profesional nueva: README raíz, docs/ARQUITECTURA.md (principios, grafo de crates, pipeline, decisiones, testing, fronteras v0.5) y docs/ABACO-VS-LEAN.md (comparación honesta con el asistente de demostración).

**M34 (post-MVP, 2026-11-30):** PROPERTY / ENSURES — el destilado de Lean. `property N(params) : UNA comparación;` nombra la proposición y el SOLVER de intervalos es la táctica: descarga AUTOMÁTICA, decidible y con contraejemplo, sin sesión interactiva ni tácticas. Descarga en la FIRMA (intervalos declarados: nota DEMOSTRADA u obligación visible en el manifiesto) y en CADA CALL SITE (intervalos reales de los argumentos, instancia POSICIONAL — los args de la cláusula viven en el espacio del callee). Violar en un call site es E0209 con contraejemplo exacto y span de la llamada. El contrato es autocontenido en FnInfo y CRUZA MÓDULOS con inject_external. Familia nueva E0206…E0210. Corpus: examples/contratos.aba (nómina con no_negativo demostrada en firma + presupuesto_cubre relacional descargada por call sites) con oráculo exacto nomina = 103000.00. Suite: 452/452 --workspace (m34 añade 13), 0 warnings, humo 17/17.

**M35 (post-MVP, 2026-11-30):** ABACO AUDIT — la superficie de confianza (el destilado de `#print axioms`). `--audit <fuente>` consulta TODO lo que el manifiesto registra y da veredicto: huella FNV-1a 64 de kernel.rs/backend_c.rs EMBEBIDA en el binario (include_str! — el binario porta la huella de lo que compiló), veredicto del check, contratos ensures (descargadas en firma vs obligaciones de call site), obligaciones assume por nombre y línea, estrategias 'round/'div/checked/saturate/auto-descargado, externals (leer_csv del AST completo · rom std.* · pkg verify REAL del vendor) y rng determinista. Veredictos: CONFIANZA COMPLETA / OBLIGACIONES DECLARADAS / FALLA DE VERIFICACIÓN; `--prove` intenta la descarga antes de reportar (el veredicto VOLTEA). WATERMARK: pkg install verifica cada dep CON SU CLAUSURA y firma sus obligaciones assume en abada.lock ({module, count, digest FNV-1a 64, first}) — pkg verify las reporta: la honestidad viaja en la cadena de suministro. Herramienta pura: SIN cambios de gramática ni códigos E nuevos. Suite: 464/464 --workspace (m35 añade 12), 0 warnings, humo 18/18.

**M36 (post-MVP, 2026-11-30):** STD.PHYSICS — la lección mathlib para el físico: la sexta ROM `std.physics` con las constantes DEFINIDORAS del SI (2019) EXACTAS por definición como Decimal (c = 299792458; e = 1.602176634e-19; k_B = 1.380649e-23; N_A = 6.02214076e23) y h en yJ·s (su escala 42 en J·s excede el presupuesto Decimal<38> — se ESCALA y se documenta, no se finge), constantes medidas CODATA con incertidumbre REPORTADA como cifra declarada (G = 6.67430(15)e-11 → nominal + incert por funciones separadas), y propagación GUM por raíz de suma de cuadrados EXACTA con 'sqrt (combinar2/3/4; oráculo Pitágoras: combinar2(3,4) = 5.000000). Filosofía del stdlib preservada: TODO dimensionless — la composición dimensional es local. La frontera del presupuesto es DIAGNÓSTICO: N_A·e exige 24+28 = 52 dígitos > 38 → E0102 con ayuda (la mantisa real de 34 cabría; el tipo no miente). Oráculos del corpus fisica.aba: E = m·c² con m = 1 kg → 89875517873681764 [J] exacto y LINEAL (E(2) = 179751035747363528), verificación cruzada ROM↔constante local (c_coincide = true), sqrt(2.42) = 1.555635. Suite: 473/473 --workspace (m36 añade 9), 0 warnings, humo 19/19.

**M37 (post-MVP, 2026-11-30):** STD.ERRPROP — propagación GUM por el MODELO DE MEDICIÓN (la parte 2 de la lección mathlib): la séptima ROM porta las recetas de sensibilidad cᵢ = ∂f/∂xᵢ de los modelos comunes (GUM §5.1.2, evaluadas en el punto medido) con las contribuciones cᵢ·uᵢ combinadas en cuadratura EXACTA con 'sqrt: combinar_c2/c3 (el modelo general), por_k (y = k·x → u_y = |k|·u_x), rel2 (y = x1·x2 y x1/x2 → las relativas en cuadratura) y potencia (y = x^n → u_y/y = |n|·u_x/x). Filosofía del stdlib preservada: TODO dimensionless con composición local; el modelo y = m/V del llamador usa checked'div (R3) y la propiedad M34 no_negativa. Oráculos del workbench densidad.aba: ρ = 200.0000[g]/50.0000[cm3] = 4.0000 EXACTO, c_m = 0.02000, c_V = 0.08000 exactas, u_ρ = √(9e-6+16e-6) = 0.005 EXACTO → la medición se reporta ρ = 4.0000 ± 0.0050 g/cm³; el checker cazaría la unidad errónea del corpus (g/cm³² → E0301) durante su redacción. Pitágoras del RSS: contribuciones 3 y 4 → 5.0000000000; tres unitarias → √3 = 1.7320508076. El divisor paramétrico sin checked es E0601 (el modelo honesto lo convierte en Result). Suite: 483/483 --workspace (m37 añade 10), 0 warnings, humo 20/20.

**M38 (post-MVP, 2026-12-01):** STD.FIT — el AJUSTE POR MÍNIMOS CUADRADOS EXACTO (la tercera pieza de la lección mathlib): la octava ROM porta la recta de calibración y = m·x + b sobre las SUMAS SUFICIENTES — pendiente e intercepto con la MISMA firma (n, Sx, Sy, Sxx, Sxy) y den = n·Sxx − Sx² = n·Σ(xᵢ−x̄)²; s por la IDENTIDAD de las sumas (SSE = Syy_c − Sxy_c²/Sxx_c, el camino SIN residuales encadenados: ninguna cadena de valores anchos se eleva al cuadrado); u_m = s/√Σ(xᵢ−x̄)² y u_b = s·√(1/n + x̄²/scat) por errprop. Dos lecciones semánticas que la ROM documenta: el veneno E0601 exige checked INMEDIATO tras la división (M16) — donde la raíz sigue a la división, el patrón es checked(div)? y abs/sqrt sobre el desenvuelto — y el destino de checked es el tipo de RETORNO de la función (el s_t es el interior del Result) → la familia vive en escala 4 uniforme. Los where documentan el dominio del instrumento (n ≥ 2 por el df, sumas de cuadrados ≥ 0) y los llamados NO heredan cuerpos (el intervalo del llamado es el rango del tipo declarado) → el workbench mirror-ea los wheres. Oráculos del workbench calibracion.aba (sonda 25/55/65/95 °C con datos diseñados): m = 4000/10000 = 0.4000, b = 1000000/10000 = 100.0000, s = √(50/2) = 5.0000, u_m = 5/50 = 0.1000, u_b = 5·√1.69 = 6.5000 (√1.69 = 1.3 EXACTO), R(25 °C) = 110.00000 Ω con unidades adosadas y verificadas ([ohmpc]·[celsius] = [omega]); el ajuste RECUPERA la física (R₀ = 100 Ω, 0.4 Ω/°C); el ajuste degenerado (todas las x iguales) es Err(E0601), nunca un número inventado. Suite: 496/496 --workspace (m38 añade 13), 0 warnings, humo 21/21.

**M39 (post-MVP, 2026-12-01):** STD.ODE — integración RK4 con paso EXACTO (la cuarta pieza de la lección mathlib): la novena ROM porta Runge-Kutta clásico de 4 etapas sobre Decimal con CUATRO redondeos declarados por paso — el medio paso de cada etapa ('div(2, 12), R3), la compresión de la combinación Σk a la escala de trabajo ('round(12)), el cociente ('div(6, 12)) y el dominio del estado (checked final: Err(E0501) honesto). Modelos canónicos porque el lenguaje v0.5 no tiene funciones como valores: decaimiento y' = −k·y (RK4 integra el polinomio de Taylor grado 4 SIN error: y₁ = y₀·P(z) con P(0.024) = 0.976285709824 exacto a 12 decimales), enfriamiento de Newton (el corrimiento preserva la identidad), proyectil (CINEMÁTICA EXACTA: y(0.5) = 98.775, v(0.5) = −4.9, y(1.0) = 95.100 tras dos pasos — RK4 integra polinomios de grado ≤ 4 sin error) y oscilador armónico (RK4 NO es exacto para cos: el error de truncación del método se DOCUMENTA contra la referencia, Δ ≈ 8.9e-8). Dos reglas que los negativos DEMUESTRAN: sin checked final la cascada es E0501 (los intervalos conservadores crecen ~3× el rango — el teorema del crecimiento, y es lo que checked convierte en canal Err) y el D de un producto es D_a + D_b conservador i128 sin razonar intervalos — con Estado Decimal<26, 12> la cascada profunda es E0102 (40 > 38); la ROM vive en Decimal<20, 12> (el where ±10⁷ son exactamente 20 dígitos) y cabe (D máx = 35). El lazo de evolución usa `for i in 1..C` con genérico acotado (while es E9990: su conteo no es demostrable) y `?` en asignación propaga el Err de dominio. Suite: 508/508 --workspace (m39 añade 12), 0 warnings, humo 22/22.

**M40 (post-MVP, 2026-12-01):** LA FRONTERA ÚNICA Exact↔Approx (§4 del destilado de Lean): el físico NECESITA transcendentes y la honestidad exige que el cruce sea explícito y único — dos puertas y una regla, ya portadas desde M14 y ahora FORMALIZADAS y probadas end-to-end: approx(e) cruza Exact → Approx64 con la unidad INTACTA; exact_checked<P, F>(e) vuelve con UN redondeo half_even y contrato Result — NaN/∞ o desborde es Err(E0702), nunca un número inventado; la mezcla implícita de universos es E0701 con la ayuda apuntando a las dos puertas. Los oráculos son deterministas por IEEE-754: π = atan2(±0, −1) → 3.14159265359; sin(π/6) = 0.49999999999999994 → 0.500000000 (la transcendencia redondeada a la verdad exacta); el péndulo T = 2π√(L/g) con L = 1 m y g = 9.8 m/s² → 2.007089923 [s] con unidades VERIFICADAS a través del puente ([m]/[m/s²] = [s²] → √ corta la unidad); hypot(3,4) = 5 y ln(4)/ln(2) = 2 (identidades EXACTAS en f64); sqrt(9.000000[m²]) = 3.000000[m]. La prueba diferencial corre el C EMITIDO (gcc, −lm) y compara la mantisa contra el intérprete BIT A BIT para las 8 funciones del puente — el espejo aba_exact_checked es aritmética pura y las transcendentes son la MISMA libm del sistema en ambos backends. Suite: 521/521 --workspace (m40 añade 13), 0 warnings, humo 23/23.

**M41 (post-MVP, 2026-12-01):** MENSAJES-SUGERENCIA (§5 del destilado de Lean — el marquee): cada E0xxx sugiere la corrección. El registro canónico DiagCode::sugerencia() en abada-domain porta una sugerencia CONCRETA por código (E0501 → checked/saturate/assume, E0601 → checked'div, E0701 → approx/exact_checked, E0102 → 'round o el D_a + D_b de los productos, E0402 → la cota Dim in 1..K, E0403 → base 1, E0204 → el orden normativo checked-después-de-'round…), el render la usa como RESPALDO cuando el sitio emisor no aportó .help — la específica MANDA, la canónica entra SIEMPRE (también en --diag=json, sin null) — y una sola mecánica cubre los ~220 sitios de diagnóstico sin tocarlos. El corpus negativo de m41.rs dispara 21 familias por CLI y afirma código + línea ayuda: (con la sugerencia concreta en los marquee); el registro es exhaustivo por construcción (match completo, probado por unidad). El corpus de M41 es el NEGATIVO: no hay workbench nuevo (humo se mantiene 23/23). Suite: 546/546 --workspace (m41 añade 25: 23 CLI + 2 de registro), 0 warnings.

**M42 (v0.6.0, 2026-12-01):** EL DEMO MAESTRO — las seis lecciones del destilado de Lean para el físico en UN solo programa (examples/fisico.aba, 24º cliente): §1 property/ensures en la firma (masa_no_negativa descargada por el solver de intervalos), §3a E = m·c² = 89875517873681764 J exacto con la constante definidora del SI (adosada por composición local — la ROM porta la cifra dimensionless), §3b ρ = 4.0000 ± 0.0050 g/cm³ por errprop (GUM §5.1.2 con cᵢ evaluadas y cuadratura exacta), §3c la recta de calibración 0.4000/100.0000/5.0000/0.1000/6.5000 sobre las sumas suficientes, §3d RK4 con paso exacto (97.628570982400 en 1 paso · 90.846401631470 en 4 por el lazo demostrable), §4 el péndulo T = 2.007089923 [s] con las unidades cruzando la única frontera Exact↔Approx, y §5 el error que SIEMPRE llega con su corrección — demostrado en vivo: la ayuda específica del sitio MANDA sobre la canónica del registro. Las 6 robos de la pregunta fundacional: ENTREGADAS. Suite: 555/555 --workspace (m42 añade 9), 0 warnings, humo 24/24.

**M43 (v0.6.1, 2026-12-01):** INTERVALOS DE PRIMERA CLASE — `a..b` es un
VALOR del universo Exact. Kernels compartidos checker/interp/C
(abada-domain::interval: iv_add/iv_sub/iv_mul/iv_neg/iv_div_out/iv_width/
iv_contains_point/iv_subset — una sola semántica hacia afuera). Sintaxis:
construcción `a..b` (liga entre cmp y suma), `in` como comparación
(membresía de punto y contención de rangos), atributos 'lo/'hi/'width,
división con escala explícita `r1'div(r2, F)` (E0805 si falta), retorno
`-> intervalo` con ABI C `aba_iv`. Familia negativa nueva: E0803 (lo > hi,
estático con literales y runtime con valores), E0804 (el denominador
contiene al cero, estático), E0805 (división sin escala), E0301 (los
intervalos M43 son adimensionales). Suite: 570/570 --workspace (m43 añade
15), 0 warnings, humo 25/25.

**M44 (v0.6.2, 2026-12-01):** SALIDA DE TEXTO — `print(e1, e2, …);` es una
SENTENCIA de efecto (sin dst): concatena los renders canónicos de sus
argumentos y cierra con `\n`. El texto no puede mentir: todo render es
EXACTO y COMPARTIDO con el cálculo (kernel::fmt_dec / Val::show en el
intérprete; aba_print_dec/mat/res/iv en el C emitido — espejo probado con
gcc, m44 §D). Los separadores son explícitos (cadenas). Los flotantes
Approx NO tienen render canónico → E9990 (misma familia honesta que
while/case); los argumentos se verifican COMPLETOS (un 5..2 dentro del
print sigue siendo E0803 estático). El formatter RE-ESCAPA cadenas
(escape_str, espejo del lexer) y fmt∘fmt es idempotente. La prueba
diferencial destapó y corrigió un bug latente M43: los brazos Iv del C
emitido DECLARABAN sus temporales (colisión con la decl preliminar) —
asignación pura ahora. Suite: 584/584 --workspace (m44 añade 14), 0
warnings, humo 26/26.

**Criterio de éxito de M0:** el solver tipa el ejemplo del RFC-0001 con sus cuatro álgebras y produce diagnósticos de calidad — si eso funciona, el resto del pipeline es trabajo conocido.

---

## Apéndice A: Ejemplo Corregido de RFC-0001 §3

```text
// 1. Declaración de Sistema de Unidades (Físicas y Financieras)
unit m;
unit s;
unit kg;
unit N = kg * m / s^2;
unit USD;
unit EUR;

// 2. Definición de Tipos Exactos y Acotados
type Masa        = Decimal<8, 3>[kg]      where 0.001 .. 10000.000;
type Aceleracion = Decimal<6, 3>[m / s^2] where -100.000 .. 100.000;
type Fuerza      = Decimal<12, 4>[N];
type PrecioUSD   = Decimal<10, 2>[USD]    where 0.00 .. 1000000.00;
type Impuesto    = Decimal<3, 2>          where 0.00 .. 1.00;

// 3. Función Matricial (corregida: redondeo explícito exigido por §3.7.3)
fn calcular_dinamica<N_PARTICULAS: usize>(
    masas: Matrix<N_PARTICULAS, 1, Masa>,
    acel:  Matrix<1, 3, Aceleracion>
) -> Matrix<N_PARTICULAS, 3, Fuerza> {
    // (N x 1) * (1 x 3) -> (N x 3)
    // Unidades: [kg] * [m/s^2] -> [N]                  (§5.1)
    // Inferido exacto: Decimal<14,6>[N], intervalo [-1_000_000.000000 .. 1_000_000.000000]
    // Fuerza = Decimal<12,4>: exige redondeo de escala 6 -> 4 (§3.7.3);
    // el intervalo cabe en el rango de Fuerza (§3.7.4), no se requiere saturate.
    return round_half_even<4>(masas * acel);
}

// 4. Función Financiera (corregida: orden normativo escala -> rango, §3.6;
//    checked en lugar de saturate, opción por defecto en dominio financiero)
fn aplicar_iva(subtotal: PrecioUSD, tasa: Impuesto) -> Result<PrecioUSD> {
    let total_bruto = subtotal * (1.00 + tasa);   // exacto: Decimal<14,4>[USD], intervalo [0.00 .. 2_000_000.00]
    let total = checked(round_half_even<2>(total_bruto))?;  // F: 4 -> 2; rango excede PrecioUSD -> checked
    return total;
}
```

Notas de la corrección:

1. `calcular_dinamica`: `round_half_even<4>` es obligatorio; `saturate` no (el intervalo cabe).
2. `aplicar_iva`: el intervalo de `total_bruto` es `[0 .. 2_000_000.00]`, que **excede** el rango de `PrecioUSD` (`[0 .. 1_000_000.00]`), y además en finanzas el recorte silencioso es semánticamente incorrecto (§3.6) — se cambia a `checked` con retorno `Result`.

## Apéndice B: Catálogo Inicial de Códigos de Error

| Código | Nombre | Condición |
|---|---|---|
| `E0100` | Error de linking del proyecto | Import real sin archivo hermano, ciclo de imports, profundidad > 8, `module X;` que no cuadra con el import (M6), o `std.*` ausente de la stdlib embebida (M7) |
| `E0101` | Tipo `Decimal` imposible | `F > D` o `D > 38` en una declaración (también en `exact_checked<P,F>`) |
| `E0102` | Presupuesto de dígitos excedido | `D` inferido de una subexpresión > 38 |
| `E0201` | Literal no ajustable | Literal con escala/dígitos fuera del destino, sin redondeo explícito |
| `E0203` | Estrechamiento de escala implícito | Asignación/retorno con `F_e > F_t` sin `round_<modo><F_t>` |
| `E0204` | Orden de estrechamiento incorrecto | `saturate`/`checked` aplicado antes del redondeo de escala |
| `E0301` | Unidades incompatibles | Vectores de exponentes distintos en suma/resta |
| `E0303` | Procedencia de tasa ausente | Tipo de cambio aritmético sin consumir una `Fuente<T>` |
| `E0401` | Dimensiones no unificables | Ecuación dimensional insatisfacible (con contraejemplo) |
| `E0402` | Dimensión no lineal | Expresión dimensional fuera de la gramática QF-LIA de v0.1 |
| `E0501` | Intervalo fuera de rango | `I_e ⊄ R_t` sin `saturate`/`checked`/`assume` |
| `E0601` | Divisor posiblemente nulo | `0 ∈ [lo_b, hi_b]` en `'div` sin checked; división flotante `/` con divisor 0 en **runtime** |
| `E0602` | Raíz de posiblemente negativo | `lo < 0` en el intervalo del argumento de `'sqrt` (M17) — demuestra x ≥ 0 o usa el universo Approx |
| `E0701` | Mezcla de universos | Operación implícita entre `Exact` y `Approx` |
| `E0702` | No representable en el destino | `exact_checked<P,F>`: flotante NaN/Inf o sin representación en `Decimal<P,F>` con UN redondeo half-even |
| `E0710` | Obligación `assume` incumplida | Runtime (perfil dev/test): el valor viola una condición `assume` no demostrada en compila; desde M15 también el presupuesto de iteraciones de `while` (MAX_ITER = 1 000 000, §4.3) |
| `E0801` | Presupuesto de memoria excedido | Stack + arena del módulo supera la cota declarada |
| `E0802` | Datos externos incompatibles (M30) | El archivo CSV no cuadra: ausente, dims distintas, celda no decimal, escala o presupuesto excedido |
| `E09xx` | Error de sintaxis | Familia del lexer/parser (añadida por RFC-0003 §8.3) |

## Historial de Cambios

| Versión | Fecha | Cambio |
|---|---|---|
| 0.1 | 2026-11-27 | Borrador inicial: cierra D1–D5 de RFC-0001 §6; define universos Exact/Approx; reglas precisas de `Decimal`; aritmética afín; semántica de `assume`; corrige el ejemplo de RFC-0001 §3; añade §6–§12 y apéndices |
| 0.1.1 | 2026-11-27 | Errata detectada al implementar el prototipo M0 (`checker/`): fórmula de magnitud máxima representable corregida a `(10^D − 1) · 10^−F` (§3.1). El renombrado global `Fixed`→`Decimal` (Ronda 3, RFC-0003 §8) se APLICÓ en la revisión 0.3.1 |
| 0.3.1 | 2026-11-27 | M4 completado: renombrado global `Fixed`→`Decimal` (errata 2, RFC-0003 §8, APLICADA); errata §5.2 con cotas `where` en el ejemplo de divisas (errata 1, APLICADA); `--prove` especificado como proverbio de intervalos exactos sin Z3; §12 con estado real de hitos (M0–M4 ✅, 124 tests); Apéndice B añade `E0702`, `E0710`, `E09xx` y ajusta `E0101`/`E0601` |
| 0.3.2 | 2026-11-27 | M5 (extensión post-plan): optimizaciones transparentes del IR (folding/CSE/DCE conservador) con el golden corpus como contrato de aceptación bit a bit; §12 actualizado con M5 |
| 0.3.3 | 2026-11-27 | M6 (extensión post-plan): linking multi-módulo — descubrimiento de clausura de imports (ciclos→`E0100`, solo `std.*` declarativo), inyección estructural de firmas `export` (privada/genérica→`E9990`), IR fusionado con nombres calificados y C emitido que enlaza; Apéndice B añade `E0100`; §12 actualizado con M6 (154 tests) |
| 0.3.4 | 2026-11-27 | M7 (extensión post-plan): stdlib embebida en el binario (`std.money`, `std.si` como ROM vía `include_str!`) — SUSTITUYE la regla declarativa de M6: `std.*` resuelve contra la ROM y un `std.*` desconocido es `E0100`; nombres de módulo punteados; `where` encadena entre módulos (llamador sin acotar → `E0501`); §12 actualizado con M7 (172 tests) |
| 0.3.5 | 2026-11-27 | M8 (extensión post-plan): genéricos cross-módulo — se levanta la limitación de M6; cotas del callee contrastadas en cada llamada (concreta fuera de rango → `E0402`, paso simbólico exige subsumpción); `assignable_fval` unifica dims de matrices flotantes (hueco cerrado); la ROM exporta genéricos; §12 actualizado con M8 (183 tests) |
| 0.3.6 | 2026-11-27 | M9 (extensión post-plan): stdlib v2 — `std.stat` (media genérica con conteo dimensionless `[s]/[]=[s]`, varianza `E[x²]−m²`, media exacta con divisor demostrado POR TIPO y retorno honesto `Decimal<13,6>`) y `std.si` (prefijos SI exactos); las cotas `where` del Conteo encadenan al llamador (`E0501`); §12 actualizado con M9 (195 tests) |
| 0.3.7 | 2026-11-27 | M10 (extensión post-plan): parámetros `[*]` transparentes a unidades (solo Approx) — pseudo-unidad `*` simbólica con álgebra de exponentes propia, ligadura por llamada con sustitución de potencias (`[*^k]→u^k`), retorno heredado; `std.stat.media/varianza` sirven a `[s]` y `[m]` sin copiar funciones; §12 actualizado con M10 (205 tests) |
| 0.3.8 | 2026-11-27 | M11 (extensión post-plan): conversión Dim→valor — builtins `rows(e)`/`cols(e)` con intervalo `[1,hi]` demostrado por la cota (divisor de `'div` sin checked; en Approx vía `approx()`); ops IR `RowsOf`/`ColsOf` finalmente generados; `std.stat` v4 sin el conteo explícito `n` (se retira `Conteo`); §12 actualizado con M11 (214 tests) |
| 0.3.9 | 2026-11-27 | M12 (extensión post-plan): `CStr` — cadenas de frontera (O-5): literales inmutables con escapes `\" \\ \n \t`, solo retorno (parámetro → E9990), literal solo → `CStr` y valor calculado → E0301; IR `StrLit`/`Val::Str` con listing `-> cstr`; ABI `const char *` + `fputs`; el catálogo del Apéndice B viaja al C como `abada_{modulo}_error_message` (calificado, sin colisiones); §12 actualizado con M12 (228 tests) |
| 0.3.10 | 2026-11-27 | M13 (extensión post-plan): atributo `x'mod(m)` — módulo Ada exacto (O-4 CERRADO): r = x − m·⌊x/m⌋, signo del divisor, sin redondeo ni modo; precondición E0601, intervalo sound `[0,hi_m]`/`[lo_m,0]`, unidades idénticas (E0301), solo escalares Exact; IR `Ins::Mod` fuera del DCE + C `aba_imod`; §3.9 y §12 actualizados con M13 (241 tests) |
| 0.3.11 | 2026-11-27 | M14 (extensión post-plan): biblioteca matemática mínima — `dot` (Hadamard+sum, unidades multiplican, el intervalo del producto corrige la firma) y `sum_axis` (reducción por eje con cota demostrable; IR `SumAxis` + C `aba_matsumaxis`); math Approx: `sqrt` exige exponentes pares ([m²]→[m]), `exp/ln/sin/cos` dimensionless, Exact sin transcendentes (E9990); `'abs` flotante; `map` postergado (HOFs); §12 actualizado con M14 (253 tests) |
| 0.3.12 | 2026-11-27 | M15 (extensión post-plan): iteración honesta — `while` sin conteo demostrable: cabecera verificada desde el PEOR CASO (rango declarado, sin estrechamiento post-bucle), terminación como obligación R7 (kind "terminación"), IR con φ contador + `Assert ≤ MAX_ITER` (1 000 000) y `E0710` al agotarlo; escritura a elemento `M[i, j] := x` en sitio con almacenamiento LOCAL obligatorio (alias → E9990), elemento Exact-only, límites E0403 en ambos backends; §4.3/§4.4/§8/Apéndice B actualizados; §12 con M15 (266 tests) |
| 0.3.13 | 2026-11-27 | M16 (extensión post-plan): `std.linalg` exacta — `Result<Matrix<…>>` de primera clase: retorno, `?` cruzando módulos y binding `var m = f()?`; cada `checked` usa el rango del TIPO DECLARADO del destino (`checked_override`, no el del retorno); φ de `var` escalares Y matrices dentro de `if` (con el predecesor REAL del bloque de unión — la salida del bucle interno); copia por valor de matrices en la frontera (`aba_copy_mat`); ONE CHECK AT THE BORDER también al ENTRAR al intérprete (los argumentos se alinean a la escala declarada del parámetro); ABI C: `aba_res f(…, aba_i128 *restrict out)` para matrices-Result, divisor-cero GUARDADO (`err = 601`, sin abort) y firma sin coma colgante; ROM `std.linalg.solve<C : Dim in 1..8>` (Gauss-Jordan exacto, singular → `Err(E0601)`); §12 con M16 (282 tests) |
| 0.3.14 | 2026-11-27 | M17 (extensión post-plan): raíz EXACTA correctamente redondeada — atributo `x'sqrt(F, modo)` (N = x·10^(2F) exacto con 2F ≥ escala(x) → E0203; umbral entero N ≥ r²+r+1 SIN empates = la demostración del intervalo que ENCIERRA; x negativo → E0602 nuevo código; unidad con exponentes pares E0402); índices GENERALES demostrados (intervalo entero ⊆ [1, dim] — IR `Ins::ToInt`); ROM `std.stat` v5 con `mediana` (selección+swaps M15 sobre copia M16, par con 'div(2) demostrado)/`minimo`/`maximo`; Apéndice B con E0602; §12 con M17 (296 tests) |
| 0.3.15 | 2026-11-27 | M18 (extensión post-plan): math flotante COMPLETA — `tan/asin/acos` (códigos 6–8 de MathFn) y `atan2/pow/hypot` (IR nuevo `Ins::MathFn2`, códigos 9–11); atan2/pow dimensionless (radián adimensional en SI), hypot con unidades IGUALES que COMPARTE ([m]·hypot(3[m],4[m])=5[m], E0301); ancho F32 solo si ambos F32; tooling `--emit-json` (espejo JSON del listing, crate sin deps) y `--bench` (ns/iter del oráculo); frontera --exec convierte Exact→f64 más cercano en params Approx; §12 con M18 (310 tests) |
| 0.3.16 | 2026-11-27 | M19 (extensión post-plan): raíz N-ésima EXACTA — atributo `x'nroot(n, F, modo)` (N = x·10^(nF) con nF ≥ escala(x) → E0203; umbral 2N ≥ rⁿ+(r+1)ⁿ SIN empates por PARIDAD — rⁿ y (r+1)ⁿ consecutivos → suma impar, 2N par; overflow de (r+1)ⁿ → piso; unidad con exponentes múltiplos de n → cocientes E0402; IR `Ins::NrootMode`); `std.linalg.inversa` (Gauss-Jordan sobre [A | I], singular → Err(E0601)); REGRESIÓN P3-Mul: el literal es COEFICIENTE en Mul/Div (2.0·x[m]=[m], no [m²]) — adopt_flex solo en Add/Sub/comparaciones; §12 con M19 (323 tests) |
| 0.3.17 | 2026-11-27 | M20 (post-MVP): `std.linalg.jacobi` — autovalores de matrices SIMÉTRICAS por Jacobi CÍCLICO (8 barridos fijos × todos los pares p<q; rotación con 'sqrt exacta M17 y 'abs para th²; guard de pares nulos con divisor en checked; coeficiente P3-Mul); retorna P = Jᵀ·A·J diagonalizada COMPLETA (diagonal = autovalores, fuera-de-diagonal residual = estimación de convergencia visible); traza preservada EXACTA; primer hito bajo la regla commits+paquete+Drive; §12 con M20 (330 tests) |
| 0.3.18 | 2026-11-27 | M21 (post-MVP): `std.linalg.jacobi_eigen` — AUTOVECTORES por acumulación de rotaciones (V = I con el truco de copia de inversa M19 + SetIndex M15; post-multiplicación V ← V·J; columnas alineadas con la diagonal de jacobi por secuencia determinista compartida); ortonormalidad por construcción y verificada EXACTA (= 2); guard de pares nulos → V = I en diagonales; completa la tríada solve/inversa/eigen-parcial de std.linalg; §12 con M21 (337 tests) |
| 0.3.19 | 2026-11-27 | M22 (post-MVP): `std.stat` estadística de orden completa — `ordena` (selección privada) + `percentil` nearest-rank con contrato en el TIPO (RangoPct `where 1 .. 99` → E0501 en la llamada) + `moda` por rachas (φ-mergeables, primer modal en empates); **'div MODE-AWARE en el checker** (espejo de 'sqrt M17 — la imagen del modo, exacta; el intervalo mode-blind no demostraba techos) y coerción runtime Int↔Dec (el unificador ya aceptaba); §12 con M22 (349 tests) |
| 0.3.20 | 2026-11-27 | M23 (post-MVP): `std.linalg.barrido_gs` — DOMINANCIA DIAGONAL DEMOSTRADA: la división SIN checked cuando el TIPO demuestra el divisor (partición D + F con where-tipos: d ≥ 10 > 8 ≥ Σ|f|, C ≤ 8); la cota where SOBREVIVE al acceso a elemento (el mismo 'div con divisor plano es E0601); el barrido CONTRAE el intervalo (el tipo del retorno es el punto fijo); los límites de bucle exigen genéricos Dim (E0402) — despliegue explícito de barridos; §12 con M23 (357 tests) |
| 0.3.21 | 2026-11-27 | M24 (post-MVP): `std.random` — RNG determinista EXACTO (LCG clásico ANSI C, período completo 2^31 por Hull-Dobell, sin punto fijo degenerado; semilla/siguiente/dado/moneda/azar_pct/uniformo01); **'mod de FORMA EXACTA en el checker** (espejo de M22 — [0, hi_m − 1] por |r| < |m| estricto; los rangos where de dado/moneda/azar_pct quedan demostrados); where = RANGO PROBADO (uniformo01 0.0 .. 0.99999999); where-tipos ROM no usables en firmas de cliente (E9990, tipos locales estructurales); §12 con M24 (369 tests) |
| 0.3.22 | 2026-11-27 | M25 (post-MVP): IDENTIDAD DE EXPRESIONES — el intervalo rastrea al MISMO identificador: x − x = 0 (punto), x·x = x² ≥ 0 (imagen de t², no producto de fronteras), v ∘ v y dot(v, v) ≥ 0; SHALLOW y sound (la identidad NO se presume para nombres distintos — 3× E0501 en el contraste); **CINCO workarounds 'abs sobre cuadrados JUBILADOS** (jacobi ×2, jacobi_eigen ×2, raiz_media) sin mover los GOLDEN; §12 con M25 (378 tests) |
| 0.3.23 | 2026-11-27 | M26 (post-MVP): FORMATEADOR CANÓNICO — `--fmt` re-emite el AST en forma canónica; INVARIANTE parse(fmt(parse(x))) == parse(x) + idempotencia probados sobre el corpus COMPLETO (20 archivos); paréntesis re-derivados por precedencia (niveles reales por subexpresión); unidades con orden preservado, dims con signo explícito, genéricos con cota de género obligatoria, flotantes con punto garantizado; comentarios fuera del AST (trivia v0.5); §12 con M26 (384 tests) |
| 0.3.24 | 2026-11-27 | M27 (post-MVP): BASE DE LSP — `abada_checker lsp` (JSON-RPC 2.0/stdio, cero dependencias) publica los diagnósticos E0xxx con rango LSP (principal EN MEMORIA vía link::clausura_de, deps de disco, std.* de ROM), expone la forma canónica M26 como TextEdit completo y los símbolos; sync FULL, didChange re-publica (el vacío limpia); §12 con M27 (394 tests) |
| 0.3.25 | 2026-11-28 | M28 (post-MVP): HOVER + COMPLETIONS — hover con lo que el checker ya sabe: firmas resueltas (local/ROM con genéricos), la firma INFERIDA de un let sin anotación (dígitos/escala/unidades/intervalo demostrado — el conocimiento de E0501 sin esperar al error; 'round estrecha el presupuesto), params/types/units/consts y ayuda de keywords; completions del module-scope (fns de la ROM incluidas, tipos, consts, unidades) + gramática; consts con anotación: solo tipo NOMBRADO (hallazgo); §12 con M28 (402 tests) |
| 0.3.26 | 2026-11-29 | M29 (post-MVP): DEFINICIÓN + RESALTADO + RE-PUBLICACIÓN — definition con el orden de resolución del nombre del checker (binding local → fn local → fn del HERMANO en su archivo → type/unit/const → null para la ROM); el rango devuelto es el token del NOMBRE (los spans de decl apuntan al keyword); documentHighlight léxico (todas las ocurrencias, kind 1); didChangeWatchedFiles re-publica lo abierto (un hermano que cambia rompe el buffer); §12 con M29 (411 tests) |
| 0.3.27 | 2026-11-30 | M30 (post-MVP): I/O DE DATOS ESTRUCTURADA — `leer_csv<D, F>("ruta", R, C)` builtin en los tres niveles (infer/IR/backend C espejo); parser de celdas EXACTO sin exponente (mantisa/escala, presupuesto 10^D − 1); ruta y dims CONSTANTES de compilación; intervalo = presupuesto COMPLETO (los datos no fingen contratos → E0205); runtime: **E0802 datos externos incompatibles** (nuevo código); cliente cargador.aba → 34.875 exacto; §12 con M30 (423 tests) |
| 0.3.28 | 2026-11-30 | M31 (post-MVP): GESTOR DE PAQUETES (O-6) — abada.pkg + vendor/ content-addressed (FNV-1a 64) + abada.lock determinista; pkg init/install/verify (PKG-E0100…E0300); LA REGLA DE LINKING CRECE: import sin hermano directo → vendor/<nombre>.aba por walk-up (máx 4) — los vendidos participan de la clausura (y el LSP hereda); main sin hermano verifica por vendor y --exec → 5.00 exacto; §12 con M31 (432 tests) |
| 0.3.29 | 2026-11-30 | M32 (post-MVP): SIMSTAT SOBRE STD.RANDOM — la deuda M24 pagada: Monte Carlo real (uniformes16, media f64, estima_pi = 3.25 exacto) con semilla fija — reproducible bit a bit; oráculos EXTERNOS de anfitrión (python f64); el check de corpus en tests migrado a check de PROYECTO; gcc cazó `fn(, b0)` (llamadas 0-params en C); §12 con M32 (439 tests) |
| 0.3.30 | 2026-11-30 | M33 (post-MVP): REFACTOR ARQUITECTÓNICO — workspace de 7 crates con capas unidireccionales + facade con la API histórica; SIN cambios semánticos (la aceptación ES la suite intacta: 439/439 --workspace, 0 warnings, humo 16/16); tres fugas de capa expuestas y corregidas (RMode y fmt_val al dominio, parse_module documentado); README + ARQUITECTURA + ABACO-VS-LEAN |
| 0.3.31 | 2026-11-30 | M34 (post-MVP): PROPERTY/ENSURES — el destilado de Lean: propiedad nombrada descargada por el SOLVER de intervalos (sin tácticas); descarga en firma + en cada call site con instancia POSICIONAL; E0209 con contraejemplo exacto; contratos que cruzan módulos con inject_external; §4.5 nueva; corpus contratos.aba con oráculo 103000.00; 452/452 --workspace |
| 0.3.32 | 2026-11-30 | M35 (post-MVP): ABACO AUDIT — la superficie de confianza a lo #print axioms: huella del kernel EMBEBIDA en el binario, contratos/assumes/estrategias/externals/rng consultables con veredicto; --prove descarga antes de reportar; WATERMARK de assumes en abada.lock (count+digest+muestra por dep) reportado por pkg verify; SIN gramática ni códigos nuevos; 464/464 --workspace |
| 0.3.33 | 2026-11-30 | M36 (post-MVP): STD.PHYSICS — la lección mathlib: constantes definidoras del SI EXACTAS (c·e·k_B·N_A; h en yJ·s por el presupuesto de 38), CODATA con incertidumbre reportada como cifra declarada, propagación GUM por RSS con 'sqrt exacto; E = m·c² = 89875517873681764 exacto; la frontera N_A·e (52 > 38) es E0102 con ayuda; 473/473 --workspace |
| 0.3.34 | 2026-11-30 | M37 (post-MVP): STD.ERRPROP — propagación GUM por el modelo de medición: recetas de sensibilidad de los modelos comunes (combinar_c2/c3, por_k, rel2, potencia) con contribuciones cᵢ·uᵢ en cuadratura EXACTA; workbench densidad: ρ = 4.0000 ± 0.0050 g/cm³ todo exacto; R3 se aplica al modelo (divisor param sin checked = E0601); 483/483 --workspace |
| 0.3.35 | 2026-12-01 | M38 (post-MVP): STD.FIT — ajuste por mínimos cuadrados EXACTO sobre las sumas suficientes: pendiente/intercepto con firma común, s por la identidad de las sumas (sin residuales encadenados), u_m/u_b por errprop; la familia vive en escala 4 (el destino de checked es el tipo de retorno); workbench calibracion: el ajuste recupera R₀ = 100 Ω y 0.4 Ω/°C todo exacto, R(25 °C) = 110.00000 Ω con unidades verificadas; ajuste degenerado = Err(E0601); 496/496 --workspace |
| 0.3.36 | 2026-12-01 | M39 (post-MVP): STD.ODE — integración RK4 con paso EXACTO: cuatro redondeos declarados por paso ('div(2, 12), 'round(12) de Σk, 'div(6, 12), checked de dominio), modelos canónicos (decaimiento P(z) exacto, enfriamiento, proyectil con cinemática exacta, armónico con error documentado); el teorema del crecimiento (E0501) y el presupuesto D_a + D_b (E0102 con D=26 → la ROM vive en D=20) demostrados por negativos; lazo `for` con genérico acotado; 508/508 --workspace |
| 0.3.37 | 2026-12-01 | M40 (post-MVP): LA FRONTERA ÚNICA Exact↔Approx — approx(e) con la unidad intacta, exact_checked<P, F> con un redondeo half_even y Err(E0702) para NaN/∞/desborde, mezcla implícita = E0701; oráculos IEEE deterministas (π por atan2, sin(π/6) → 0.500000000, péndulo 2.007089923 [s] con unidades cruzando); prueba diferencial Rust/C bit a bit (gcc −lm) para las 8 funciones del puente; 521/521 --workspace |
| 0.3.38 | 2026-12-01 | M41 (post-MVP): MENSAJES-SUGERENCIA (§5 del destilado de Lean): el registro canónico DiagCode::sugerencia() da una corrección CONCRETA a cada código; el render la usa como respaldo cuando el sitio no aportó .help (la específica manda, la canónica entra siempre, también en --diag=json); corpus negativo ×21 familias con código + ayuda afirmados; 546/546 --workspace |
| 0.3.39 | 2026-12-01 | M42 (v0.6.0): EL DEMO MAESTRO — las seis lecciones del destilado en un solo programa (fisico.aba): ensures en la firma, E = m·c² exacto, ρ = 4.0000 ± 0.0050, la recta completa, RK4 por el lazo demostrable y el péndulo cruzando la frontera; la regla de §5 demostrada en vivo (la específica manda); 555/555 --workspace |
| 0.3.40 | 2026-12-01 | M43 (v0.6.1): INTERVALOS DE PRIMERA CLASE — a..b es un valor con aritmética hacia afuera, in de punto y de rangos, 'lo/'hi/'width y la división con escala explícita r1'div(r2, F); kernels compartidos checker/interp/C y familia negativa E0803/E0804/E0805 con código, span y ayuda; retorno -> intervalo con ABI aba_iv; 570/570 --workspace |
| 0.3.41 | 2026-12-01 | M44 (v0.6.2): SALIDA DE TEXTO — print(e1, e2, …) como sentencia de efecto con render EXACTO compartido entre cálculo y texto (intérprete y C emitido son espejo, probado con gcc); argumentos verificados completos y flotantes Approx rechazados con E9990; formatter re-escapa cadenas (fmt∘fmt idempotente); 584/584 --workspace |
| 0.3.42 | 2026-12-02 | M45 (v0.6.3): ERRPROP SIMBÓLICA PURA — el nombre de una función local es un VALOR: f'deriv(p, v1, …, vn) construye ∂f/∂p en compile-time por reglas algebraicas exactas (suma, producto, cociente que HEREDA la 'div del modelo con su F y modo, negación, potencia entera, checked se desenvuelve al derivar el payload) con UNA fuente abada-lang::deriv para checker/interp/C; la unidad es TEOREMA de construcción — cada término de d(e)/dx tiene unidad U(e)/U(x) y los argumentos sustituidos heredan la unidad del parámetro; el modelo v1 es un único return de expresión escalar con parámetros Decimal — familia E0806 cuerpo no derivable / E0807 derivada mal dirigida / E0808 operación no derivable; 597/597 --workspace |
| 0.3.43 | 2026-12-02 | M46 (v0.6.4): EL REGISTRO REMOTO DE PAQUETES — un directorio como remoto (cero dependencias) con índice determinista (BTreeMap → bytes reproducibles) y artefacto abapkg-v1 que viaja con el fuente y la cadena de suministro; la versión es INMUTABLE (PKG-E0403) y el registro NO PUEDE MENTIR (contenido re-hacheado contra el índice, PKG-E0404); pkg fetch resuelve las deps sin path desde el registro y firma la procedencia en el lock (registry:<n>@<v>) con el watermark de assumes M35; el módulo descargado corre el MISMO pipeline verificado (--exec end-to-end 24.000000); 609/609 --workspace |
| 0.3.44 | 2026-11-27 | M47 (v0.6.5): INTERVALOS CON UNIDADES Y COMO PARÁMETRO — el literal `a..b` PORTA la unidad común de sus extremos (E0301 si divergen); la anotación `intervalo[u]` es CONTRATO en retorno, parámetros y let anotado (adopción flex del literal desnudo, espejo de Decimal); el parámetro `intervalo` es de primera clase (Shape::Iv en el IR, `aba_iv` en el ABI C, frame en el intérprete); `'lo`/`'hi`/`'width` proyectan CON la unidad y Mul/`'div` COMONEN unidades (m/s²·s² → m); la membresía `in` respeta el contrato; 627/627 --workspace |
| 0.3.45 | 2026-11-27 | M48 (v0.7.0): LAS TRES FRONTERAS DE ARQUITECTURA — (1) trivia del lexer en el AST: el formatter canónico CONSERVA los comentarios `--` (banner, notas antes de cada decl, trailing de línea) y es idempotente byte a byte sobre TODO el corpus (fmt(fmt(x))==fmt(x) probado), spans de module/unit/type/const; (2) LSP con scopes de referencia REALES: documentSymbol completo, semanticTokens/full con leyenda estable que INCLUYE comment(16), documentHighlight por scope (no cruza funciones), go-to-def de la ROM al archivo REAL `stdlib/*.aba`; (3) `texto(e1, …)`: composición de texto EXACTA de frontera (CStr) con el MISMO render de M44, espejo Rust/C byte a byte (anillo de buffers 256×1 KB para el texto anidado), flotante Approx → E9990 honesto; 637/637 --workspace |
| 0.3.46 | 2026-12-03 | M49 (v0.8.0): LA POSTCONDICIÓN DEL DESTILADO DE LEAN — `ensures P(…, resultado)`: el identificador RESERVADO `resultado` liga al VALOR DE RETORNO en la descarga (firma: intervalo declarado del `where`; call site: E0209 con contraejemplo; retorno no escalar Exact → E0211 estático); and/or/not VERIFICADOS en los cuerpos de property (E0208 relaja a combinaciones booleanas — AND exige ambos lados, OR basta con uno SOUND con intervalos conservadores, NOT niega; E0902 sin coerción R5); CStr como PARÁMETRO de frontera — passthrough exacto `const char *` (ABI), el checker no ve el contenido; FUZZING determinista (m49f: LCG 0xABAC0DE, bytes arbitrarios y truncamientos → NO PANIC, idempotencia del formatter en el corpus fuzzeado); 651/651 --workspace |
| 0.3.47 | 2026-12-03 | M50 (v0.8.1): CHAR Y STRINGS — el texto exacto se puede medir. `Char` = UN byte exacto de la frontera (0..255, universo Exact): literal `#a` (solo ASCII — `#á` son 2 bytes UTF-8 y el byte es indivisible), NUL prohibido (strlen/strcmp de C son el ESPEJO exacto); el byte NO es numérico (R5): `codigo(c)` → intervalo [0,255] DEMOSTRADO (descarga postcondiciones M49) y `char(n)` → E0903 fuera de rango son el puente EXPLÍCITO; `largo(s)` = los bytes (strlen espejo; literal → intervalo [n,n]; runtime → cota honesta size_t 2^64−1), `byte(s,i)` = byte i-ésimo base 1 (E0403 estático si el literal lo permite); comparación byte-lexicográfica (strcmp espejo) sin mezclas; texto() acepta Char; ABI `unsigned char`; 666/666 --workspace |
| 0.3.48 | 2026-11-27 | M51 (v0.8.2): EL RENOMBRE Ábaco → Ábada — SIN cambios semánticos: mismo `.aba`, mismo ABI `aba_*`, mismos vectores (`Ábada` = 6 bytes UTF-8, igual que `Ábaco`); criterio: el nombre con menos colisiones en software (Abax cotizada noruega / Abaris SaaS / Abacum FP&A Series B / ábada nadie); crates abada-*, binario abada_checker, paquetes abada.pkg + abada.lock, id LSP abada; corrección honesta del vector 72 de GOLDEN (el oráculo de version() es `stdcliente v0.4 (ROM: …)`); la historia de artefactos (tarballs abaco-v*) no se reescribe; 666/666 --workspace |
| 0.3.49 | 2026-11-27 | M52 (v0.9.0): EL CONTRATO VIAJA — el paquete registra props/ensures/assume en el índice; la inmutabilidad de versión extiende AL CONTRATO (PKG-E0405); el call site del consumidor descarga la ensures del paquete con los intervalos reales de sus argumentos (E0209 cross-module — el cuerpo de la propiedad viaja inline en el EnsuresItem desde M34); PKG-E0402 contrato a medias; índice legado sin garantía; guard cc honesto en m11–m17 (CI 3 OS); 680/680 --workspace |
| 0.3.50 | 2026-12-05 | M53 (v0.9.1): O-7 COTAS INLINE — `where lo..hi` en parámetros/retorno/elemento de Matrix (sin tipo intermedio); la cota es contrato: inferencia del cuerpo, obliga al llamador (E0501 con rango del destino), destino del retorno, sustento de la descarga de firma (nota DEMOSTRADA u obligación honesta — la compuerta dura es el call site, diseño M34); viaja con el paquete (M52 la verifica y el consumidor la respeta); show()/hover muestran la cota (honestidad visible); E0201 cota invertida; 18 tests m53; 698/698 --workspace |
| 0.3.51 | 2026-12-05 | M55 (v0.9.3): LA DECISIÓN UTF-8 — §3.10 nueva: EL BYTE INDIVISIBLE PARA SIEMPRE. `Char` = 1 byte (0..255) congelado; el lenguaje NUNCA segmenta grafemas ni decodifica UTF-8 (la segmentación pertenece a una biblioteca del usuario, jamás al núcleo ni a la ROM); cinco razones (identidad, cero dependencias — tablas Unicode móviles, espejo C strlen/strcmp, honestidad de largo, UTF-8 ya funciona); invariantes congelados: `#a` ASCII-only para siempre (`#á` → E0900), dominio completo 0..255 (E0903 estático fuera), set de escapes CERRADO (`\" \\ \n \t` — añadir exige RFC), comparación strcmp espejo, NUL ausente de las cadenas, largo = BYTES; la suite m55 vigila el RFC (el contrato del freeze es el documento); 13 tests m55; 732/732 --workspace |
| 1.0.0-rc.1 | 2026-12-05 | M56 — EL CONGELAMIENTO: los diagnósticos E0xxx/E9xxx y sus mensajes son API PÚBLICA PROMETIDA (§10 congelada — añadir es compatible, cambiar/renumerar/quitar es breaking con minor+1); el formato de artefacto `abapkg-v1` (M31/M46: manifiesto + índice determinista + inmutabilidad PKG-E0403/E0404/E0405) queda CONGELADO; la suite m56 vigila el freeze. ÚLTIMO número de borrador: de aquí en adelante este RFC es contrato |
| 1.0.0-rc.2 | 2026-12-21 | LA REVISIÓN EXTERNA — la superficie de confianza se endereza SIN tocar la API prometida: (1) el veredicto de `--audit` reconcilia obligaciones de firma contra descargas de call site reales — obligación sin NINGÚN descargador jamás certifica CONFIANZA COMPLETA (grieta A); (2) el contraejemplo de E0209 cita los intervalos REALES de los argumentos/retorno propagados del cuerpo del callee, no el rango declarado (grieta B — el mensaje y el código E0209 NO cambian); (3) `saturate` presente impide CONFIANZA COMPLETA → CONFIANZA PARCIAL (grieta C). Los códigos E0xxx/E9xxx y sus mensajes: INTACTOS — §10 sigue congelada |
| 1.0.0-rc.2-m58 | 2026-12-22 | M58-post: PKG-E0406 queda RESERVADO (sin asignar — el número no se reutiliza y su asignación futura exige RFC compatible, §10; la familia E0400–E0405 del registro queda completa y congelada en abapkg-v1). Documentación aditiva — ningún código ni mensaje cambia |
