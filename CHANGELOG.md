# CHANGELOG — Ábada

Formato: una sección por TAG del proyecto (la historia es inmutable —
los tags no se reescriben). Cada entrada es el titular del hito; el
detalle vivo vive en `docs/GOLDEN-CORPUS-v1.md`, `docs/ARQUITECTURA.md`
y los RFC. Semver desde 1.0: **breaking = minor+1 prohibido**;
deprecation solo con aviso. La gramática y los diagnósticos están
CONGELADOS desde `v1.0.0-rc.1` (RFC-0003 v1.0, RFC-0002 v1.0-rc).

## [1.0.0-rc.2] — 2026-12-21 (LA REVISIÓN EXTERNA — las tres grietas)

- **Revisión técnica externa de la rc.1**: reproducida ANTES de
  arreglarse. Veredicto de la revisión: «como software 9/10; como
  matemática 6/10, con la etiqueta mal calibrada — y `--audit` puede
  certificar CONFIANZA COMPLETA sobre un contrato falso».
- **Grieta A (la fix que más cambia la nota)**: una obligación
  `ensures` sin descarga en la firma y con NINGÚN call site que la
  descargue JAMÁS produce «CONFIANZA COMPLETA» — el veredicto del
  audit reconcilia obligaciones de firma contra descargas de call site
  REALES (nueva línea `pendientes:` + detalle por fn/property). La
  semántica de M35 se preserva (contratos.aba sigue COMPLETA).
- **Grieta B**: el call site sustituye el intervalo REAL del argumento
  también cuando la propiedad habla de `resultado` — el retorno del
  cuerpo del callee se PROPAGA con los argumentos actuales (sound por
  monotonía; lo impuro cae a la cota declarada). El contraejemplo de
  E0209 cita el intervalo REAL, no el rango declarado. `eco(5.00)`
  pasa; `eco(0.00)` se rechaza con `[0.00 .. 0.00]`.
- **Grieta C**: `saturate` presente JAMÁS certifica — veredicto
  «CONFIANZA PARCIAL» (recorte explícito pero no certificado).
- **Docs**: el ejemplo estrella del TUTORIAL compila tal cual (en la
  rc.1 iba roto: E0900); sin restos en otra lengua en ABADA-VS-LEAN.
- Códigos E0xxx/E9xxx, gramática y `abapkg-v1`: INTACTOS (el freeze
  respira — m57 vigila las tres grietas para siempre).

## [1.0.0-rc.1] — 2026-12-05 (M56 — EL CONGELAMIENTO)

- **La gramática queda CONGELADA** (RFC-0003 v1.0): todo cambio
  sintáctico posterior es un RFC de compatibilidad, no una edición.
- **Los diagnósticos quedan estables** (RFC-0002 v1.0-rc): los códigos
  E0xxx/E9xxx y sus mensajes son API pública prometida.
- **El formato de artefacto `abapkg-v1` queda congelado** (M31/M46):
  manifiesto, índice determinista e inmutabilidad de versión.
- **Logo e identidad visual**: la bestia de un cuerno tiene su dibujo
  (el ábada del bestiario castellano, trazo de grabado renacentista).
- **`docs/TUTORIAL-5-minutos.md`**: la puerta de entrada de 32 ejemplos.
- Batería m56: la SUITE VIGILA el congelamiento (RFC-0003 marcado,
  RFC-0002 marcado, CHANGELOG completo, casillas de CAMINO).
- Versión `1.0.0-rc.1`: solo fixes hasta `v1.0.0`; el CI de release lo
  prueba en los tres OS durante al menos dos semanas (el reloj empezó
  con la release de este tag).

## [0.9.3-m55] — 2026-12-05 (M55 — LA DECISIÓN UTF-8)

- **El byte indivisible PARA SIEMPRE** (RFC-0002 §3.10, v0.3.51):
  `Char` = 1 byte (0..255) congelado; el lenguaje NUNCA segmenta
  grafemas ni decodifica UTF-8 — la segmentación es biblioteca del
  usuario, jamás el núcleo ni la ROM. `#a` ASCII-only (`#á` → E0900),
  escapes CERRADOS, `char(256)` → E0903 estático, strcmp espejo,
  `largo` = BYTES («Ábada» = 6 bytes). La suite vigila los invariantes
  Y el propio RFC; el humo completo (32 clientes) queda hard-lockeado.
  Cliente 32º: `examples/utf8.aba` — la frontera como documento
  ejecutable. 732 tests, 0 warnings, humo 32/32.

