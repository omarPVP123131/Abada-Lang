# CAMINO 1.0 — el ciclo para cerrar la primera versión estable

Ábada es 0.x y lo dice honestamente su semver. El 1.0 no es "cuando esté
listo": es un CONTRATO — gramática congelada, semver de verdad y las
garantías documentadas. Este documento fija el camino, en hitos M…

## Dónde estamos (2026-12-05, M56 · v1.0.0-rc.1 — EL FREEZE)

- **La promesa central está completa y demostrada**: decimales exactos,
  intervalos que propagan, unidades que no se mezclan, contratos
  `property`/`ensures` con contraejemplo, frontera C byte a byte.
- **Las fronteras de extensión de ARQUITECTURA §6: todas cerradas** (M48).
- **El contrato viaja**: M52 — el paquete registra su contrato (props,
  ensures, assume) y la inmutabilidad de la versión lo cubre (PKG-E0405);
  el call site del consumidor descarga la postcondición del paquete.
- **La firma es el contrato**: M53 (O-7) — la cota `where` vive inline en
  parámetros, retorno y elemento de Matrix; el hover la muestra.
- **La estabilidad se DEMUESTRA y el sistema no lineal se resuelve
  EXACTO**: M54 — la familia implícita de std.ode (den ≥ 1 demostrado,
  Cramer 2×2 con det en checked, pasos adaptativos con estimador de paso
  doble exacto) y Michaelis-Menten en forma cerrada (df = 0 declarado).
- **La decisión UTF-8 está TOMADA y CONGELADA**: M55 — el byte queda
  lockeado para siempre (RFC-0002 §3.10): `Char` jamás será grafema, el
  lenguaje nunca decodifica ni segmenta; la suite m55 vigila los
  invariantes Y el propio RFC. La v0.9 está COMPLETA (M52…M55).
- **EL CONGELAMIENTO HA EMPEZADO**: M56 — RFC-0003 v1.0 CONGELADA (la
  EBNF es contrato; todo cambio sintáctico posterior es RFC de
  compatibilidad), RFC-0002 ESTABLE (los E0xxx/E9xxx son API pública,
  abapkg-v1 congelado), CHANGELOG.md canónico (38 secciones, una por
  tag), TUTORIAL-5-minutos y el logo de la bestia. La rc corre su reloj
  de 2 semanas de CI en 3 OS desde la release de v1.0.0-rc.1: SOLO
  fixes hasta v1.0.0.
- 732 tests, 0 warnings (build y tests frescos), fuzzing determinista,
  110+ vectores GOLDEN byte a byte, CI en tres OS con release automática
  por tag, 32 clientes de humo (hard-lockeado en la suite m55).

## v0.9 — M52…M55 (profundidad)

| Hito | Contenido | Estado |
|---|---|---|
| M52 | El contrato viaja: índice con contrato, PKG-E0405, descarga en el consumidor | ✅ v0.9.0 |
| M53 | O-7: cotas inline en la firma (parámetros con `where` propio, no solo el retorno) | ✅ v0.9.1 |
| M54 | std.physics marquee: sistemas rígidos + fit no lineal | ✅ v0.9.2 |
| M55 | La decisión UTF-8: `Char` grafema (rompe el byte indivisible) o byte lockeado para siempre (documentado como frontera) | ✅ v0.9.3 — BYTE LOCKEADO |

## v1.0-rc — M56+ (el congelamiento)

1. **RFC-0003 v1.0**: la EBNF CONGELADA — todo cambio posterior es RFC
   de compatibilidad, no edición. ✅ M56
2. **RFC-0002 v1.0**: los E0xxx/E9xxx prometidos estables (los
   diagnósticos son API pública). ✅ M56
3. **CHANGELOG.md** canónico generado desde los tags (38 secciones).
   ✅ M56
4. **VSIX al marketplace** de VS Code (publisher real, CI de
   publicación). — PENDIENTE (fuera del alcance del agente; el VSIX
   1.0.0-rc.1 está empaquetado y listo).
5. **Logo e identidad visual** (la bestia de un cuerno TIENE su dibujo
   — docs/logo-abada.png). ✅ M56
6. **RC tag**: `v1.0.0-rc.1` — publicado (M56); solo fixes; el CI de
   release lo prueba en los tres OS durante al menos dos semanas
   (reloj iniciado).

## 1.0 — el contrato

`v1.0.0` se publica cuando TODAS estas casillas están verdes:

### La revisión externa (2026-12-21) — el examen de la rc.1

Una revisión técnica externa midió la rc.1 (verificada reproducible por
repro antes de tocar nada): «software 9/10, matemática 6/10 con la
etiqueta mal calibrada». Sus TRES GRIETAS están cerradas en rc.2 y
vigiladas por m57: (A) `--audit` ya no certifica obligaciones que nadie
descargó; (B) el contraejemplo de E0209 cita los intervalos REALES (el
retorno del callee se propaga con los argumentos actuales); (C)
`saturate` impide CONFIANZA COMPLETA. Su hoja de ruta para el «primer
nivel matemático» queda registrada como la agenda POST-1.0: dominio de
formas lineales/octágonos (correlación entre variables), escala de
veredicto explícita, fuzzing de soundness con oráculo exacto y la
publicación de la semántica + enunciado de soundness de las cuatro
álgebras. Nada de eso toca el freeze: es la v1.1 hablando.

### M58 (pre-1.0) — la agenda del revisor arranca: primer nivel matemático

De los 5 puntos del revisor, el 1 ya estaba hecho (rc.2) y el turno M58
ejecuta el 3, el 4 y el 5 — SIN tocar el producto (el freeze respira):

