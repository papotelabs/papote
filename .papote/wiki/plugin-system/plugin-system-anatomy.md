# Plugin system › Anatomy

A plugin is a folder whose `plugin.json` says what it lends; the core reads that file and nothing else to know what the folder is. This page is for a developer who has to find their way in a plugin's folder or choose its backend. Part of [[Plugin system]].

## The folder

Only `plugin.json` is required. The other names are the convention the bundled plugins follow ([plugins/git](file:plugins/git/plugin.json), [plugins/rust](file:plugins/rust/plugin.json)); the manifest holds the real paths.

| Path | What it is | Read by |
|---|---|---|
| `plugin.json` | The manifest ([[Plugin system › Manifest]]) | The core, at start and on Reload |
| `views/` | Sources of the views. The manifest names built `.js` or `.mjs` files (`dist/views/tab.js`), relative to the folder, at most 2 MiB each | The shell, through `plugin.view` |
| `backend/` | Sources of the backend (a Rust crate for a wasm one), built into `dist/backend/` | The host, from the path in `backend` |
| `agents/*.md` | Agent files, named by the `agents` globs | The core, which lends them to the workspace |
| `GUIDE.md` | The guide `guide` names, given to agents by `papote__guide` | Agents |
| `CHANGELOG.md` | The plugin's release notes; the release tool moves `[Unreleased]` under a dated heading ([prepare.mjs](file:tools/release/prepare.mjs)) | The release tool; not the core |
| `README.md` | For people reading the repository | Not the core |

A plugin with no `backend` is views and data only (state `no-backend`); a `handler` in `contribute` needs a backend to answer it.

## Backend kinds

| | `wasm` (the default) | `native` |
|---|---|---|
| Manifest | `"backend": { "kind": "wasm", "component": "dist/backend/git.wasm" }` | `"backend": { "kind": "native", "run": [...] }`, with `windows`, `macos`, `linux` argv that replace `run` on that system, and `keepAlive` |
| What runs | A WebAssembly component, inside `papote-plugin-runner`, with only what the plugin's recorded grant allows | Any program, run as the person, with no sandbox |
| Who may have it | Any plugin | A power plugin only |
| Written | In Rust, against the `papote:plugin` world ([plugin.wit](file:crates/papote-plugin-runner/wit/plugin.wit)): it exports `rpc.handle`, one JSON-RPC message in and out | In any language that speaks JSON-RPC, one message per line, on stdio |
| Example | Git | Monitor ([plugin.json](file:plugins/monitor/plugin.json)) |

- Without `kind`, the backend is wasm. An argv without `"kind": "native"` is refused: running without a sandbox must be written down ([manifest.rs](file:crates/papote-core/src/plugin/manifest.rs)).
- A bare first element of an argv (`node`) is a program on the `PATH` and must be declared in `permissions` as `program:<name>`; one with a `/` is a file of the plugin.
- The grant records the kind when the plugin is added. A later manifest with another kind does not start: the person removes the plugin and adds it again ([plugin_authoring.md](file:crates/papote-core/src/plugin_authoring.md)).
- What each kind can reach is in [[Plugin isolation]].

## Power

`"power": true` is a flag, not a third kind. It allows a native backend, views that run in Papote's own window (`"runtime": "page"`), and the `ui` and `frames` keys, which change Papote's interface ([manifest.rs](file:crates/papote-core/src/plugin/manifest.rs) passes `power` to each of these checks). The add card says so, and only the person can turn it on. A workspace's own plugin, written by an agent on request, lives in `.papote/plugin/` and is a power plugin.

## Example: the Git plugin

- `plugin.json`: a wasm backend `dist/backend/git.wasm`, views `dist/views/tab.js`, `pane.js`, `branch.js`, `finishCard.js`, and `guide: "GUIDE.md"`.
- `views/`: the TypeScript sources; `pnpm run build:views` bundles four entry files into `dist/views/` with esbuild ([package.json](file:plugins/git/package.json)).
- `backend/`: the Rust crate, built by `scripts/build-backend.mjs` into `dist/backend/`.
- `shared/`, `test/`, `scripts/`: code the views share, their tests, and build and smoke scripts; none is part of the contract.
- `GUIDE.md`, `CHANGELOG.md`, `README.md`.

The Rust plugin adds an `agents/` folder with four agent files; Monitor has a native backend (`dist/backend/papote-plugin-monitor`) and `keepAlive`.
