# ESTÁNDAR DE CÓDIGO — Ábada (M58, pre-1.0)

El contrato de limpieza del compilador. La regla que lo resume:

> **Identificadores en inglés. Comentarios y voz del proyecto en español.**
> El código se lee universal; el proyecto habla su lengua.

| Capa | Idioma | Ejemplo |
|---|---|---|
| Identificadores de Rust (tipos, funciones, campos, locales) | **INGLÉS** (snake_case/CamelCase de Rust) | `propagate_return_interval`, `undischarged_call_obligations`, `EnsuresVeredicto::Proven` |
| Nombres de las baterías de test (`mN_…`) | **español** — SON LA ESPECIFICACIÓN, la voz del proyecto que lee quien revisa la suite | `m57_grieta_a_contrato_falso_jamas_confianza_completa` |
| Comentarios `//` y doc-comments `///` | **español** | `// FIX rc.2 (grieta A): descargas reales de call site` |
| Mensajes de diagnóstico (los E0xxx/E9xxx, el audit, el manifiesto) | **español** — es SUPERFICIE DE PRODUCTO, API prometida (RFC-0002 §10): cambiarlos es breaking → vía RFC a v1.1 | `error[E0209]: call site viola la propiedad ensures` |
| Palabras clave del lenguaje | **INGLÉS desde siempre** (las 31: module, import, unit, type, const, function, property, ensures, export, var, is, begin, end, let, for, in, loop, while, if, then, elsif, else, case, when, return, where, and, or, not, true, false + checked/saturate/assume) — RFC-0003 congelada | `export function f (…) -> Decimal<…> where …` |
| Intrínsecas de la stdlib | `byte`, `char` inglés; **`texto`, `largo`, `codigo` son español y son la ÚNICA deuda de superficie** → plan v1.1 (abajo) | `texto("Ábada", …)` |
| Docs del proyecto (README, RFC, GOLDEN, CAMINO) | **español** — la voz del proyecto | este documento |

## El plan v1.1 para las tres intrínsecas (vía RFC de compatibilidad)

La gramática está CONGELADA (RFC-0003): renombrar `texto/largo/codigo`
es un cambio de superficie → ruta compatible, sin romper a nadie:

1. **v1.1: añadir alias inglés** — `text(e…)`, `len(s)`, `code(b)`
   como funciones NUEVAS que comparten implementación con las
   españolas (añadir es compatible por §10). Los 32 ejemplos y la
   stdlib siguen compilando byte a byte.
2. **Deprecación anunciada**: las españolas emiten nota de manifiesto
   «deprecada — usa `text`» (compatible: añadir diagnóstico nuevo).
3. **v1.2: retirada** (breaking, minor+1 — la única via permitida).

## La campaña de renombres (el compilador, crate a crate)

~38.5k líneas mezclan identificadores españoles de la era MVP. La
conversión es mecánica pero NO se hace con sed ciego: los mensajes y
comentarios son español POR DISEÑO. Método por tanda:

1. Identificadores compuestos (grep con `\b`, sin tocar strings ni
   prosa) + pasada manual a los locales de cada función tocada.
2. Suite completa FRESCA en verde tras cada tanda (755 tests hoy) —
   el guardián es la suite, no la fe.
3. Una tanda por crate hasta cubrir los seis (app, domain, ir, lang,
   syntax, tools).

**Tanda #2 (M58-post, hecha)**: los supervivientes de la era MVP en
código de producción — `Nota`→`Note` y `Emisor`→`Emitter` (la trivia
del formateador), `Marca`→`AssumeMark` / `marca_de`→`assume_mark_of` /
`Entrada`→`Entry` (el watermark de M35), `posicion`→`cursor_pos`,
`firma_fn`→`fn_signature`, `ayuda_kw`→`help_kw`, `desde_linea`→
`since_line`, `origen`→`origin`, `linea_actual`→`current_line`,
`con_unidad`→`with_unit` — **118 renombres** en cinco ficheros. La
suite cazó el único desliz en el primer tiro: dos mensajes de producto
(PKG-E0101 ×2 y el reporte de marca de assumes) quedaron tocados por
la sustitución y el test del lock EXACTO los delató — restaurados
antes del commit. El censo por crate (con comentarios y strings
excluidos del conteo) queda en CERO identificadores españoles de
producción; los supervivientes declarados son: los nombres de test
(español por diseño, arriba), los mensajes de diagnóstico (§10, API
prometida) y los comentarios (español por diseño).

**Tanda #1 (M58, hecha)**: todo el código de rc.2 nace limpio —
`call_site_discharges`, `signature_obligations`, `undischarged_call_
obligations`, `propagate_return_interval`, `call_intervals`,
`is_resultado`, `EnsuresModo::Signature`, `EnsuresVeredicto::Proven/
NotProven` + los locales de `discharge_ensures` y del bloque call-site
(`mode`, `at_signature`, `saved_bindings`, `bound_params`, `verdict`,
`return_binding`, `counterexample`).

## Las reglas de clean code (verificables)

1. **0 warnings es ley** — `cargo build --workspace` limpio en cada
   commit (la suite y el gate lo vigilan; también en tests).
2. **Nada de `todo!()`/`unimplemented!()`** — 0 en la rc, 0 siempre.
3. **Cada fix lleva su test** (m57) y cada invariante su fuzzer (m58).
4. **Cero dependencias externas** — el árbol de crates es
   unidireccional y cerrado; la stdlib de Rust y nada más.
5. **Comentarios que explican el POR QUÉ** (la grieta, el RFC, el
   hito) — el QUÉ lo dice el código.
