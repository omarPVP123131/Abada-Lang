# Evaluación de madurez — Ábada v0.4 (post-M21, 2026-11-27)

**Pregunta:** ¿es ya un lenguaje matemático y científico especializado, o seguimos verde?

**Respuesta corta:** el NÚCLEO semántico ya es una rareza en su clase —
ningún lenguaje mainstream DEMUESTRA precondiciones al compilar. Como
HERRAMIENTA científica general sigue verde: puede **verificar y reducir**,
aún no puede **resolver ni iterar**. Esta evaluación es la brújula del
roadmap M15+.

## Lo que YA es de especializado (verde oscuro, con evidencia)

| Capacidad | Evidencia | ¿Quién más la tiene? |
|---|---|---|
| División con precondición DEMOSTRADA (0 ∉ intervalo) | `'div` exige demostración por intervalos o `checked` (E0601); cotas que ENCADENAN entre módulos (E0501) | Nadie mainstream (Ada/Julia/Fortran lo dejan al runtime) |
| Decimal exacto con presupuesto demostrado | D≤38 por `needed_digits` (E0102); redondeo normativo por modo; `'mod` Ada exacto | Ada Decimal (sin presupuesto demostrable) |
| Unidades compiladas + genéricos `[*]` ligados por llamada | E0301, álgebra de exponentes, `Approx64[*^k]` | F# units (sin demostraciones) |
| `sqrt` exige exponentes PARES de unidad | [m²]→[m] verificado; impar → E0402 | Nadie |
| Intervalo que CORRIGE firmas | el dot de `Decimal<6,2>` DICTA `Decimal<13,4>` (vector 83) | Nadie |
| Oráculo ↔ C99 bit a bit | 87 vectores golden; optimización como contrato (M5) | Raro fuera de proyectos formales |
| Frontera C que HABLA | ABI aplanado tipado + `abada_{mod}_error_message` con el catálogo (M12) | Nadie |
| Cero dependencias, 253 tests, stdlib escrita EN Ábada | R3 consumida por la propia ROM | — |

## Lo que sigue VERDE para "científico" (brechas reales)

1. **Iteración: RESUELTA (M15)** — `while` honesto con presupuesto y
   escritura `M[i,j] := x` (swaps en sitio). Jacobi, Gauss-Seidel,
   Newton: ya se pueden escribir.
2. **Álgebra lineal resolutiva: RESUELTA (M16+M19+M20+M21)** — `solve(A, b)`
   gaussiana + `inversa(A)` Gauss-Jordan + `jacobi(A)` AUTOVALORES +
   `jacobi_eigen(A)` AUTOVECTORES (ortogonales, pareo por posición con
   la diagonal) más `barrido_gs` de M23 (dominancia DEMOSTRADA sin
   checked). Matrices NO simétricas quedan fuera del alcance honesto.
3. **Math flotante: COMPLETA (M18)** — sqrt/exp/ln/sin/cos/tan/asin/acos/abs
   + atan2/pow/hypot (hypot con unidades homogéneas que COMPARTE).
   Falta: floor/ceil/round flotantes y constantes π/e como builtins (v0.5).
4. **sqrt EXACTO: RESUELTO (M17+M19)** — `'sqrt` y `'nroot(n)` correctamente
   redondeados DEMOSTRADOS por comparación entera (sin empates por
   paridad). Falta el intervalo como VALOR de primera clase (v0.5).
5. **Estadística de orden: RESUELTA (M17+M22)** — `mediana`/`minimo`/`maximo`
   en la ROM (selección con swaps M15 sobre copia M16) más `percentil`
   (nearest-rank, contrato en el tipo) y `moda` (rachas) de M22.
6. **I/O de datos y RNG: RESUELTOS Y CONSUMIDOS** — RNG: `std.random`
   (M24): LCG clásico ANSI C exacto, período completo 2^31 por
   Hull-Dobell, 'mod de forma exacta; el anfitrión de simulación ya lo
   CONSUME (M32: Monte Carlo real en simstat con semilla fija —
   reproducible bit a bit). I/O de ENTRADA: `leer_csv<D, F>("ruta", R, C)`
   (M30) — CSV exacto a mantisa/escala, sin exponente ni flotante,
   E0802 en runtime, los datos no fingen contratos (E0205). Falta la
   SALIDA de texto más allá de CStr (v0.5).
   `simstat` sigue fingeando azar con literales (pendiente de
   reescribir sobre std.random).
