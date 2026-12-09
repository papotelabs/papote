# Plugin writer agent

Papote does not ship an agent that writes plugins for the person. The folder `plugins/plugin-dev` does not exist, and no agent file in `plugins/*/agents` writes plugins. This page says what exists today around the idea: how agents are found, what a plugin writer would have to know, and the rules the rest of the system already enforces. How agents are defined: [[Agent protocol]]; the pieces a plugin is made of: [[Plugin manifest]], [[Plugin SDK]], [[Plugin sandbox]].

## What exists

| Part | Where |
|---|---|
| Agent files lent by plugins | `plugins/<id>/agents/*.md`: docker `engineer`, mockups `designer`, rust and typescript `writer`, `reviewer`, `tester`, `debugger`, security `investigator`, wiki `writer`. Front matter fields in use: `name`, `description`, `model`, `effort`, `tools`. |
| `papote.call_agent` | Built in the core (`crates/papote-core/src/call_agent.rs`, `engine/call_agent.rs`): one agent hands a task to another inside the conversation ([[Agent protocol#Calling another agent]]). |
| `papote.propose_plugin` and the add card | Built: the agent proposes an installed plugin by id, the person presses Add ([[Core tools and cards]]). **Built 2026-12-04** (core, server and the card's shell part): it also accepts a plugin a source offers that is not installed yet (the card says it is installed from its source, then added), and `papote.search_plugins` lists what can be added, so the agent never guesses an id. |
| `papote.guide`, `papote.ask`, `papote.confirm`, `papote.notify`, `papote.run_trimmed` | Built core tools. A plugin's `guide` file is read on demand with `papote.guide`. |
| A developer agent | `.papote/agents/plugin-writer.md` writes the plugins under `plugins/` for Papote's own developers: a plugin's whole folder (manifest, backend, views, cards, agents) is its; the crates (the runner, the host and `papote-plugin-sdk` included) are `rust-engineer`'s, and `shell/` and `packages/` are `ts-engineer`'s (`CLAUDE.md`, 2026-12-09). It is a workspace agent of Papote's repository, not an agent Papote ships. |
| Papote's agent writer | `papote.agent-writer`, shipped since 2026-12-09, writes and improves a workspace's **agent files**, not plugins ([[Agent protocol#The agent writer]]). |

The catalogue is the folders given to the server with `--plugins-dir <dir>` (repeatable; a debug build with none reads the repository's `plugins/`), each holding `<plugin>/plugin.json` (`crates/papote-server/src/config.rs`). A broken folder stays listed with its error; a duplicate id is refused. A plugin's `${data}` and `${cache}` are outside its folder, per workspace. Customisations are plugin-shaped folders inside the workspace folder ([[Customisation]]).

## What a plugin writer has to know

All of this is what the code enforces today, and it is what a guide for such an agent would hold.

### The manifest and its reader
- A plugin is a folder `<id>/plugin.json`; the catalogue reads one level (`Catalog::load`, `papote-plugin-host/src/catalog.rs`). A manifest over 1 MiB is refused.
- The reader is strict ([[Plugin manifest]]): strict JSON, an unknown key is refused, `api` must be `1`, `version` semver, `id` lowercase letters, digits, `-`, `_` (no `__` or `.`; `papote`, `shell`, `conversation` reserved), a `handler` needs a `backend`, and a `view` or backend file that does not exist refuses the manifest. Store-page keys are lenient: an invalid one is dropped with a warning.
- `backend.kind` is `"wasm"` (default) or `"native"`. A `wasm` backend names `backend.component`, a relative path to a `.wasm`. A plugin of views and data needs no `backend`.
- Slots served: `shell.tab`, `shell.status`, `conversation.card`, `shell.pane`, `shell.command`, `shell.link`, `shell.menu`, `shell.viewer`, `shell.search`, and a plugin's own `offer` (`slot.call`, `slot.list`), `settings` and `requires`. Accepted but not served: the core slots `shell.widget` and `conversation.workingFolder` (`UNSERVED_CORE_SLOTS` in `crates/papote-core/src/plugin/contribute.rs`). `when` is evaluated by the shell (`shell/src/plugins/when.ts`) and, for `slot.call` and `slot.list`, by the core.
- `agents` in the manifest lists agent file patterns (`agents/review.md` or `agents/*.md`, no full glob, nothing outside the plugin folder; `agent_names` in `papote-plugin-host/src/assets.rs`).

### Permissions
Everything in `permissions` is granted on Add and the add card shows it all ([[Plugin manifest]], [[Plugin sandbox]]).
- A file root is a path variable alone or followed by folders, or a literal absolute path. No globs. `${workspace}` only if the workspace has a folder. `${home}` is refused when the app data is under it, so a plugin asks for `${home}/.tool`. Nothing may contain, equal or lie inside Papote's app data except the plugin's own `${data}` and `${cache}`.
- `unusableHere` warns of roots that would fail on this machine (reasons `os`, `appData`, `noHome`, `noFolder`).
- `network`, programs and secrets are enforced for a `wasm` plugin. `node` among the programs is a large permission.

### The component (`wasm` backends)
Details in [[Plugin sandbox]], [[Plugin runtime]] and [[Plugin SDK]].
- Single-threaded; calls are serialised per plugin.
- Files go through `wasi:filesystem` under fixed names (`/workspace`, `/cache`, `/data`, `/roots/<name>`); HTTP goes through the `permissions.network` allowlist, each redirect hop checked again.
- State is lost on a timeout or a trap: anything that matters goes into `${data}`.
- Answers up to 4 MiB per line (larger: `-32005`, reason `protocol`). Memory 256 MiB, tool call 120 s, handler call 15 s. A plugin's requests to the core are `settings.get`, `slot.call`, `slot.list` and, from a wasm plugin, `secret.read` and `claude.status`, or, from a native backend, `processes.owners`; any other is answered `-32601`.
- A backend is a Rust component for `wasm32-wasip2` exporting `papote:plugin` through `wit-bindgen` (`crates/papote-plugin-runner/wit/plugin.wit`; the model is `crates/papote-plugin-runner/test-plugin/`, built with `cargo build --target wasm32-wasip2 --release`). The optional crate `papote-plugin-sdk` gives the JSON-RPC and MCP plumbing ([[Plugin SDK]]). Compiled when added, the compile limited to 10 minutes.

### Views and cards
- A view is a module run in a Web Worker, bundled by its author into one self-contained file of at most 2 MiB. It draws a tree of library components ([[Remote rendering]], [[Widgets]]); no raw HTML, no CSS, no iframes yet. A message over 1,000,000 bytes stops the view, and a watchdog stops a stuck one.
- A card is a tool result with `_meta["papote/card"] = { kind, data, fallback }`. The plugin's `conversation.card` entry for that `kind` draws it from `data`; `fallback` is shown when the plugin is removed.
- `plugins/demo` is the worked example ([[Plugin SDK]]).

## What the system already guarantees

```mermaid
flowchart TD
    A[Agent writes a plugin folder] --> B[papote.propose_plugin id, reason]
    B --> C[Add card built from the manifest]
    C -->|Add| D[Grant recorded, plugin added]
    C -->|Decline| E[Declined by the person: reason]
```

- The card is built from the manifest on disk, never from what the agent says. The person presses **Add** or **Decline…**; `reason` is 1 to 300 characters. The grant is written only by Add, in SQLite, not in a file an agent can reach.
- Results an agent has to handle:

| What happens | Meaning |
|---|---|
| `unknown plugin` | The catalogue does not list the folder: it is read at server start, or the manifest was refused (a refused one is keyed `folder:<name>`). |
| `install failed: <why>` | A `requires` not met or a `conflicts`. |
| `Already added.` | A changed `permissions` block does not apply: the start configuration is built from the grant, and nothing compares a newer manifest with it. The plugin must be removed and added again by the person. |
| `Declined by the person: <reason>.` | The person refused. |
| A changed `kind` | Refused at start with "add it again". |
| `-32005`, reason `timeout`, `unavailable` or `protocol` | A loop, a trap, or a bad answer or line over 4 MiB. |
| A changed component hash | Starts under the same grant (an update); no new card. |

- A plugin reload (`plugin.reload`) re-reads a plugin already found; a new plugin folder needs a server restart ([[Plugin runtime]]).
- A plugin's file tools reach only the roots it was granted; the runner pre-opens nothing else.
- A native backend runs as the person with no sandbox ([[Plugin sandbox]]).

Plugin and agent pieces: [[Plugin anatomy]], [[Customisation]].
