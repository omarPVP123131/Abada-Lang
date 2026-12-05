# CAMINO 1.0 — el ciclo para cerrar la primera versión estable

Ábada es 0.x y lo dice honestamente su semver. El 1.0 no es "cuando esté
listo": es un CONTRATO — gramática congelada, semver de verdad y las
garantías documentadas. Este documento fija el camino, en hitos M…

## Dónde estamos (2026-12-05, M55 · v0.9.3)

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
  invariantes Y el propio RFC. La v0.9 está COMPLETA (M52…M55): sigue
  v1.0-rc.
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

1. **RFC-0003 v1.0**: la EBNF se marca CONGELADA — todo cambio posterior
   es RFC de compatibilidad, no edición.
2. **RFC-0002 v1.0**: las reglas de tipado y los E0xxx/E9xxx prometidos
   estables (los diagnósticos son API pública).
3. **CHANGELOG.md** canónico generado desde los tags (M0…M55 ya son la
   historia — se formaliza).
4. **VSIX al marketplace** de VS Code (publisher real, CI de publicación).
5. **Logo e identidad visual** (la bestia de un cuerno merece un dibujo).
6. **RC tag**: `v1.0.0-rc.1` — solo fixes; el CI de release lo prueba en
   los tres OS durante al menos dos semanas.

## 1.0 — el contrato

`v1.0.0` se publica cuando TODAS estas casillas están verdes:

- [ ] Gramática congelada (RFC-0003 v1.0) — sin cambios sintácticos pendientes
- [ ] Diagnósticos estables (RFC-0002 v1.0) — códigos y mensajes prometidos
- [ ] Suite completa en los 3 OS (CI verde) — Linux, macOS, Windows
- [ ] Semver: breaking = minor+1 prohibido; deprecation = solo con aviso
- [ ] `abada.pkg` + registro: formato de artefacto congelado (abapkg-v1)
- [ ] Docs de usuario completas: REFERENCIA + tutoriales + ejemplos 30+
- [ ] VSIX publicado en el marketplace
- [ ] Recovery probada desde el tarball 1.0 (la tradición del proyecto)
- [ ] Drive ⭐ con la historia completa del 1.0 (33+ tarballs → 40)

## Lo que NO cambia jamás (la identidad)

Sin floats. Sin coerción implícita (R5). El byte indivisible. La
historia no se reescribe. La honestidad del byte: cada resultado dice
exactamente cuánto sabe.