7. **Ecosistema: formatter (M26) + base de LSP (M27) ENTREGADOS** —
   `--fmt` canónico con el invariante parse∘fmt∘parse = parse probado
   sobre el corpus; `abada_checker lsp` publica diagnósticos E0xxx con
   rango, expone la forma canónica (formatting) y los símbolos sobre
   JSON-RPC 2.0/stdio, cero dependencias (`--emit-json`/`--diag=json`
   ya existían) y M28 añade hover (firmas resueltas + firma INFERIDA de
   lets sin anotación, con intervalo demostrado) y completions del
   module-scope, y M29 cierra la línea del editor: definition (con el
   orden de resolución del checker, saltando al archivo del hermano),
   documentHighlight y re-publicación por didChangeWatchedFiles, y M31
   entrega el GESTOR DE PAQUETES (O-6): abada.pkg + vendor
   content-addressed + abada.lock determinista, con la regla de linking
   extendida (imports resuelven contra vendor/), y M32 paga la deuda
   del corpus: simstat consume std.random (Monte Carlo real, semilla
   fija, reproducible bit a bit) con oráculos externos de anfitrión.
   Faltan: benchmarks contra producción.

## Veredicto por dimensión

| Dimensión | Estado |
|---|---|
| Semántica de Exact (decimal+unidades+demostraciones) | **Madura** — diferenciadora |
| IR/oráculo/backend C + corpus bit a bit | **Madura** |
| Frontera C (ABI + catálogo) | **Madura** |
| Biblioteca matemática | **Completa para su alcance** (M14 + M16 solve + M17 sqrt exacto/orden + M18 trig/atan2/pow/hypot) |
| Algoritmos iterativos | **Bloqueada** (M15 la destranca) |
| Álgebra lineal resolutiva | **Resuelta** (M16: `solve` exacta con Result) |
| Ecosistema/tooling | **Presente** (formatter M26 · LSP M27–29 · paquetes M31 · emit-json/bench) |

## Roadmap propuesto (de verde a herramienta)

- **M15 ✓ — iteración honesta** (entregada): `while` con presupuesto
  registrado en el manifiesto (obligación de terminación — E0710) +
  asignación a elementos `M[i,j] := x`.
- **M16 ✓ — std.linalg exacta** (entregada): `solve(A, b)` gaussiana
  con `checked('div)` (singular → Err(E0601), Result<Matrix> de
  primera clase). La dominancia diagonal DEMOSTRADA → sin checked
  llegó en M23 (`barrido_gs`).
- **M17 ✓ — sqrt exacto + orden** (entregada): `x'sqrt(F, modo)`
  correctamente redondeado DEMOSTRADO por comparación entera (r²+r);
  `mediana`/`minimo`/`maximo` en la ROM. Pendiente: raíz N-ésima,
  intervalo como valor de primera clase (v0.5).
- **M18 ✓ — math flotante completa + tooling** (entregada):
  `tan/asin/acos/atan2/pow/hypot` (MathFn2 con unidades homogéneas en
  hypot), `--emit-json` y `--bench`.
- **M19 ✓ — raíz N-ésima + inversa** (entregada): `'nroot(n, F, modo)`
  con el umbral generalizado por PARIDAD (sin empates), `inversa` en
  std.linalg con cruce contra solve, y el fix P3-Mul (literal
  coeficiente).
- **MVP v0.4.0 ✓** (declarado en M19): 21 commits, paquete y Drive.
- **M20 ✓ — autovalores por Jacobi cíclico** (entregada, primer hito
  post-MVP bajo la regla commits+paquete+Drive): `std.linalg.jacobi`
  con rotaciones construidas por 'sqrt exacta (M17); diagonal intacta
  por guard; traza preservada EXACTA.
- **M21 ✓ — autovectores** (entregada): `jacobi_eigen` acumula las
  rotaciones (V = I con el truco de inversa; V ← V·J); ortonormalidad
  verificada EXACTA; pareo por posición con jacobi. Pendiente:
  I/O de datos y RNG (v0.5+).

