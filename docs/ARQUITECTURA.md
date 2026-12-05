# Arquitectura de Ábada

Documento de referencia de la arquitectura (M33). Para la semántica del
lenguaje, RFC-0002; para la gramática, RFC-0003; para los oráculos,
GOLDEN-CORPUS; para el balance de madurez, EVALUACION-MADUREZ.

---

## 1. Principios

1. **Cero dependencias externas.** Toda la cadena (lexer, checker, IR,
   intérprete, backend C99, LSP, gestor de paquetes) compila con la
   biblioteca estándar. El JSON es propio (RFC 8259 mínimo), el hash del
   vendor es FNV-1a 64, la RNG es un LCG documentado. La confianza no se
   delega: se lee.
2. **La exactitud primero.** El universo por defecto es el decimal exacto
   (`Decimal<P, F>`, mantisa `i128`, presupuesto de 38 dígitos). El
   IEEE-754 existe como universo SEPARADO y declarado (`Approx32/64`);
   la mezcla implícita es un error (E0701) y las fronteras
   `approx()` / `exact_checked<P, F>` son explícitas y únicas.
3. **El redondeo nunca es silencioso.** Estrechar escala exige `'round`
   explícito (E0203); las conversiones exactas quedan registradas en el
   manifiesto de compilación; `checked(...)` convierte la posibilidad de
   error en un valor `Result`.
4. **El diagnóstico es el producto.** Código estable, span real del lexer,
   contexto jerárquico, notas con los valores que el solver conocía, ayuda
   de corrección. Un "no" sin contraejemplo es un bug del checker.
5. **Lo que no está demostrado no se presume.** Los intervalos son sound
   y shallow (la identidad M25 no se presume entre nombres distintos);
   los datos externos cargan el presupuesto COMPLETO (no fingen
   contratos, E0205); la RNG es determinista con semilla fija.

## 2. Los crates y sus dependencias

```text
                abada-domain  (hoja: álgebras puras)
                   ↑        ↑
              abada-lang   (AST + fmt canónico)
                   ↑
              abada-syntax (lexer + parser)
                   ↑
              abada-app    (env → infer → assign → check → link → stdlib)
                ↑    ↑           ↑
           abada-ir  │      abada-tools (lsp · pkg · corpus)
           (SSA, interp,  │
            backend C99)  │
                ↑         ↑
              abada_checker (facade + CLI) ── depende de TODOS
```

| Crate | Contiene | Depende de | Prohibido usar |
|---|---|---|---|
| `abada-domain` | `decimal`, `interval`, `units`, `dims`, `diag` (E0xxx + `Span`), `json`, `rmode` | — | todo |
| `abada-lang` | `ast` (Module/Stmt/Expr), `fmt` (forma canónica) | domain | syntax, app, ir |
| `abada-syntax` | `lexer` (Tok/Kw/Op + spans), `parser` (EBNF §5), `parse_module` | domain, lang | app, ir |
| `abada-app` | `env`, `infer`, `assign`, `check`, `link` (hermanos + vendor), `stdlib` (ROM) | domain, lang, syntax | ir |
| `abada-ir` | `kernel` (núcleo exacto Rust/C), `lower`, `opt`, `interp`, `backend_c`, `link` (fusión), `mem`, `json` | domain, lang, app | syntax, tools |
| `abada-tools` | `lsp` (M27–29), `pkg` (O-6), `corpus` (M0) | domain, lang, syntax, app | ir |
| `abada_checker` | facade (`pub use` bajo nombres históricos) + CLI | todos | — |

**Contrato de capas:** las flechas jamás se cruzan al revés. El refactor
M33 lo hizo EJECUTABLE (un crate no puede usar lo que no declara) y
exhibió tres fugas históricas que se corrigieron en el momento:

* `RMode` (modos de redondeo §3.5) vivía en `ir/kernel` y lo usaba el
  dominio → movido a `abada_domain::rmode` (el IR re-exporta).
* `fmt_val` (presentación del exacto) vivía en `app/infer` y la usaba el
  lexer → movida a `abada_domain::decimal` (infer re-exporta).
* `parse_module` vivía en `syntax/mod.rs` → ahora es el punto de entrada
  documentado de `abada_syntax`.

