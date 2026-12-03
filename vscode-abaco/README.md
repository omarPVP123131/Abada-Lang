# Ábaco Language — extensión VS Code (v0.8.1, M50)

La superficie del LSP de Ábaco (M27–M29 + M48) empaquetada para el editor:

| Feature | Origen | Qué hace |
|---|---|---|
| Diagnósticos en vivo | M27 | universos Exact/Approx, unidades, contratos, presupuestos de dígitos |
| `semanticTokens` | **M48** | keyword/type/function/variable/parameter/number/string/**comment** — la trivia es código |
| `documentSymbol` | **M48** | TODAS las decls: unit→Struct, type→Interface, const→Constant, function→Function |
| `documentHighlight` | **M48** | POR SCOPE — el param `x` de `f` no se resalta dentro de `g` |
| go-to-def | M29+**M48** | binding local → función → hermano → **`std.*` al archivo REAL `stdlib/*.aba`** |
| Formatter (Shift+Alt+F) | **M48** | la forma canónica CONSERVA los comentarios `--` (idempotente byte a byte) |
| hover/completion | M28 | firma de funciones y palabras del lenguaje |

## Instalar (desde el fuente)

```bash
cd vscode-abaco
npm install          # vscode-languageclient (única dependencia)
npm run compile      # no hay build: extension.js es el cliente completo
npx @vscode/vsce package   # → abaco-lang-0.8.1.vsix
code --install-extension abaco-lang-0.8.1.vsix
```

## Requisito

El binario `abaco_checker` (v0.8.1) en el PATH — o la ruta en
`Settings → Ábaco → Server Path`. Es el MISMO binario del CI: el editor
verifica con el checker completo (sin versiones "lite" del servidor).

## La filosofía en el editor

1. **El texto que ves es el valor verificado**: `semanticTokens` pinta los
   comentarios porque la trivia ES código (M48) — y el formatter los
   PRESERVA: formatear no es destruir la documentación.
2. **El scope es real**: el resaltado respeta la función que encierra —
   `let x` de `g` no resalta los `x` de `f` (M48).
3. **La ROM es navegable**: go-to-def de `std.stat.mediana` abre el archivo
   REAL `stdlib/stat.aba` — la stdlib embebida tiene fuente legible (M48).
4. **El texto compuesto es exacto**: `texto(e1, e2, …)` produce cadenas de
   frontera con el render verificado — sin un "valor de display" distinto
   del valor calculado (M48).
5. **La postcondición se declara** (M49): `ensures positivo(resultado)` —
   el valor de RETORNO entra al contrato del destilado de Lean, con and/or
   en los cuerpos de las propiedades.
