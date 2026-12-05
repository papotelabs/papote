# Rust plugin

The plugin `rust` (`plugins/rust`) lends what an IDE gives a Rust developer: a language server (rust-analyzer), the agent's navigation tools, `cargo` build and test in one call, four agents, and, in Files' editor, go to definition, hover and diagnostics. The [[TypeScript plugin]] follows the same design.

Syntax colouring of Rust is the editor's own (`@codemirror/lang-rust`, `shell/src/editor/languages.ts`): a Lezer grammar that knows tokens but not what they mean.

## Design

### The server, and how the plugin talks to it
- The backend is a **wasm** component (`plugins/rust/backend`). It **spawns `rust-analyzer`** through `papote:plugin/process` (`spawn`, `write-stdin`, `read-stdout` with a wait, `kill`, a per-request `timeout-ms`) and speaks LSP over its stdin and stdout (`lsp.rs`: `Content-Length` frames, ids, replies matched to requests; the session in `server.rs`).
- **Started on first use**: a tool call, or an editor slot asked about a `.rs` file; not when the plugin is added. Opening a file is enough to start it, so a cloned repository's code does not run on open: rust-analyzer's build scripts (`cargo.buildScripts.enable`), proc macros (`procMacro.enable`) and check on save (`checkOnSave`, which builds and runs them too) are **off** until the person turns on the setting below (`config_of` in `backend/src/server.rs`).
- **Setting `trustBuildScripts`** ("Run this project's build scripts and proc macros", default off, `sensitive`): lets that code run, as the person, with their files and network; with it on, `checkOnSave` (default on) applies. Off, diagnostics miss what build scripts generate and macros expand. A value from the workspace's settings file applies only once the person approves it ([[Plugin manifest]]).
- **Program**: `rust-analyzer` from the PATH (`rustup component add rust-analyzer`), granted with `programs.always: ["rust-analyzer", "cargo"]` plus `programs.detect: ["node", "ping"]`. The sandbox gives a program's PATH only the folders of the granted programs, and the plugin-host tests that `rust.test` runs start `node` and a `.cmd` that calls `ping`, so both are granted. `node` makes the add card say the plugin can run any code. A test that needs any other program must be run through `papote.run_trimmed`.
- **Root:** `cargo locate-project --workspace --message-format plain`, run in `/workspace`, gives the host path of the workspace's `Cargo.toml`; its folder is the `rootUri`. The component only sees `/workspace` and rust-analyzer needs real paths, so this is how the plugin learns them. A workspace without a `Cargo.toml` gets "not a Cargo project", and nothing starts.
- **Paths** (`paths.rs`): the server's `file://` URIs become paths relative to the workspace (percent-decoded, Windows drive letters compared without case). A place outside the workspace (the standard library, a crate in `~/.cargo/registry`) keeps its absolute path, marked `external: true`.
- **Positions:** Papote's are a 1-based line and a 0-based UTF-16 column (`LineCol`); LSP's line is 0-based, so only the line moves by one.
- **Calls never block for long.** A call that waits past its limit has its component started again, which kills rust-analyzer ([[Plugin runtime]]), so a request waits at most **15 s**. While the server indexes, a tool answers `indexing: true` with the progress, and the agent tries again.
- **Notifications** (`publishDiagnostics`, `$/progress`) are read on each call and on the timer `lsp` (`papote:plugin/timers`, every 500 ms while the server runs).
- **Open files** are sent with `didOpen` and `didChange` from the saved text.
- **Idle:** no `keepAlive`. The idle stop ends rust-analyzer with the runner, and the next use starts and indexes it again: a large project takes tens of seconds to index, but an idle workspace does not hold 1–2 GB.

### Tool homes
The runner starts each program with a home folder of its own under `${data}/.papote-runs/` and a `PATH` of the granted programs' folders only (`crates/papote-core/src/plugin/program_env.rs`). With rustup, `cargo` and `rust-analyzer` are **rustup proxies** that look for `~/.rustup` in the home folder, and rust-analyzer runs `cargo metadata` and `rustc`, which need `~/.cargo` (the registry). So the plugin asks **`permissions.programs.homes`**: `{ "rust-analyzer": ["RUSTUP_HOME", "CARGO_HOME"], "cargo": [...] }` (rules in [[Plugin manifest#7. Permissions]]), and `network` for `https://index.crates.io` and `https://static.crates.io`.

