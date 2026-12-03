// Ábaco Language — cliente LSP stdio (M49): arranca `abaco_checker lsp` y
// conecta el editor. La superficie del servidor (M27–M29 + M48):
//   * diagnostics en vivo (universos Exact/Approx, unidades, contratos)
//   * documentFormattingProvider — el formatter canónico QUE CONSERVA LOS
//     COMENTARIOS (idempotente byte a byte, M48)
//   * documentSymbol — TODAS las decls (unit/type/const/property/function, M48)
//   * semanticTokens — keyword/type/function/variable/parameter/number/string
//     y COMMENT (la trivia es código, M48)
//   * definition — binding local → función → hermano → std.* AL ARCHIVO REAL
//     stdlib/*.aba (M48: la ROM ya no es null)
//   * documentHighlight — POR SCOPE (el param `x` de f no se resalta en g, M48)
//   * hover/completion — firma y palabras del lenguaje
const vscode = require('vscode');
const { LanguageClient, TransportKind, WindowProgress } = require('vscode-languageclient/node');

let client = null;

function activate(context) {
    const cfg = vscode.workspace.getConfiguration('abaco');
    const serverPath = cfg.get('serverPath') || 'abaco_checker';

    const serverOptions = {
        command: serverPath,
        args: ['lsp'],
        transport: TransportKind.stdio,
    };

    const clientOptions = {
        documentSelector: [{ scheme: 'file', language: 'abaco' }],
        synchronize: { fileEvents: vscode.workspace.createFileSystemWatcher('**/*.aba') },
    };

    client = new LanguageClient('abaco', 'Ábaco Language Server', serverOptions, clientOptions);
    context.subscriptions.push(client.start());

    // El formatter canónico ya vive en el servidor (documentFormattingProvider):
    // Shift+Alt+F sobre un .aba re-emite la forma canónica CON los comentarios.
}

function deactivate() {
    if (client) {
        return client.stop();
    }
    return undefined;
}

module.exports = { activate, deactivate };
