# TypeScript plugin

The plugin `typescript` (`plugins/typescript`) is the [[Rust plugin]] for TypeScript and JavaScript: the same backend shape (`server.rs`, `tools.rs`, `paths.rs`, `project.rs` over the shared crates `papote-plugin-common` and `plugins/shared/language-server`, [[Rust plugin#Design]]; version 0.0.4), the same navigation tools with the same arguments and answers, the same editor slots, and four agents written for TS/JS. This page says only what differs; for the shared design (the wasm component, LSP over `papote:plugin/process`, calls that never block, the timer `lsp`, positions, the idle stop, the capped `diagnostics`), see [[Rust plugin#Design]].

## What it covers
- **Files:** `.ts`, `.tsx`, `.mts`, `.cts`, `.js`, `.jsx`, `.mjs`, `.cjs`. The LSP `languageId` follows the extension (`typescript`, `typescriptreact`, `javascript`, `javascriptreact`). Files' `language_of` (`plugins/files/backend/src/extend.rs`) sorts these into `typescript` and `javascript`.
- **Syntax colouring** is the editor's own (`shell/src/editor/languages.ts`).

## The server
- **Program:** `typescript-language-server`, installed from npm (`npm install -g typescript-language-server typescript`), granted as `program:typescript-language-server` and `program:node` (no `homes`). **The server starts as the granted `node` running the package's own `.js` with `--stdio`, in the plugin's `/data` folder: never through npm's `.cmd` shim, and never with the repository as the current folder.** The reason is Windows: `cmd.exe` looks for `node` in the current folder first, so a shim started in the workspace would run a cloned repository's own `node.cmd` or `node.exe` as the person.
- **The probe.** One `node -e` run in `/data` (`PROBE` in `backend/src/server.rs`, with `${workspace}` as its argument, at most 10 s and inside the call's budget) finds three things: the workspace's real folder, the `.js` the `bin` of the typescript-language-server package names, and the `tsserver.js` of the TypeScript installed beside that package. It looks only in the PATH folders of the granted programs (the runner's PATH holds nothing else) and follows links. A server or a `tsserver.js` that turns out to lie **inside the workspace** is refused ("was found inside the workspace… the plugin runs only one installed outside it"). Without the server the error says to install it and use Detect again; without a TypeScript beside it, to install both globally or turn on the setting below.
- **Which TypeScript.** By default the server runs the one beside it, `tsserver.path` set to the `tsserver.js` found. The project's own `node_modules/typescript`, and the language-service plugins its tsconfig names, run only when the `sensitive` setting **Use the project's own TypeScript** (`useProjectTypescript`, default off) is on: that code runs as the person on open, and a value from the settings file applies only once approved.
- **Restarts and idle.** `useProjectTypescript` and `tsserverMemory` are read when the server starts, so a change of either stops the server and the next call starts it with the new value (turning the project's TypeScript off stops a project tsserver that was running). `idleMinutes` ("Stop the server after", advanced, default 10, 0 never) stops the server after that long without a tool or editor call, since the host never stops a plugin idle while its program runs; the next call starts it again.
- **Windows:** nothing runs the `.cmd` any more; the `node` of the granted programs is found by the host's `locate` ([[Plugin sandbox]]).
- **Root:** the probe's first answer, the workspace's real folder (`rootUri`). Any folder works: tsserver finds each file's `tsconfig.json` or `jsconfig.json` itself.
- **Network: none.** `initializationOptions.disableAutomaticTypingAcquisition: true`, since automatic type acquisition would run npm to fetch `@types/*`.
- **Options** (`config_of`): `hostInfo: "papote"`, `maxTsServerMemory` from the setting `tsserverMemory` (512–16384 MB, default 3072), and `tsserver.path` set to the TypeScript found above unless `useProjectTypescript` is on (`initialization_options`). `workspace/configuration` is answered `null` for every section, leaving the server's defaults.
- **A start has a budget** ([[Rust plugin#Design]]): the probe is one run of at most 10 s, and `initialize` gets what is left of 12 s for an editor handler or 50 s for a tool. A file over 4 MiB is refused before it is read, as for the Rust plugin.
- **Busy:** typescript-language-server sends no `experimental/serverStatus`, so the session is idle unless `$/progress` reports work (loading a project).

## The agent's tools
`typescript.status`, `definition`, `references`, `hover`, `symbols` and `diagnostics`, as the Rust plugin's (no `build` or `test`). The differences:
- **Paths** must have one of the extensions above; another file is refused with a sentence, never sent.
- **`symbol`:** a JavaScript name also holds `$`, so `parse` is not found inside `$parse`.
- **`symbols` with `query`:** tsserver's `navto` searches only the projects of the files it has open, so when nothing is open the plugin first opens one source file, found by `Host::project_file` (`backend/src/project.rs`): first under the folders the root `tsconfig.json` includes (its comments and trailing commas allowed), then under `src/`, then breadth first from the root, with a tool's own config at the top (`vite.config.ts`, `eslint.config.js`) last, since it belongs to a project of its own. At most 200 folders, skipping `node_modules`, hidden folders, `dist`, `target` and `.d.ts` files.
- **`diagnostics`:** tsserver checks **only open files**. Without `path`, the answer lists the open files and says to run `tsc --noEmit` for the whole project; it lists 200 diagnostics at most, errors first, with a `truncated` note (the cap is `papote-plugin-common`'s, the same as the Rust plugin's). Codes are written as `tsc` prints them (`TS2322`).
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
The plugin fills `files.editor.definition`, `type-definition`, `implementation`, `references`, `hover` and `diagnostics` for these languages.