- **M22 ✓ — percentiles y moda** (entregada): `percentil` nearest-rank
  con contrato en el TIPO (E0501 en la llamada) y `moda` por rachas
  (primer modal en empates); 'div MODE-AWARE en el checker (espejo de
  'sqrt) y coerción runtime Int↔Dec. Pendiente: I/O de datos y RNG
  (v0.5+).

- **M23 ✓ — dominancia diagonal demostrada** (entregada):
  `barrido_gs` — la división SIN checked cuando el TIPO demuestra el
  divisor (partición D + F con where-tipos: d ≥ 10 > 8 ≥ Σ|f|, C ≤ 8);
  la cota where sobrevive al acceso a elemento (contraste E0601 con
  divisor plano); el barrido CONTRAE el intervalo (el tipo del retorno
  es el punto fijo).

- **M24 ✓ — RNG determinista exacto** (entregada): `std.random`
  (LCG clásico ANSI C, período completo 2^31 por Hull-Dobell;
  'mod de FORMA EXACTA en el checker — dado/moneda/azar_pct/
  uniformo01 con rangos where demostrados; semilla reproducible).
  La mitad RNG de "I/O datos + RNG" queda servida; falta la I/O de
  datos estructurada (v0.5).

- **M25 ✓ — identidad de expresiones** (entregada): el intervalo
  rastrea al mismo identificador (x − x = 0; x·x = x² ≥ 0; v ∘ v;
  dot(v, v) ≥ 0) — los workarounds 'abs de M17/M20 JUBILADOS y la
  demostración Σv² ≥ 0 es PURA (contratos where no-negativos
  demostrados, no documentados). Sound: la identidad no se presume
  para nombres distintos. Pendiente: I/O de datos estructurada,
  intervalo como valor de 1ª clase (v0.5).

- **M26 ✓ — formateador canónico** (entregada): `--fmt` con el
  INVARIANTE parse∘fmt∘parse = parse + idempotencia sobre el corpus
  COMPLETO (20 archivos); paréntesis re-derivados por precedencia con
  niveles reales; comentarios fuera del AST (limitación honesta v0.5).
  Pendiente: I/O de datos estructurada, intervalo 1ª clase, gestor de
  paquetes (O-6) (v0.5).

- **M27 ✓ — base de LSP** (entregada): `abada_checker lsp` — JSON-RPC
  2.0 sobre stdio SIN dependencias; publishDiagnostics (E0xxx con rango
  LSP 0-based, principal en memoria vía clausura_de, deps de disco,
  std.* de ROM), textDocument/formatting = la forma canónica M26 como
  TextEdit de documento completo, documentSymbol de funciones; sync
  FULL y didChange re-publica.

- **M28 ✓ — hover + completions** (entregada): hover con la firma
  COMPLETA (local/ROM con genéricos y origen), la firma inferida de
  lets sin anotación (dígitos/escala/unidades/intervalo — vía el mismo
  FnCtx del checker), params/types/units/consts y ayuda de keywords;
  completions del module-scope (ROM incluida) + gramática.

- **M29 ✓ — definición + resaltado + watch** (entregada): definition
  con el orden de resolución del checker (binding local → fn local →
  fn del hermano EN SU ARCHIVO → type/unit/const → null para la ROM),
  el rango es el token del nombre; documentHighlight léxico (kind 1,
  honesto); didChangeWatchedFiles re-publica lo abierto (la clausura se
  re-descubre del disco). La línea del editor del marquee v0.5 queda
  COMPLETA (restan scopes de referencia reales para highlight semántico
  y go-to-def de la ROM, v0.5).

- **M30 ✓ — I/O de datos estructurada** (entregada): `leer_csv<D, F>`
  builtin en los tres niveles; CSV exacto a mantisa/escala (sin
  exponente, sin flotante); ruta/dims constantes; intervalo = presupuesto
  completo (E0205 si la anotación finge); E0802 datos externos en
  runtime; backend C espejo (M11 compila el C emitido). Pendiente:
  SALIDA de texto (v0.5).