- **Core** (`crates/papote-core/src/plugin/`): `ToolHome` and `ProgramPermissions.homes` and their validation (`permissions.rs`); `StartConfig.homes` (`ProgramHome { program, variable, folder }`) and `program_homes` (`sandbox.rs`), resolved to `${home}/.rustup` and `${home}/.cargo` and refused when they reach the app data or the compiled code. Reload and update ask again for a new home (`reload.rs`); revoking a program drops its homes (`revoke.rs`).
- **Host** (`crates/papote-plugin-host/src/sandbox.rs`): when the server's own environment sets `RUSTUP_HOME` or `CARGO_HOME` to an absolute path, those win over the defaults.
- **Runner** (`crates/papote-plugin-runner/`): `prepare` checks each existing folder again after resolving links (`config.rs`); `with_homes` sets the variables on that program's runs only, over any the plugin set (`programs.rs`). cargo, rustc and rustup, run as rust-analyzer's children, inherit them.
- **Shell:** the add card and the confirmations using `GrantList` draw each home beside its program as a large label (`homesFor` in `state/sandboxLines.ts`, `ui/plugins/GrantList.tsx`).

### The agent's tools
Every position is `path` + `line` (1-based) and **either** `col` **or** `symbol`, the name on that line (its first occurrence), because agents count columns badly.

| Tool | Does |
|---|---|
| `status` | Server found or not, version, root, indexing progress, open files |
| `definition` | Where the symbol at a place is defined (`kind`: `definition`, `type`, `implementation`) |
| `references` | Every use of the symbol, grouped by file, with each line's text; `includeDeclaration` |
| `hover` | Its type and docs, as Markdown |
| `symbols` | A file's outline (`path`), or a search across the workspace and its dependencies (`query`) |
| `diagnostics` | rust-analyzer's errors and warnings for a file, or for all; `cargo check`'s too only while `trustBuildScripts` is on |
| `build` | `cargo check` (default), `build` or `clippy`; `packages`, `allTargets`, `denyWarnings` (clippy), `timeoutSeconds`. Answers pass or fail, error and warning counts and each diagnostic's path, line, column, code and message (at most 50, duplicates dropped), never the raw log |
| `test` | `cargo test --no-fail-fast`; `packages`, `filter`, `scope` (`all`, `lib`, `tests`), `timeoutSeconds`. Answers `passed`, `failed`, `ignored` (summed over every test binary) and each failing test's name with the first 15 lines of its output; when nothing compiled, `compiled: false` and cargo's first lines in `note` |

**`build` and `test`** (`cargo.rs`) need no rust-analyzer: they run `cargo` from the plugin's `cargo` grant and homes, in `/workspace`.
- Every run adds `--offline` (the sandbox refuses crates.io) and `--target-dir ../papote-target/agent` (the one target folder agents share: the running app locks `../papote-target/debug`).
- **Windows linker variables.** Without `ProgramFiles`, `ProgramFiles(x86)`, `ProgramData`, `windir` and `SystemDrive`, rust-lld cannot find `kernel32.lib`. When `cargo -vV` says the host is Windows, each variable the component's environment lacks is given as `--config "env.'NAME'='VALUE'"`; the drive comes from `SystemDrive` if present, else from the drive of the manifest `cargo locate-project` prints, and the folders are the standard names under it. The answer lists `envAdded`.
- Diagnostics come from `--message-format=json`; test results from libtest's text. A killed run (timeout, default 600 s, at most 3600) is an error saying so.

### The agents
In `agents/`, lent as `rust.writer`, `rust.reviewer`, `rust.tester` and `rust.debugger`. Each uses `rust.*` with `files.*`, `git.*` and `papote.run_trimmed`, preferring `rust.build` and `rust.test` to cargo through `papote.run_trimmed` (kept for `cargo fmt` and the like).
- **writer:** writes and changes Rust code in the project's style; checks every change with `rust.diagnostics` and `cargo check`; uses `references` before changing a signature.
- **reviewer:** reviews a change (`git.diff`) without editing: correctness, error handling, `unsafe`, panics, API shape, tests and clippy; `references` to see what a change reaches.
- **tester:** writes tests where the project keeps them (`#[cfg(test)]`, `tests/`), runs them, and reports failures caused by the code instead of bending the test.
- **debugger:** goes from a failure (a panic, a failing test, a compile error) to its cause, and proves it before proposing the smallest fix.

### Files' editor
The plugin fills `files.editor.definition`, `files.editor.hover` and `files.editor.diagnostics` (handlers in `editor.rs`), so F12, Ctrl+click and hover work on `.rs` files ([[Code editor widget#Extension points]]).

## Tests
Native tests against a fake server (`tests.rs`): the LSP framing, paths, positions, the session, the tools and the editor's handlers. Core and runner: `sandbox_tests.rs`, `permissions.rs`, `reload_tests.rs`, `revoke_tests.rs`, `programs_tests.rs`; shell: `refused.test.ts`.
