# Ábada Language — extensión VS Code (v1.0.0-rc.1, M56)

La superficie del LSP de **Ábada** — el lenguaje de aritmética EXACTA
verificada: decimales de presupuesto demostrado, unidades que el
compilador no deja mezclar, intervalos que propagan y contratos
`property`/`ensures` descargados con contraejemplo.

## Features

| Feature | Origen | Qué hace |
|---|---|---|
| Diagnósticos en vivo | M27 | universos Exact/Approx, unidades, contratos, presupuestos de dígitos |
| `semanticTokens` | M48 | keyword/type/function/variable/parameter/number/string/**comment** — la trivia es código |
| `documentSymbol` | M48 | TODAS las decls: unit→Struct, type→Interface, const→Constant, function→Function |
| `documentHighlight` | M48 | POR SCOPE — el param `x` de `f` no se resalta dentro de `g` |
| go-to-def | M29+M48 | binding local → función → hermano → **`std.*` al archivo REAL `stdlib/*.aba`** |
| Hover con cotas | M28+M53 | el tipo CON su dominio: `Decimal<8,3>[kg] where 0.000 .. 500.000` |
| Formatter (Shift+Alt+F) | M48 | la forma canónica CONSERVA los comentarios `--` (idempotente byte a byte) |

## Requisitos

La extensión es el cliente; el servidor es **el mismo binario del
compilador** (sin servidores «lite»). Necesitas `abada_checker` en el
`PATH` (o apunta `abada.serverPath` a él). Se construye desde el repo:

```bash
git clone https://github.com/omarPVP123131/Abada-Lang
cd Abada-Lang/checker && cargo build --release --workspace
```

…o descarga el binario de tu OS desde
[la última release](https://github.com/omarPVP123131/Abada-Lang/releases)
(linux/macos `.tar.gz`, windows `.zip` — los tres verificados por la
suite completa).

## Cómo empezar

Crea un `hola.aba`:

```text
module hola;

export function suma () -> Decimal<6, 2>
is
begin
    return 0.10 + 0.20;    -- Ok(0.30) EXACTO, no 0.30000000000000004
end suma;
```

El diagnóstico en vivo aparece al guardar; el hover muestra el tipo con
su dominio; Shift+Alt+F aplica la forma canónica. El tutorial completo:
`docs/TUTORIAL-5-minutos.md` del repo.

## La identidad

El logo es el **ábada**: la bestia de un cuerno del bestiario castellano
(el rinoceronte de las cortes renacentistas) — un nombre sin colisiones
en software y un animal que no confunde el número con su aproximación.