- **M31 ✓ — gestor de paquetes (O-6)** (entregada): abada.pkg +
  vendor/ content-addressed (FNV-1a 64) + abada.lock determinista;
  pkg init/install/verify con errores PKG-E0100…E0300; la regla de
  linking extendida (import sin hermano → vendor/<nombre>.aba por
  walk-up, los vendidos participan de la clausura y el LSP hereda);
  el main sin hermano verifica por vendor (oráculo 5.00 exacto).
  Pendiente: registro remoto (hoy solo vendor local) (v0.5).

- **M32 ✓ — simstat sobre std.random** (entregada): Monte Carlo real
  con semilla fija (uniformes16 EXACTOS, media f64 del anfitrión
  0.5528004550000001, estima_pi = 3.25 exacto), reproducible bit a
  bit; el check de corpus migrado a PROYECTO; gcc cazó el bug de
  llamadas 0-params en C. Pendiente: simulaciones con más estados
  (bucles sobre generic bounds ya existen — el despliegue es una
  decisión del corpus, no del lenguaje).

- **M33 ✓ — refactor arquitectónico** (entregada): workspace de 7
  crates con capas unidireccionales (domain → lang → syntax → app →
  ir/tools → facade), la API pública y la suite intactas (439/439);
  tres fugas de capa históricas expuestas y corregidas; README +
  ARQUITECTURA + ABADA-VS-LEAN. La comparación con Lean queda fijada:
  complementarios — Lean demuestra teoremas ∀ interactivamente; Ábada
  verifica programas cuantitativos automáticamente y ejecuta exacto.

- **M34 ✓ — property/ensures (el destilado de Lean)** (entregada): la
  propiedad se NOMBRA y el solver de intervalos es la táctica — descarga
  automática en la firma y en cada call site (instancia posicional),
  E0209 con contraejemplo exacto, contratos que cruzan módulos.
  Pendiente v0.5+: postcondiciones sobre el RETORNO (identificar el
  valor devuelto en la propiedad), propiedades exportables con el
  paquete, and/or en cuerpos (una comparación por propiedad hoy —
  varias ensures compensan).

- **M35 ✓ — abada audit + watermark** (entregada): la superficie de
  confianza consultable (huella del kernel EMBEBIDA en el binario,
  contratos, assumes por nombre y línea, estrategias, externals, rng;
  --prove descarga antes de reportar) y la honestidad en la cadena de
  suministro (pkg install firma las obligaciones del vendido en
  abada.lock; pkg verify las reporta). Pendiente v0.5+: audit --json
  para CI y export de la huella del kernel a un canal público.