* **RFC-0004 — SEMÁNTICA Y SOUNDNESS** (el punto 5, la precondition
  del «primer nivel matemático»): los cuatro dominios concreto→abstracto,
  las funciones de transferencia expuestas a auditoría, el ENUNCIADO
  S1–S4 (cada transferencia sobre-aproxima el conjunto concreto;
  contratos jamás certificados falsos; monotonía de la propagación
  rc.2; reconciliación exhaustiva del veredicto), la escala de
  veredicto formal y el mapa honesto de la INCOMPLETUD.
* **Fuzzing de soundness** (el punto 4, m58): 6,715 programas por
  corrida con valor verdadero conocido — jamás falso acepto, jamás
  falso rechazo con contraejemplo mentiroso, jamás divergencia de
  intervalos generador/checker + 800 robustez (sopa pura y mutacional
  semántico) con cero pánicos + determinismo bit a bit. La confianza
  se convierte en evidencia estadística reproducible.
* **Escala de veredicto formal** (el punto 3): ya en rc.2 (CONFIANZA
  COMPLETA/PARCIAL/DECLARADAS/FALLA) — RFC-0004 §4 la formaliza y la
  mapea a la del revisor (DEMOSTRADO/DECLARADA/CONFIADO).
* **El punto 2 (octágonos) — RFC-0005 v0.1 ESCRITO** (el diseño
  completo: DBM 2n×2n con cierre canónico O(n³), las transferencias
  EXACTAS para afines de coeficiente unitario — `y=x`, `y=−x`, `y=x±c`
  conservan la correlación —, los oráculos de m59 (`x−x=0` sin el
  parche M25, `y=x` transfiere el dominio, `i=n−1 ⇒ i<n`), el plan de
  despliegue en rama con la suite como red y el m58 en modo octagonal,
  y los costos honestos. El enunciado de soundness NO cambia; el
  E0xxx tampoco — el intervalo que existe pasa a ser la PROYECCIÓN.
  Merge a v1.1.0 (o rc.3 si la ventana lo permite y todo está verde).
* **Pendientes menores**: el AUTOR renombrado (identidad git
  «Ábada Checker» para los commits futuros + campo author del VSIX);
  PKG-E0406 RESERVADO y documentado (RFC-0002, fila aditiva — la
  familia E0400–E0405 queda completa); revocar la deploy key #1 sigue
  siendo TU paso (yo no puedo).
* **El idioma**: las 31 keywords YA son inglés desde siempre; la única
  deuda de superficie son 3 intrínsecas (`texto/largo/codigo`) con vía
  compatible a v1.1 (alias → deprecación → retirada v1.2). El
  compilador adopta el estándar de código (ESTANDAR-DE-CODIGO.md):
  identificadores inglés, comentarios español — tanda #1 hecha (el
  código rc.2 nació limpio), campaña crate a crate con la suite como
  guardián.

- [x] Gramática congelada (RFC-0003 v1.0) — sin cambios sintácticos pendientes (M56)
- [x] Diagnósticos estables (RFC-0002 v1.0) — códigos y mensajes prometidos (M56)
- [x] Suite completa en los 3 OS (CI verde) — Linux, macOS, Windows (verde en cada release desde M52; la rc sigue su reloj de 2 semanas)
- [x] Semver: breaking = minor+1 prohibido; deprecation = solo con aviso (escrito en el CHANGELOG, vigilado por m56)
- [x] `abada.pkg` + registro: formato de artefacto congelado (abapkg-v1, M56)
- [x] Docs de usuario completas: REFERENCIA + TUTORIAL-5-minutos + 32 ejemplos (M56)
- [x] CHANGELOG.md canónico — una sección por tag, la historia formalizada (38 secciones, M56)
- [x] Logo e identidad visual — la bestia tiene su dibujo (docs/logo-abada.png, M56)
- [ ] VSIX publicado en el marketplace
- [ ] Recovery probada desde el tarball 1.0 (la tradición del proyecto)
- [ ] Drive ⭐ con la historia completa del 1.0 (33+ tarballs → 40)

## La agenda v1.1 (aprobada por el autor, 2026-12-22)

La cola de trabajo después de la ventana 1.0, en el orden acordado:

1. **RFC-0006 fase A** — cuantificadores acotados `all`/`exists` con
   enumeración exacta + poda + presupuesto (en curso con la fase A de
   este turno; incluye el FIX de tri-estado en prove_bool/prove_cmp que
   la fase destapó: `false` ya no confunde refutado con no-decidido).
2. **RFC-0006 fase B** — certificados JSON canónicos + el kernel
   verificador independiente (~500 líneas, de Bruijn) + `--refuta` CLI.
3. **Stdlib contratada** — las ~78 funciones de `stdlib/` con `ensures`
   demostrados (tasas en [0,1], errores ≤ ε, monotonías): la librería
   como demostración viva del checker.
4. **El golden corpus de conjeturas** — 20–50 conjeturas acotadas con
   veredicto conocido (Goldbach pequeño, Fermat n=2 refutada con
   testigo, Collatz acotado, Euler…): `--refuta` confiable de fábrica.
5. **`--diff-audit`** — el diff de obligaciones entre dos versiones del
   módulo («tu refactor perdió 2 demostrados y ganó 1 huérfano»).
6. **`--explain E0xxx`** — la página por diagnóstico (estilo rustc).
7. **Distancia al where en E0501** — el exceso cuantificado en el
   render (campo nuevo, la familia §10 intacta).
8. **RFC-0007 — el dominio afín** — `y = 2x` y la correlación con
   coeficiente arbitrario (el gran salto de v1.2).

## Lo que NO cambia jamás (la identidad)

Sin floats. Sin coerción implícita (R5). El byte indivisible. La
historia no se reescribe. La honestidad del byte: cada resultado dice
exactamente cuánto sabe.