## [0.9.2-m54] — 2026-12-05 (M54 — SISTEMAS RÍGIDOS + AJUSTE NO LINEAL)

- **std.ode — la familia implícita**: Euler hacia atrás EN FORMA
  CERRADA exacta (den = 1+k·h ≥ 1 demostrado — A-estable POR TIPO), el
  sistema 2×2 por Cramer exacto (det en checked → E0601; el total y+v
  se conserva) y pasos adaptativos demostrables (estimador de paso
  doble exacto, presupuesto acotado). EL PAR DE ESTABILIDAD: a z=4 el
  RK4 multiplica ×5 (`Err(E0501)`) y el implícito divide ÷5
  (`0.000000409600` exacto en C=12).
- **std.fit — el ajuste no lineal**: Michaelis-Menten en forma cerrada
  por eliminación por cociente — cero iteraciones; colineales → E0601;
  df = 0 declarado. Clientes 30º (`rigido.aba`) y 31º (`cinetica.aba`).
  719 tests, humo 31/31.

## [0.9.1-m53] — 2026-12-05 (M53 — O-7: COTAS INLINE EN LA FIRMA)

- `Decimal<D, F> where lo .. hi` en parámetros, retorno y elemento de
  `Matrix` — la firma ES el contrato: alimenta la inferencia, obliga al
  llamador (E0501 con el rango del destino), es el destino del retorno
  y sustenta la descarga de `ensures` en la firma. El hover la muestra.
  18 tests (m53). 698 tests. Recovery 24ª+25ª destaparon y arreglaron
  el gate 0-warnings FRESCO (build + tests).

## [0.9.0-m52] — 2026-12-05 (M52 — EL CONTRATO VIAJA)

- El paquete registra su contrato (props/ensures/assume) en el índice;
  **PKG-E0405**: el contrato viaja con la versión y es INMUTABLE; el
  call site del consumidor descarga la postcondición del paquete
  (E0209 con contraejemplo cross-module). **CI en Linux/macOS/Windows**
  y **release automática por tag** con los tres binarios verificados
  por la suite completa antes de publicar. `docs/CAMINO-1.0.md`.
  680 tests, 0 warnings, recovery 23ª.

## [0.8.2-m51] — 2026-11-27 (M51 — EL RENOMBRE)

- **Ábaco → Ábada**: identidad propia (la bestia de un cuerno del
  bestiario castellano; cero colisiones en software). Crates `abada-*`,
  binario `abada_checker`, paquetes `abada.pkg`/`abada.lock`, id LSP
  `abada`. La historia NO se reescribe: los 32 tarballs `abaco-v*`
  quedan como están. Mismos vectores («Ábada» = 6 bytes UTF-8).
  666 tests.

## [0.8.1-m50] — 2026-12-03 (M50 — CHAR + STRINGS)

- `Char` = UN byte exacto de la frontera (literal `#a`, solo ASCII;
  NUL prohibido: el espejo strlen/strcmp es exacto); el byte NO es
  aritmético (R5): `codigo(c)`/`char(n)` son el puente explícito;
  CUATRO medidas exactas — `largo(s)`, `byte(s, i)`, `char(n)`,
  `codigo(c)`; comparación byte-lexicográfica. Cliente 29º
  (`textos.aba`). 666 tests, VSIX 0.8.1, fuzz M49 ampliado.

## [0.8.0-m49] — 2026-12-03 (M49 — LA POSTCONDICIÓN)

- `ensures positivo(resultado)` — `resultado` liga al valor de retorno
  en la descarga (E0209 por call site con contraejemplo, E0211 estático
  sobre retornos no escalares); and/or/not verificados en los cuerpos
  de property; la CADENA entra como frontera (`CStr` parámetro);
  extensión VS Code con el LSP completo; FUZZING determinista
  (LCG 0xABAC0DE). 651 tests, VSIX 0.7.0.

## [0.7.0-m48] — 2026-11-27 (M48 — LAS TRES FRONTERAS)

