# TypeScript

The TypeScript plugin runs **typescript-language-server** (over the TypeScript installed globally beside it; over the project's own `node_modules/typescript` only when the person turned on *Use the project's own TypeScript*) on the workspace and answers questions about TypeScript and JavaScript code with its tools: `.ts`, `.tsx`, `.mts`, `.cts`, `.js`, `.jsx`, `.mjs`, `.cjs`. Prefer them to a text search when you need to know what a name **is**. A search finds every `parse`; `typescript.references` finds the uses of *this* `parse`, through imports, re-exports and aliases.

**A place** is `path` (relative to the workspace folder, `/`-separated) and `line` (1-based), and either `symbol` (the name on that line, where its first occurrence is taken) or `col` (0-based, in UTF-16 units). Give `symbol` when you can: it is more reliable than counting columns.

- `typescript.status`: whether the server runs, its version, the workspace's root, what it is loading and the files it has open. Call it first when another tool says it is busy.
- `typescript.definition`: where the symbol is defined. `kind`: `definition` (default), `type` (the definition of its type) or `implementation` (the classes implementing an interface, or a method's implementations).
- `typescript.references`: every use of the symbol in its project, grouped by file, each with its line's text. `includeDeclaration` is false by default.
- `typescript.hover`: its type, signature and JSDoc, as Markdown.
- `typescript.symbols`: with `path`, the file's outline (classes, interfaces, functions, methods, properties, nested); with `query`, a search for a name across the project.
- `typescript.diagnostics`: the type checker's errors and warnings, codes as `tsc` prints them (`TS2322`), for one file (`path`) or for every file the server has open. **It only checks files it has opened**: for the whole project, run `tsc --noEmit`. An answer lists 200 diagnostics at most, errors first (`truncated` says so): give `path` for one file's whole list. A file over 4 MiB (a bundle) is not given to the server.

**Projects.** tsserver works per `tsconfig.json` (or `jsconfig.json`): a file belongs to the nearest one above it, and references and searches stay within that project and the ones it references. A file in no project is checked alone, with default options, which may report errors the build does not.

**Loading.** The first call starts the server, which loads the project of the first file it is asked about: from a second to tens of seconds on a large monorepo. Meanwhile a tool may answer `busy: true`: wait, then call again. Do not conclude that a symbol has no references from a busy answer. The server stops after some minutes without a call and loads the project again on the next one.

Places outside the workspace (TypeScript's own `lib.*.d.ts` from a global install) come with an absolute `path` and `external: true`. `files.read` cannot open them. Files in the workspace's `node_modules` stay relative.

To build, check and test, run the project's own tools with `papote.run_trimmed`: read `package.json`'s `scripts` first, and use the package manager the lockfile shows (`pnpm-lock.yaml`, `yarn.lock`, `package-lock.json`, `bun.lockb`). The plugin does not run them for you.

Hand bigger tasks to the plugin's agents: `typescript.writer` (write or change code), `typescript.reviewer` (review a change, no edits), `typescript.tester` (write and run tests), `typescript.debugger` (find the cause of a failure).