## 3. El pipeline (de la fuente al binario)

```text
  fuente .aba
     │  lexer        tokens con Span(1-based), comentarios --, literales con _
     ▼
  parser (EBNF)  →  Module (AST con spans)          abada-syntax
     │
     ├─→ fmt_module → forma canónica                 abada-lang  (--fmt, LSP formatting)
     │     INVARIANTE: parse∘fmt∘parse = parse + idempotencia
     │
     ▼
  link::discover    clausura de imports:
     │                hermano directo → vendor/<nombre>.aba (walk-up ≤ 4, M31)
     │                std.* → ROM embebida (include_str!)
     ▼
  Env::build + inject_external   firmas exportadas de las deps   abada-app
     │
     ▼
  check_project     por función: infer (intervalos + unidades + dims)
     │              → assign (§3.7: unidades → universo → escala → rango)
     │              → manifiesto ('round/'div/checked) + obligaciones assume
     │  salida: CheckOutcome { ok, diags: Vec<Diagnostic>, notes, assumes }
     │
     ▼
  lower_module      AST verificado → IR SSA (formas φ, nombres {mod}.{fn})   abada-ir
     │
     ├─→ opt         plegado constante + copy-prop (idempotente)
     ├─→ interp      oráculos exactos (--exec) — RtErr solo si el checker falló
     ├─→ backend_c   C99 Zero-Heap: arenas estáticas (E0801), ABI documentada,
     │               núcleo espejo de kernel.rs (prueba diferencial con gcc)
     └─→ json        --emit-json
```

## 4. Decisiones de diseño clave

* **El presupuesto de dígitos vive en el TIPO.** `Decimal<8, 3>` significa
  "cabe en 8 dígitos totales"; la inferencia lleva el presupuesto por
  expresión y `+1` de acarreo (`x + x` con x de 8 dígitos es de 9). La
  anotación que difiere de la inferencia es E0205: lo que el compilador
  sabe no se reescribe.
* **La stdlib es una ROM.** `std.*` viaja embebido (`include_str!`): el
  binario único no busca en disco, y `definition` del LSP devuelve null
  honestamente — la única definición alcanzable de la ROM es la firma del
  hover.
* **El formatter re-deriva paréntesis.** El AST no los guarda: el emisor
  calcula el nivel REAL de cada subexpresión (or 1 … atom 9) y el padre
  envuelve cuando el nivel exigido por su posición lo pide. El primer
  intento (nivel como parámetro fijo) cambiaba el significado — los E0203
  del humo lo cazaron.
* **El LSP no dice nada nuevo.** Publica los diagnósticos del checker con
  el span convertido a rango LSP (0-based); el hover muestra la firma
  INFERIDA con el MISMO `FnCtx` del checker; la re-publicación por
  `didChangeWatchedFiles` re-descubre la clausura del DISCO en cada pase.
* **El vendor es content-addressed.** `abada.lock` firma el contenido
  (FNV-1a 64) ordenado por nombre (BTreeMap): reproducible byte a byte;
  `pkg verify` re-computa y compara — PKG-E0200 con ambas huellas si el
  vendido fue manipulado.
* **El CSV entra exacto o no entra.** Parser de celdas
  `[+|-] dígitos [. dígitos]` SIN exponente, espejo en intérprete y C
  emitido; el resultado carga el intervalo completo (E0205 si la
  anotación finge) y el archivo que no cuadra es E0802 con contraejemplo.
* **La prueba diferencial es el fusible.** gcc compila el C emitido en la
  suite (M11) y se compara bit a bit con el intérprete — cazó la
  violación de `const` de M30 y el `fn(, b0)` de llamadas 0-params de M32.

* **El audit es la superficie de confianza (M35).** `--audit` consulta el
  manifiesto y da veredicto (CONFIANZA COMPLETA / OBLIGACIONES DECLARADAS /
  FALLA): la huella FNV-1a 64 de kernel.rs y backend_c.rs viaja EMBEBIDA en
  el binario (`include_str!` — el binario porta la huella de lo que compiló),
  los contratos/assumes/estrategias/externals/rng quedan por nombre, y
  `--prove` intenta la descarga antes de reportar. El lock de paquetes firma
  las obligaciones `assume` del vendido (count + digest FNV + muestra): la
  honestidad viaja en la cadena de suministro.