- (1) La TRIVIA en el AST: el formatter conserva los comentarios `--` y
  es idempotente byte a byte sobre todo el corpus; (2) LSP con scopes
  reales (documentSymbol, semanticTokens con comment(16),
  documentHighlight, go-to-def a la ROM real); (3) `texto(e1, …) ->
  CStr` — composición de texto EXACTA, espejo Rust/C byte a byte.
  637 tests, recovery 16ª.

## [0.6.5-m47] — 2026-11-27 (M47 — INTERVALOS CON UNIDADES)

- El literal `a..b` porta la unidad; la anotación `intervalo[u]` es
  contrato en retorno/parámetros/let; el parámetro `intervalo` es de
  primera clase (IR/ABI/intérprete); `'lo/'hi/'width` proyectan con la
  unidad y la aritmética compone (m/s²·s² → m). Cliente 28º
  (`caida.aba`: d = ½·g·t² EXACTO con g y t medidos). Recovery 14ª.

## [0.6.4-m46] — 2026-12-02 (M46 — EL REGISTRO REMOTO)

- publish/fetch/list sobre directorio-remoto con índice determinista;
  versión INMUTABLE (PKG-E0403); el registro NO PUEDE MENTIR
  (PKG-E0404); el módulo descargado corre el MISMO pipeline verificado.
  Recovery 13ª.

## [0.6.3-m45] — 2026-12-02 (M45 — ERRPROP SIMBÓLICA)

- `f'deriv(p, v1, …, vn)` construye ∂f/∂p en compile-time (una fuente
  `abada-lang::deriv`); las sensibilidades de M37 salen del modelo y la
  u_ρ GUM se recompon. Recovery 12ª.

## [0.6.2-m44] — 2026-12-01 (M44 — LA SALIDA DE TEXTO)

- `print(e1, e2, …)` — sentencia de efecto con render EXACTO: intérprete
  y C emitido son ESPEJO (probado bit a bit con gcc). Recovery 11ª.

## [0.6.1-m43] — 2026-12-01 (M43 — INTERVALOS DE PRIMERA CLASE)

- `a..b` es un valor con kernels compartidos checker/interp/C.

## [0.6.0-m42] — 2026-12-01 (M42 — EL DEMO MAESTRO)

- `examples/fisico.aba` compone las SEIS robos del destilado de Lean en
  un solo programa. Las 6 robos: ENTREGADAS.

## [0.5.8-m41] — 2026-11-27 (M41 — MENSAJES-SUGERENCIA)

- Cada E0xxx sugiere una corrección CONCRETA (registro canónico por
  código, exhaustivo por construcción; la ayuda específica manda, la
  canónica entra siempre — también en `--diag=json`). El diagnóstico de
  Ábada es COMPLETO: código + span + contexto + notas + ayuda.

## [0.5.7-m40] — 2026-11-27 (M40 — LA FRONTERA EXACT↔APPROX)

- Dos puertas y una regla: `approx(e)` cruza con la unidad intacta,
  `exact_checked<P, F>` vuelve con un redondeo half_even y Err(E0702)
  honesto; la mezcla implícita es E0701; prueba diferencial Rust/C bit
  a bit con gcc. La promesa de ABADA-VS-LEAN §4: CUMPLIDA. Recovery 9ª.

## [0.5.6-m39] — 2026-11-27 (M39 — STD.ODE)

- RK4 con paso EXACTO sobre Decimal: cuatro redondeos declarados por
  paso; decaimiento con P(z) exacto; proyectil con cinemática exacta;
  armónico con el error del método DOCUMENTADO; el lazo `for` con
  genérico acotado hace `evoluciona<C>` demostrable. Recovery 8ª.

## [0.5.5-m38] — 2026-11-27 (M38 — STD.FIT)

- Mínimos cuadrados EXACTO sobre las sumas suficientes: la recta de
  calibración con s por la identidad de las sumas y u_m/u_b por errprop;
  el ajuste degenerado es Err(E0601), nunca un número inventado.
  Recovery 7ª.

## [0.5.4-m37] — 2026-11-27 (M37 — STD.ERRPROP)

- Propagación GUM por el modelo de medición: las sensibilidades de los
  modelos comunes en cuadratura exacta; ρ = 4.0000 ± 0.0050 g/cm³ todo
  exacto. Recovery 6ª.

## [0.5.3-m36] — 2026-11-27 (M36 — STD.PHYSICS)

