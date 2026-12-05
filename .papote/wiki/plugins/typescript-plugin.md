# TypeScript plugin

The plugin `typescript` (`plugins/typescript`) is the [[Rust plugin]] for TypeScript and JavaScript: the same backend shape (`lsp.rs`, `server.rs`, `tools.rs`, `editor.rs`, `paths.rs`), the same navigation tools with the same arguments and answers, the same editor slots, and four agents written for TS/JS. This page says only what differs; for the shared design (the wasm component, LSP over `papote:plugin/process`, calls that never block, the timer `lsp`, positions, the idle stop), see [[Rust plugin#Design]].

## What it covers
- **Files:** `.ts`, `.tsx`, `.mts`, `.cts`, `.js`, `.jsx`, `.mjs`, `.cjs`. The LSP `languageId` follows the extension (`typescript`, `typescriptreact`, `javascript`, `javascriptreact`). Files' `language_of` (`plugins/files/backend/src/extend.rs`) sorts these into `typescript` and `javascript`.
- **Syntax colouring** is the editor's own (`shell/src/editor/languages.ts`).

## The server
- **Program:** `typescript-language-server --stdio`, from the PATH (`npm install -g typescript-language-server typescript`). By default it runs the TypeScript installed beside typescript-language-server (the global one of that command), whose `tsserver.js` a `node -e` search run in `/data`, not the workspace, finds; without it the server does not start, and the error says to `npm install -g typescript-language-server typescript` or to turn on the setting below (`find_tsserver` in `backend/src/server.rs`). The project's own `node_modules/typescript`, and the language-service plugins its tsconfig names, run only when the `sensitive` setting **Use the project's own TypeScript** (`useProjectTypescript`, default off) is on: that code runs as the person on open, and a value from the settings file applies only once approved. Granted: `programs.always: ["typescript-language-server", "node"]`; no `homes`.
- **Windows:** an npm global install is a `.cmd` shim, which the host's `locate` finds through `PATHEXT` (`crates/papote-plugin-host/src/sandbox.rs`). The shim runs through std's `Command`, which quotes its arguments for `cmd.exe` ([[Plugin sandbox]], the `papote-process` row).
- **Root:** the plugin runs `node -p process.cwd()` in `/workspace`; the runner maps it to the workspace's host folder, the `rootUri`. Any folder works: tsserver finds each file's `tsconfig.json` or `jsconfig.json` itself.
- **Network: none.** `initializationOptions.disableAutomaticTypingAcquisition: true`, since automatic type acquisition would run npm to fetch `@types/*`.
- **Options** (`config_of`): `hostInfo: "papote"`, `maxTsServerMemory` from the setting `tsserverMemory` (512–16384 MB, default 3072; read when the server starts), completions' auto-imports off, and `tsserver.path` set to the TypeScript found above unless `useProjectTypescript` is on (`initialization_options`; the setting applies from the next start of the server). `workspace/configuration` is answered `null` for every section, leaving the server's defaults.
- **Busy:** typescript-language-server sends no `experimental/serverStatus`, so the session is idle unless `$/progress` reports work (loading a project).

## The agent's tools
`typescript.status`, `definition`, `references`, `hover`, `symbols` and `diagnostics`, as the Rust plugin's (no `build` or `test`). The differences:
- **Paths** must have one of the extensions above; another file is refused with a sentence, never sent.
- **`symbol`:** a JavaScript name also holds `$`, so `parse` is not found inside `$parse`.
- **`symbols` with `query`:** tsserver's `navto` searches only the projects of the files it has open, so when nothing is open the plugin first opens one source file, found by `Host::any_source` breadth first (at most 200 folders, skipping `node_modules`, hidden folders, `dist`, `target` and `.d.ts` files).
- **`diagnostics`:** tsserver checks **only open files**. Without `path`, the answer lists the open files and says to run `tsc --noEmit` for the whole project. Codes are written as `tsc` prints them (`TS2322`).
- **`external`:** a place outside the workspace (TypeScript's `lib.*.d.ts` from a global install). `node_modules` is inside the workspace, so its places stay relative.

## The agents
Lent as `typescript.writer`, `typescript.reviewer`, `typescript.tester` and `typescript.debugger`, built like the Rust ones:
- They read `package.json` (scripts, `type`, `engines`), the `tsconfig.json` that covers the file, and the lockfile, to use the project's package manager.
- **Checks:** the project's `typecheck` script or `tsc --noEmit` (`-p`, `-b` for project references), its `test` script, its linter (ESLint, Biome) and formatter (Prettier, Biome, dprint), on the files touched.
- **writer:** no `any`, no `!` or `as` over a real `undefined`; outside data validated at the boundary; no floating promise.
- **reviewer:** correctness (`||` on `0`/`""`, a non-exhaustive `switch` on a union), type safety, async errors, security (`innerHTML`, `eval`, injection, prototype pollution), API, tests.
- **tester:** the project's runner (Vitest, Jest, `node --test`…), fake timers, mocks restored, `await expect(...).rejects`.
- **debugger:** also checks that what runs is the source (an old `dist/`, ESM vs CommonJS, source maps).

## Files' editor
The plugin fills `files.editor.definition`, `files.editor.hover` and `files.editor.diagnostics` for these languages.