- **M36 ✓ — std.physics (la lección mathlib, parte 1)** (entregada):
  constantes definidoras del SI EXACTAS (c·e·k_B·N_A; h escalada a yJ·s
  con la decisión documentada), CODATA con incertidumbre reportada como
  cifra declarada, propagación GUM por RSS exacta ('sqrt) con el
  oráculo Pitágoras. Pendiente v0.5+ (parte 2): errprop simbólico
  (parciales ∂f/∂x en Exact), std.fit (mínimos cuadrados exactos),
  std.ode (RK4 con paso exacto), unidades cruzando módulos.

- **M37 ✓ — std.errprop (la parte 2, por recetas)** (entregada): las
  sensibilidades de los modelos comunes como ROM exacta (combinar_c2/c3,
  por_k, rel2, potencia — GUM §5.1.2 evaluadas en el punto) con el
  workbench densidad ρ = 4.0000 ± 0.0050 g/cm³ todo exacto. La variante
  SIMBÓLICA pura (∂f/∂x computado del IR) queda pendiente: requiere
  funciones como valores o reflexión del AST en runtime — el modelo
  actual (recetas + cᵢ evaluadas) cubre el flujo GUM completo.

- **M38 ✓ — std.fit (el metrologista, por recetas sobre las sumas)** (entregada):
  la recta de calibración y = m·x + b como ROM exacta sobre las sumas
  suficientes — pendiente/intercepto con firma común, s por la identidad de las
  sumas (SSE = Syy_c − Sxy_c²/Sxx_c, sin residuales encadenados) y u_m/u_b por
  errprop; el workbench calibracion recupera la física (R₀ = 100 Ω, 0.4 Ω/°C,
  s = 5) con √1.69 = 1.3 exacto y evalúa la ecuación calibrada EN UNIDADES
  verificadas (R(25 °C) = 110.00000 Ω). El ajuste degenerado es Err(E0601).
  Pendiente v0.5+ (física): errprop SIMBÓLICO puro (∂f/∂x del IR), std.ode
  (RK4 con paso exacto), std.fit no lineal (Newton exacto), unidades cruzando
  módulos.

- **M39 ✓ — std.ode (la dinámica, RK4 de paso exacto)** (entregada): la
  novena ROM con Runge-Kutta clásico sobre Decimal y CUATRO redondeos
  declarados por paso ('div(2, 12), 'round(12) de Σk, 'div(6, 12), checked de
  dominio); decaimiento con P(z) EXACTO (RK4 = polinomio grado 4 sin error),
  proyectil con CINEMÁTICA EXACTA, armónico con el error del método
  DOCUMENTADO (Δ ≈ 8.9e-8 vs cos); los negativos DEMUESTRAN el teorema del
  crecimiento (E0501) y el presupuesto D_a + D_b (E0102 con D=26 → Estado
  D=20); el lazo `for` con genérico acotado hace evoluciona<C> demostrable.
  Pendiente v0.5+ (física): errprop SIMBÓLICO puro (∂f/∂x del IR — funciones
  como valores), sistemas rígidos (pasos adaptativos), std.fit no lineal
  (Newton exacto), unidades cruzando módulos del stdlib.

- **M40 ✓ — la frontera única Exact↔Approx (§4 del destilado)** (entregada):
  dos puertas y una regla, formalizadas y probadas end-to-end — approx(e)
  cruza con la unidad intacta, exact_checked<P, F> vuelve con un redondeo
  half_even y Err(E0702) honesto para NaN/∞/desborde, y la mezcla implícita
  es E0701; el workbench puente porta los oráculos IEEE deterministas (π por
  atan2, sin(π/6) → 0.500000000, el péndulo con unidades cruzando el puente)
  y la prueba diferencial Rust/C corre el C emitido con gcc comparando la
  mantisa bit a bit. La promesa de ABADA-VS-LEAN §4 está CUMPLIDA.
  Pendiente v0.5+ (marquee): mensajes-sugerencia §5 (cada E0xxx sugiere la
  corrección), intervalo 1ª clase, salida de texto, registro remoto de
  paquetes; física: errprop simbólico puro, sistemas rígidos, fit no lineal.

- **M41 ✓ — mensajes-sugerencia (§5 del destilado, el marquee)** (entregada):
  el registro canónico DiagCode::sugerencia() da una corrección CONCRETA a
  cada uno de los 24 códigos (exhaustivo por construcción); el render la usa
  como respaldo cuando el sitio no aportó .help — la específica manda, la
  canónica entra siempre, también en --diag=json — y una sola mecánica cubre
  los ~220 sitios sin tocarlos. El corpus negativo ×21 familias afirma
  código + ayuda por CLI. El diagnóstico de Ábada es ahora COMPLETO:
  código estable + span + contexto + notas + ayuda. La promesa de
  ABADA-VS-LEAN §5 está CUMPLIDA. Pendiente v0.5+ (marquee restante):
  intervalo 1ª clase, salida de texto, registro remoto de paquetes;
  física: errprop simbólico puro, sistemas rígidos, fit no lineal.

- **M42 ✓ — el demo maestro (v0.6.0, la consolidación)** (entregada): las
  seis lecciones del destilado de Lean en UN solo programa — fisico.aba
  compone cuatro ROM, la propiedad §1 en la firma, la medición §3b, la
  recta §3c, la dinámica §3d y el péndulo §4 con unidades cruzando la
  frontera; §5 demostrado en vivo (la ayuda específica manda). Las 6 robos
  de la pregunta fundacional: ENTREGADAS. Pendiente (marquee técnico):
  intervalo 1ª clase, salida de texto, registro remoto de paquetes;
  física: errprop simbólico puro, sistemas rígidos, fit no lineal.

## El destilado de Lean: LAS SEIS ROBOS — ENTREGADAS (v0.6.0)

| Lección | Hito | Promesa cumplida |
|---|---|---|
| §1 property/ensures | M34 | la propiedad se NOMBRA y el solver la descarga en firma y call site |
| §2 abada audit | M35 | la superficie de confianza + watermark en el lock |
| §3 mathlib | M36–M39 | constantes SI exactas, GUM por modelo, ajuste de la recta, RK4 — TODO exacto |
| §4 Exact↔Approx | M40 | la frontera única con Err honesto y diferencial bit a bit |
| §5 mensajes-sugerencia | M41 | cada E0xxx llega con su corrección |
| el físico completo | M42 | las seis en un solo programa |

- **M43 ✓ — intervalos de primera clase (v0.6.1)** (entregada): `a..b` es
  un valor del universo Exact — aritmética hacia afuera, membresía y
  contención con `in`, proyecciones 'lo/'hi/'width, la división con escala
  explícita `r1'div(r2, F)` (la hermana intervalar de 'div: la pérdida
  NUNCA es implícita) y el retorno `-> intervalo` con ABI C `aba_iv`.
  Kernels compartidos entre checker, intérprete y C emitido.
- **M44 ✓ — salida de texto (v0.6.2)** (entregada): `print(e1, e2, …);` es
  una sentencia de efecto con render EXACTO — el texto no puede mentir
  porque comparte UNA sola semántica con el cálculo (intérprete y C
  emitido son espejo, probado bit a bit con gcc). El formatter re-escapa
  cadenas y fmt∘fmt es idempotente; la prueba diferencial corrigió un bug
  latente M43 en la emisión C de intervalos. Pendiente (marquee técnico):
  errprop simbólico puro, intervalos CON unidades y como parámetro,
  registro remoto de paquetes.
- **M45 ✓ — errprop simbólica pura (v0.6.3)** (entregada): el nombre de una
  función local es un VALOR — `f'deriv(p, v1, …, vn)` construye ∂f/∂p en
  compile-time por reglas algebraicas EXACTAS (d(a·b) = da·b + a·db; el
  cociente hereda la 'div(F, modo) del modelo; los ceros y unos heredan
  unidades por cociente de términos — teorema de construcción) con UNA
  fuente (abada-lang::deriv) para checker, intérprete y C emitido; las
  sensibilidades de M37 (c_m = 0.0200, c_V = −0.0800) SALEN del modelo
  ρ = m/V y la u_ρ GUM = 0.0050 se recompon con ellas; familia negativa
  E0806/E0807/E0808 y prueba diferencial gcc con las mismas mantisas.
  Pendiente (marquee técnico): intervalos CON unidades y como parámetro,
  registro remoto de paquetes.
- **M46 ✓ — registro remoto de paquetes (v0.6.4)** (entregada): la capa
  que faltaba sobre el gestor M31 — un DIRECTORIO como remoto (cero
  dependencias) con índice determinista y artefacto abapkg-v1 que viaja
  con el fuente y la cadena de suministro; la versión es INMUTABLE
  (PKG-E0403) y el registro NO PUEDE MENTIR (contenido re-hacheado contra
  el índice, PKG-E0404); pkg fetch firma la procedencia en el lock
  (`registry:<n>@<v>`) y el módulo descargado corre el MISMO pipeline
  verificado (--exec end-to-end). Pendiente (marquee técnico): intervalos
  CON unidades y como parámetro.
- **M47 ✓ — intervalos CON unidades y como parámetro (v0.6.5)** (entregada):
  el marquee pendiente desde M43 — el literal `a..b` PORTA la unidad común
  de sus extremos (E0301 si divergen); la anotación `intervalo[u]` es
  CONTRATO en retorno, parámetros y let anotado (con adopción flex del
  literal desnudo, espejo de Decimal); el parámetro `intervalo` es de
  primera clase (Shape::Iv en el IR, `aba_iv` en el ABI C, frame en el
  intérprete); `'lo`/`'hi`/`'width` proyectan CON la unidad, Neg la
  preserva y Mul/`'div` COMONEN unidades (m/s²·s² → m); la membresía `in`
  respeta el contrato. Statics M43 kind-only intactos. Cliente caida.aba
  (28º): d = ½·g·t² exacto [19.5800000, 30.6562500] m. Sin pendientes
  técnicas marquee.
- **M48 ✓ — las TRES fronteras de arquitectura §6 (v0.7.0)** (entregada):
  (1) la trivia del lexer en el AST — el formatter canónico CONSERVA los
  comentarios `--` (banner, notas antes de cada decl, trailing de línea)
  y es idempotente byte a byte sobre TODO el corpus; el AST porta spans de
  module/unit/type/const; (2) el LSP con scopes de referencia reales —
  documentSymbol completo, semanticTokens/full con la leyenda estable que
  INCLUYE comment (16), documentHighlight por scope (no cruza funciones),
  go-to-def de la ROM al archivo real `stdlib/*.aba`; (3) `texto(e1, …)`
  — composición de texto EXACTA de frontera (CStr) con el render de M44,
  espejo Rust/C byte a byte (anillo de buffers 256×1 KB para el texto
  anidado), flotante Approx → E9990 honesto. 637 tests (m48 añade 10),
  humo 28/28. Las fronteras §6 de ARQUITECTURA quedan TODAS cerradas.
- **M49 ✓ — postcondición + cadena param + VSIX + fuzz (v0.8.0)** (entregada):
  (1) `ensures positivo(resultado)` — la postcondición del destilado de
  Lean: `resultado` liga al RETORNO en la descarga (E0209 por call site
  con contraejemplo; E0211 estático sobre retornos no escalares); and/or/
  not verificados en los cuerpos de property (E0208 relajado, E0902 sin
  coerción, OR sound); (2) CStr como PARÁMETRO — passthrough exacto
  `const char *`, espejo gcc byte a byte; (3) la extensión VS Code
  (abaco-lang-0.7.0.vsix) empaqueta el LSP completo; (4) FUZZING
  determinista (m49f: no panic ×3000 bytes arbitrarios + truncamientos;
  idempotencia del formatter en el corpus fuzzeado) y bench del oráculo
  en la suite. 651 tests (m49 añade 14), humo 28/28.
- **M50 ✓ — char + strings: el texto exacto se puede medir (v0.8.1)** (entregada):
  (1) `Char` — UN byte exacto de frontera: literal `#a` (solo ASCII, NUL
  prohibido — strlen/strcmp de C son el espejo EXACTO), ABI `unsigned
  char`, no-aritmético con puente EXPLÍCITO codigo()/char(); (2) cuatro
  medidas exactas — `largo` (bytes honestos, [n,n] estático con literal),
  `byte` (base 1, E0403 estático con literal), `char` (E0903), `codigo`
  (intervalo [0,255] DEMOSTRADO que descarga postcondiciones M49); (3)
  comparación byte-lexicográfica sin mezclas; (4) `texto()` acepta Char;
  `examples/textos.aba` es el 29º cliente con oráculos línea por línea y
  espejo gcc. 666 tests (m50 añade 15), humo 29/29.
- **M51 ✓ — el renombre: Ábaco → Ábada (v0.8.2)** (entregada): identidad,
  no semántica — mismo `.aba`, mismo ABI `aba_*`, mismos vectores (`Ábada`
  = 6 bytes UTF-8 igual que `Ábaco`); criterio de adopción: el nombre con
  MENOS colisiones en software (búsqueda web: Abax = cotizada noruega,
  Abaris = SaaS + consultoras, Abacum = FP&A Series B; ábada = nadie);
  crates `abada-*`, binario `abada_checker`, VSIX `abada-lang-0.8.2`,
  paquetes `abada.pkg`/`abada.lock`, id LSP `abada`; la historia de
  artefactos no se reescribe. 666 tests (m51 añade 0), humo 29/29.
- **M52 ✓ — el contrato viaja (v0.9.0)** (entregada): el paquete registra
  su contrato (props/ensures/assume) en el índice y la inmutabilidad de
  la versión se extiende al contrato (PKG-E0405); el call site del
  consumidor descarga la postcondición del paquete (E0209 con
  contraejemplo cross-module); PKG-E0402 para contratos a medias;
  índice legado honesto. O-6 completo (pin exacto de versión ya era
  M46 + contrato inmutable ahora). CI en 3 OS + release automática por
  tag; guard cc honesto en m11–m17 (portabilidad). 680 tests (m52 añade
  14), humo 29/29. El CI REAL (16 corridas hasta el verde) destapó y
  arregló 9 clases de no-portabilidad (carreras temp, CRLF de checkout,
  CRT \r\n, URIs LSP, paths en .aba/JSON, empaquetado) — la suite corre
  COMPLETA y verde en Linux, macOS y Windows y la release v0.9.0-m52
  salió automática con los tres binarios. Pendiente v1.0: O-7 cotas
  inline, std.physics marquee, decisión UTF-8, freeze de gramática — el
  ciclo en docs/CAMINO-1.0.md.
- **M53 ✓ — cotas inline en la firma, O-7 (v0.9.1)** (entregada): la cota
  `where` vale inline en parámetros/retorno/elemento de Matrix; certificada
  con 18 tests (firma pura DEMOSTRADA, nota honesta de obligación, E0501
  en llamador con rango del destino, retorno como contrato, Matrix,
  pkg cross-module, hover con la cota — show() O-7, fmt idempotente,
  E0201 invertida). 698 tests. Pendiente v1.0: std.physics marquee,
  decisión UTF-8, freeze de gramática — el ciclo en docs/CAMINO-1.0.md.
- **M54 ✓ — sistemas rígidos + ajuste no lineal (v0.9.2)** (entregada):
  la familia IMPLÍCITA de std.ode (Euler hacia atrás en forma cerrada
  exacta: den = 1+k·h ≥ 1 DEMOSTRADO por intervalo — A-estable POR TIPO;
  el sistema 2×2 de dos tanques por Cramer exacto con det en checked y
  el total CONSERVADO; pasos adaptativos con el estimador de paso doble
  EXACTO y presupuesto acotado demostrable) y el ajuste NO LINEAL de
  std.fit (Michaelis-Menten resuelta en forma cerrada por eliminación
  por cociente: cero iteraciones, colineales → E0601, df = 0 declarado).
  EL PAR DE ESTABILIDAD: a z=4 el RK4 multiplica ×5 y evoluciona<12> es
  Err(E0501) mientras el implícito divide ÷5 y evoluciona_implicita<12>
  = 0.000000409600 EXACTO. 21 tests (m54). 719 tests, humo 31/31.
  Pendiente v1.0: decisión UTF-8, freeze de gramática — el ciclo en
  docs/CAMINO-1.0.md.
- **M55 ✓ — la decisión UTF-8: el byte indivisible para siempre (v0.9.3)**
  (entregada): NO es un feature — la frontera de identidad CONGELADA.
  `Char` = 1 byte (0..255) para siempre; las cadenas SON UTF-8; el
  lenguaje NUNCA segmenta grafemas ni decodifica UTF-8 (la segmentación
  es biblioteca del usuario vía paquetes sobre byte(s, i), jamás el
  núcleo ni la ROM). Contrato: RFC-0002 §3.10 (v0.3.51). Los invariantes
  los vigila m55 — incluido el propio RFC — y el humo completo (32
  clientes) quedó hard-lockeado en la suite. Cliente 32º: utf8.aba (la
  frontera como documento ejecutable). 13 tests (m55). 732 tests.
  Pendiente v1.0: freeze de gramática (RFC-0003 v1.0), CHANGELOG,
  marketplace, logo, rc — el ciclo en docs/CAMINO-1.0.md.
- **M56 ✓ — el congelamiento (v1.0.0-rc.1)** (entregada): la rc del 1.0.
  RFC-0003 CONGELADA (la EBNF es contrato; cambio posterior = RFC de
  compatibilidad), RFC-0002 ESTABLE (los E0xxx/E9xxx son API pública
  prometida; abapkg-v1 congelado), CHANGELOG.md canónico (38 secciones,
  una por tag), TUTORIAL-5-minutos, el logo de la bestia
  (docs/logo-abada.png) y la batería m56 que VIGILA el freeze (la
  versión en compile-time incluida). Cambios de producto: NINGUNO —
  solo la versión. 739 tests, 0 warnings, humo 32/32. Reloj de la rc:
  2 semanas de CI en 3 OS. Pendiente para v1.0.0: marketplace,
  recovery del tarball final, Drive ⭐ 40.