- Constantes SI 2019 exactas por definición + propagación GUM exacta
  (`combinar2/3/4`); las constantes MEDIDAS viajan con su incertidumbre
  reportada, no fingida. Recovery 5ª.

## [0.5.2-m35] — 2026-11-27 (M35 — ABADA AUDIT)

- La superficie de confianza a lo `#print axioms` + watermark de
  assumes en `abada.lock`. Recovery 4ª.

## [0.5.1-m34] — 2026-11-27 (M34 — PROPERTY/ENSURES)

- El destilado de Lean: la propiedad se NOMBRA y el solver de intervalos
  es la única táctica — descarga automática en firma y call site con
  contraejemplo. Recovery 3ª.

## [0.5.0-m33] — 2026-11-27 (M33 — WORKSPACE 7 CRATES)

- Workspace profesional; la suite completa es la compuerta. Recovery
  2ª probada.

## [0.4.13-m32] — 2026-11-27 (M32 — MONTE CARLO REAL)

- Simulación con la LCG determinista al servicio del estadístico.

## [0.4.12-m31] — 2026-11-27 (M31 — PKG)

- Gestor de paquetes O-6: `abada.pkg` + `vendor/` + `abada.lock`
  (resolución FIRMADA por contenido — huella FNV-1a 64, entradas
  ordenadas: la misma entrada produce los MISMOS bytes SIEMPRE).
  El formato `abapkg-v1` queda definido aquí y se CONGELA en 1.0-rc.

## [0.4.11-m30] — 2026-11-27 (M30 — LEER_CSV)

- I/O de datos exactos desde CSV para el laboratorio real.

## [0.4.10-m29] — 2026-11-27 (M29 — LSP III)

- go-to-definition, references, rename honesto y formatter integrado.

## [0.4.9-m28] — 2026-11-27 (M28 — LSP II)

- Hover con tipos + cotas, semanticTokens, diagnóstico en vivo.

## [0.4.8-m27] — 2026-11-27 (M27 — LSP I)

- El servidor de lenguaje sobre el MISMO binario (sin servidores lite).

## [0.4.7-m26] — 2026-11-27 (M26 — FORMATTER CANÓNICO)

- `--fmt`: la forma canónica del código (más tarde idempotente, M48).

## [0.4.6-m25] — 2026-11-27 (M25 — IDENTIDAD DE INTERVALOS)

- Las identidades que el propagador respeta (afín, no ingenuo).

## [0.4.5-m24] — 2026-11-27 (M24 — STD.RANDOM)

- RNG determinista exacto (LCG) — aleatorio pero reproducible byte a
  byte.

## [0.4.4-m23] — 2026-11-27 (M23 — 'NROOT)

- La raíz n-ésima exacta con dominio demostrado.

## [0.4.3-m22] — 2026-11-27 (M22 — 'MOD EXACTO)

- El módulo Ada: el signo lo pone el divisor (O-4).

## [0.4.2-m21] — 2026-11-27 (M21 — MATRICES GENÉRICAS)

- `Matrix<1..R, 1..C, T>` con dims del solver y escritura en sitio.

## [0.4.1-m20] — 2026-11-27 (M20 — UNIDADES COMODÍN)

- Genéricos `[*]` ligados por llamada: los módulos polimórficos en
  unidades.

## [0.4.0-mvp] — 2026-11-27 (M0…M19 — EL MVP)

- Decimales exactos con presupuesto demostrado (E0102), unidades que no
  se mezclan (E0301), intervalos que propagan y PRECONDICIONES
  DEMOSTRADAS al compilar (E0601 `0 ∉ intervalo(divisor)` — nadie
  mainstream lo hace), división con política explícita, `sqrt` con
  exponentes pares, frontera C con ABI aplanado y catálogo de errores
  (M12), la stdlib escrita EN Ábada (M7–M9), `while` honesto con
  presupuesto (M15), `solve`/`inversa`/`jacobi` (M16+M19), la
  iteración y el álgebra lineal resolutivas.

---

*Los tags `abaco-v*` (renombre M51) conservan su nombre histórico; el
renombrado no reescribe la historia. Este CHANGELOG se formaliza en
v1.0.0-rc.1 desde la tradición del proyecto: cada hito ya documentó su
entrante en GOLDEN y los manifiestos de respaldo (la historia de los
tarballs es la fuente de verdad de las fechas).*