## 5. Testing

* **666 tests** en el workspace: unittests inline por crate (50) + las
  baterías de aceptación `tests/m0.rs … m49.rs` (601) contra el binario
  real y la lib — incluido el FUZZING determinista (m49f: LCG semilla
  fija, bytes arbitrarios y truncamientos token a token → NO PANIC, y la
  idempotencia del formatter también sobre el corpus fuzzeado).
* **Humo:** los 28 clientes de `examples/` deben verificar (`[OK]`) en
  cada cierre de hito.
* **Oráculos externos:** GOLDEN-CORPUS documenta el valor esperado y de
  dónde sale (python/f64 del anfitrión para el universo Approx; aritmética
  de mantisas para el Exact).
* **Negativa con código:** cada hito demuestra errores E0xxx con span y
  contraejemplo — la suite incluye casos que DEBEN fallar.

## 6. Fronteras de extensión (v0.5+)

* (TODAS CERRADAS en M48: la trivia del lexer en el AST — comentarios `--`
  en el formatter canónico idempotente byte a byte + spans de
  module/unit/type/const; los scopes de referencia reales en el LSP —
  documentSymbol completo, semanticTokens con leyenda que INCLUYE comment,
  documentHighlight por scope, go-to-def de la ROM al archivo real
  `stdlib/*.aba`; y `texto(e1, …)` — composición de texto EXACTA de
  frontera con espejo Rust/C byte a byte.)
* (Cerradas en M43/M46/M47: el intervalo de primera clase — hoy CON
  unidades y como parámetro — y el registro remoto de paquetes.)

### La postcondición se declara (M49)

* **`ensures positivo(resultado)`** — el identificador RESERVADO `resultado`
  liga al valor de RETORNO dentro de la descarga de la cláusula: en la
  firma, al intervalo DECLARADO del retorno (el `where`); en el call site,
  al intervalo declarado v1 (documentado: el intervalo real del retorno
  exige simular el callee). Violarla en una llamada es E0209 con
  contraejemplo; usarla sobre un retorno no escalar Exact es E0211
  estático (CStr/Mat/Iv no tienen intervalos que descarguen).
* **and/or/not VERIFICADOS** en los cuerpos de property (E0208 relajado):
  AND exige ambos lados demostrables, OR basta con uno (SOUND con
  intervalos conservadores — si P vale en todos los estados, P∨Q vale),
  NOT niega. Operandos no booleanos → E0902 (sin coerción, R5).
* **La cadena ENTRA como frontera** (M49): CStr es parámetro — passthrough
  exacto (`const char *` en el ABI, Val::Str en el frame): el checker NO
  ve el contenido (one check at the border), sin operaciones de contenido
  — solo passthrough y composición con `texto`.
* **La extensión VS Code** (vscode-abada/): el VSIX empaqueta el LSP
  completo — semanticTokens con comentarios, documentSymbol completo,
  go-to-def a la stdlib real, formatter que conserva la trivia. El MISMO
  binario del CI verifica en el editor (sin servidores "lite").

### El byte indivisible para siempre (M55, la decisión UTF-8)

* **La decisión (frontera de identidad, no de features)**: `Char` es UN
  byte exacto (0..255) PARA SIEMPRE; las cadenas son secuencias UTF-8 de
  bytes; el lenguaje NUNCA segmenta grafemas ni decodifica UTF-8. La
  segmentación pertenece a una biblioteca del usuario (vía paquetes,
  operando sobre `byte(s, i)`), jamás al núcleo ni a la ROM. Cambiarla
  post-1.0 exige RFC de compatibilidad (la norma de la gramática
  congelada). El contrato completo vive en RFC-0002 §3.10 (v0.3.51).
* **Las cinco razones**: la identidad («el byte indivisible» no cambia
  jamás), cero dependencias (las tablas de grafemas son enormes y
  MÓVILES — matarían el determinismo byte a byte), el espejo C exacto
  (`strlen`/`strcmp` son precisos porque el byte es el átomo; NUL
  ausente de las cadenas), la honestidad (`largo` dice BYTES y nunca
  miente; la segmentación de grafemas no está bien definida) y que
  UTF-8 YA FUNCIONA («Ábada» = 6 bytes; `texto()` compone verbatim).
