# Guía de publicación — v1.0.0 (el día del 1.0)

El runbook mecánico. La rc está publicada y su reloj corre; este
documento convierte el «cuando toque» en casillas. Nada aquí requiere
pensar: todo lo pensable ya está pensado y vigilado por la suite.

## El reloj de la rc (ahora)

- `v1.0.0-rc.1` publicada **2026-12-05T05:29:34Z** (run #24, 3 OS).
- Vencimiento del reloj: **≥ 2026-12-19** (2 semanas de CI verde).
- Durante la ventana: **SOLO fixes**. Cada fix = versión `rc.N`,
  commit, tag, release automática, recovery, Drive ⭐. La suite m56
  vigila el freeze: la gramática y los diagnósticos NO se tocan.

## La checklist del día (en orden; ninguna salta)

1. **Confirmar la ventana**: releases `rc.*` con CI verde en los 3 OS
   desde el 05-12 hasta hoy (≥ 2 semanas).
2. **Versión final**: `checker/Cargo.toml` → `1.0.0` +
   `vscode-abada/package.json` → `1.0.0` (+ el lock del VSIX a mano —
   `vsce --no-dependencies` no lo actualiza). `cargo build` regenera
   `checker/Cargo.lock` ANTES del commit (la lección M53-bis).
3. **CHANGELOG.md**: sección `## [1.0.0]` con la fecha real y la frase
   del contrato («las 9 casillas verdes»).
4. **CAMINO-1.0.md**: marcar las 3 casillas restantes DESPUÉS de hacer
   cada una (recovery, Drive 40, marketplace).
5. **Commit + tag `v1.0.0` + push** → la release #N sale sola (3 OS)
   → **verificar los 3 sha256 por descarga** (la tradición).
6. **Recovery 29ª** desde el tarball `abada-v1.0.0.tar.gz`: build
   limpio + suite completa + oráculos (caida, textos, utf8, rigido,
   cinetica) → casilla verde.
7. **Drive ⭐**: tarball `abada-v1.0.0.tar.gz` + individuales
   (README/CHANGELOG/GOLDEN/EVALUACION/CAMINO/RFC-0002/RFC-0003/
   TUTORIAL/logo/VSIX) + **MANIFIESTO v11.0** con md5 parity → el
   historial llega a **40 tarballs** → casilla verde.
8. **Verificación final**: `git describe --tags` = `v1.0.0`;
   `git status --porcelain` = 0; las 9 casillas del CAMINO todas
   `[x]`. **¡Ábada 1.0.0 publicado!**

## Marketplace (los pasos exactos)

El paquete YA está listo (`abada-lang-1.0.0-rc.1.vsix`, 21.3 KB):
icono 128×128, README con requisitos, `repository`, `keywords`,
`license: MIT OR Apache-2.0`, dependencia `vscode-languageclient`.

1. **Publisher**: crear la cuenta de publicador en
   <https://marketplace.visualstudio.com/manage>. El `package.json`
   declara `publisher: "abada"` — si el identificador está ocupado,
   elegir otro y actualizarlo en un commit (el freeze no cubre el
   packaging).
2. **PAT**: en <https://dev.azure.com> → User settings → Personal
   access tokens → scope **Marketplace: Manage**.
3. **Login**: `npx @vscode/vsce login abada` (pega el PAT) — o sube el
   `.vsix` por la web (Manage → New extension).
4. **Publicar**: el día del 1.0, con la versión ya a `1.0.0`:
   `npx @vscode/vsce publish` — o sube `abada-lang-1.0.0.vsix`.
5. **Después**: la ficha pública muestra el logo, el README y el repo.
   Las futuras versiones siguen semver de la 1.0 (breaking = minor+1
   prohibido).

## Qué NO hacer (la identidad)

- La gramática está congelada: un «arreglo» que cambie la EBNF es un
  RFC de compatibilidad, no un fix.
- Los diagnósticos son API pública: cambiar/renumerar/quitar un
  E0xxx es breaking con minor+1 — jamás en un fix de la rc.
- La historia no se reescribe: los 38 tarballs y sus IDs de Drive
  quedan como están (los abaco-v* también).
- El reloj no se salta: si el CI pinta rojo en la ventana, se arregla
  y el reloj de esa rc.N empieza de nuevo. La fecha del 1.0 es la que
  la honestidad diga.