* **La vigilancia**: la suite m55 certifica los INVARIANTES del freeze
  (á = 2 bytes, á = 195/161, `char(128..255)` son bytes, `#á` → E0900,
  `\x` → escape desconocido, `char(256)` → E0903 estático, el orden
  strcmp) Y vigila el propio RFC: si el documento pierde la sección, la
  suite avisa — la decisión sin contrato no es una decisión. El humo
  completo (32 clientes) quedó hard-lockeado en la suite (m55).

### Sistemas rígidos y el ajuste no lineal (M54)

* **La familia implícita de std.ode**: Euler hacia atrás con la ecuación
  implícita resuelta EN FORMA CERRADA sobre Decimal — un solo redondeo
  por paso (el 'div a escala declarada) y el divisor DEMOSTRADO ≠ 0 por
  intervalo (1 + k·h ≥ 1): el paso es A-estable POR TIPO. El sistema
  lineal 2×2 (dos tanques acoplados) se resuelve por Cramer exacto con
  det en checked (det = 0 → Err(E0601)); los dos nuevos estados salen
  del MISMO estado viejo (la honestidad del paso acoplado) y el total
  y+v se conserva — la identidad de las filas de Cramer.
* **Los pasos adaptativos demostrables**: el estimador de paso doble
  |y_h − y_h/2| es EXACTO (una resta, aritmética afín) y el bucle
  adaptativo es un `for` acotado — cada ronda encoje el paso a la mitad
  ('div(2) exacto) o acepta y avanza. Presupuesto honesto: C rondas de
  trabajo; el paso nunca agranda.
* **El par de estabilidad**: a z = k·h = 4 el RK4 multiplica ×5 por paso
  (P(4) = 5 EXACTO) y `evoluciona<12>` sale del dominio del estado →
  Err(E0501) por el canal honesto; el implícito divide ÷5 y
  `evoluciona_implicita<12>` = 100/5¹² EXACTO. La lección entera en un
  par de oráculos: la estabilidad no se promete, se DEMUESTRA.
* **El ajuste no lineal de std.fit**: Michaelis-Menten v = a·s/(b+s) con
  dos puntos — la eliminación por cociente resuelve el sistema NO lineal
  EXACTO en forma cerrada (cero iteraciones; la promesa «Newton exacto»
  se entrega mejor). El denominador colineal va en checked (E0601, el
  veneno de la recta M38); el divisor s₁ > 0 está DEMOSTRADO; df = 0 se
  DECLARA (el ajuste interpola — no se fingen grados de libertad).

### Cotas inline en la firma (M53, O-7)

* La cota `where lo .. hi` vive INLINE en la posición de tipo (parámetro,
  retorno, elemento de Matrix) — la firma ES el contrato sin tipos
  intermedios. Alimenta la inferencia, obliga al llamador (E0501 con el
  rango del destino), es el destino del retorno y sustenta la descarga
  de `ensures` en la firma (DEMOSTRADA u obligación honesta — la
  compuerta dura es el call site, M34). El contrato del paquete la
  lleva (M52) y el consumidor la verifica y respeta. El hover la
  muestra: la honestidad es VISIBLE (show() O-7).

### El contrato viaja (M52)

* **El paquete registra su contrato**: `pkg publish` computa props/
  ensures/assume (props+ensures del AST; assume = la marca M35, la misma
  fuente del lock) y los escribe en el índice; `pkg fetch` VERIFICA el
  contrato de lo descargado contra el índice — **PKG-E0405**: el contrato
  viaja con la versión y es INMUTABLE. Índice legado (pre-M52) se lee sin
  garantía («contrato: sin registrar»); contrato a medias = PKG-E0402.
* **La descarga en el CONSUMIDOR**: el call site instancia la ensures del
  paquete con los intervalos reales de sus argumentos y decide con el
  cuerpo de la propiedad del paquete (que viaja inline en el EnsuresItem
  desde M34/M49) — E0209 con contraejemplo aunque la propiedad viva en
  otro módulo. `pkg list` muestra el contrato por versión.
* **CI + release automática**: `.github/workflows/ci.yml` (suite en cada
  push) y `release.yml` (cada tag v*: suite completa en Linux/macOS/
  Windows como compuerta → binarios de los tres OS → GitHub Release).

### El renombre (M51)

* **Ábaco → Ábada** — identidad, no semántica. «Ábaco» es genérico; Ábada
  es la bestia de un cuerno del bestiario español y el único de los cuatro
  candidatos (Abax/Abaris/Abada/Abacum, criterio: el menos usado) sin
  colisiones en software. NO cambia: la extensión `.aba`, el ABI `aba_*`,
  el prefijo C de símbolos `<módulo>_*`, los vectores GOLDEN (`Ábada` = 6
  bytes UTF-8, igual que `Ábaco` — los 109 vectores intactos). CAMBIA:
  crates `abada-*`, binario `abada_checker`, VSIX `abada-lang-0.8.2`,
  paquetes `abada.pkg` + `abada.lock`, id LSP `abada`. La historia de
  artefactos (tarballs `abaco-v*`, versiones de docs) no se reescribe.

### El texto exacto se puede medir (M50)

* **`Char` es UN byte exacto de la frontera** — el átomo de `CStr`: literal
  `#a` (solo ASCII — `#á` son DOS bytes UTF-8 y el byte es INDIVISIBLE),
  ABI C `unsigned char`, `Val::Char(u8)` en el frame. El byte NO es
  numérico (R5 sin coerción): `codigo()`/`char()` son el puente EXPLÍCITO
  byte↔código, y su intervalo [0, 255] es DEMOSTRADO — la postcondición de
  M49 se descarga sobre él (`ensures byte_valido(resultado)`).
* **Cuatro medidas exactas** (una instrucción IR por builtin, espejo de
  strlen/strcmp): `largo(s)` → los BYTES (UTF-8 honesto: `á` son 2); el
  literal compone CONOCIDO → intervalo [n, n]; el runtime lleva la cota
  honesta size_t (2^64−1). `byte(s, i)` → base 1 COMO LAS MATRICES, con
  E0403 estático cuando el literal permite la demostración. `char(n)` →
  E0903 si el rango cae fuera de 0..255. `codigo(c)` → [0, 255].
* **Comparación byte-lexicográfica** (strcmp espejo — sin NUL, el orden de
  bytes ES el orden del diccionario de C): Char con Char por su código,
  CStr con CStr; las mezclas se rechazan (el byte no se compara ni con la
  cadena ni con el número). El NUL está PROHIBIDO en la frontera (rompería
  el espejo) — la honestidad del texto es también la del índice.

### La trivia es primera clase (M48)

* **El lexer produce `(tokens, comentarios)`** — `lex_trivia` es la
  materia prima del formatter (`abada-tools::fmt::fmt_file`) y del LSP
  (`semanticTokens` pinta los comentarios). El AST porta el span de
  module/unit/type/const; las notas se emiten ANTES de la línea de su decl
  y los trailing en la MISMA línea.
* **El formatter canónico conserva los comentarios** y es IDEMPOTENTE
  byte a byte: fmt(fmt(x)) == fmt(x) sobre TODO el corpus (probado). El
  round-trip parse(fmt(x)) == parse(x) — la trivia es trivia.
* **El LSP resuelve por SCOPE**: documentSymbol con TODAS las decls,
  semanticTokens/full delta-encoded con la leyenda estable
  (1=type, 7=parameter, 8=variable, 9=function, 11=property, 12=string,
  13=number, 14=keyword, 16=comment), documentHighlight que no cruza
  funciones, definition de la ROM → `stdlib/*.aba` REAL en disco.
* **`texto(e1, e2, …) -> CStr`** — composición EXACTA: cada argumento se
  verifica COMPLETO (el texto no relaja el checker), el render es el MISMO
  de print (Val::show / aba_txt_*), el C emite con un anillo de buffers
  (256 × 1 KB: un texto anidado sobrevive en su slot) y el diferencial
  gcc es byte a byte. Flotante Approx dentro del texto → E9990.
