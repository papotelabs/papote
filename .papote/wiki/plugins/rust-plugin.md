# Rust plugin

The plugin `rust` (`plugins/rust`) lends what an IDE gives a Rust developer: a language server (rust-analyzer), the agent's navigation tools, `cargo` build and test in one call, four agents, and, in Files' editor, go to definition, hover and diagnostics. The [[TypeScript plugin]] follows the same design.

Syntax colouring of Rust is the editor's own (`@codemirror/lang-rust`, `shell/src/editor/languages.ts`): a Lezer grammar that knows tokens but not what they mean.

## Design

### The server, and how the plugin talks to it
- The backend is a **wasm** component (`plugins/rust/backend`, version 0.0.4). The part both language-server plugins share is the crate `plugins/shared/language-server` (`papote-language-server-plugin`: the `Driver` that owns the server's life, the start budget, the file-size bound and the runner as a `Host`; it has no `plugin.json`, so the catalogue skips it), on top of `papote-plugin-common` (which also holds the cap on `diagnostics` answers, `MAX_DIAGNOSTICS`, in `tools/diagnostics.rs`, so both plugins and the shared crate cut at the same place); the [[TypeScript plugin]] uses it too. The backend **spawns `rust-analyzer`** through `papote:plugin/process` (`spawn`, `write-stdin`, `read-stdout` with a wait, `kill`, a per-request `timeout-ms`) and speaks LSP over its stdin and stdout (`lsp.rs`: `Content-Length` frames, ids, replies matched to requests; the session in `server.rs`).
- **Started on first use**: a tool call, or an editor slot asked about a `.rs` file; not when the plugin is added. Opening a file is enough to start it, so a cloned repository's code does not run on open: rust-analyzer's build scripts (`cargo.buildScripts.enable`), proc macros (`procMacro.enable`) and check on save (`checkOnSave`, which builds and runs them too) are **off** until the person turns on the setting below (`config_of` in `backend/src/server.rs`).
- **Where it runs.** `cargo locate-project --manifest-path ${workspace}/Cargo.toml` and rust-analyzer both run in the plugin's own `/data` folder, **never in the repository**: cargo and the rustup proxies read their configuration (`.cargo/config.toml`, `rust-toolchain.toml`) from the folder they run in, and a repository's files must not choose what they run. `rust.build` and `rust.test` are the exception, by design: they are the project's own build and run in `/workspace` ([The agent's tools](#the-agents-tools)).
- **The trust check, while "Run this project's build scripts and proc macros" is off** (`trust.rs`). Switching off build scripts, proc macros and `cargo check` is not enough, since rust-analyzer still runs `cargo metadata` and `rustc`, which obey the repository's files. So before anything runs the plugin reads them, and **refuses to start rust-analyzer**, saying which file and key, when:
  - `rust-toolchain` or `rust-toolchain.toml` has a `path`, or a channel that is not a plain toolchain name;
  - `.cargo/config.toml` or `.cargo/config` holds a key outside an allowlist of data keys: `[env]`, `build.rustc` and the other `build.rustc*`, `build.rustflags`, `rustflags`, `target.*.runner`, `http.proxy`, credential providers, `unstable`, `include` and anything unknown are refused (`target.*.linker`, `alias`, `profile`, `build.target-dir` and the like pass);
  - a `rust-analyzer.toml` or a `rust-project.json` is present.
  Otherwise it starts with the wrappers off (`RUSTC_WRAPPER` and `RUSTC_WORKSPACE_WRAPPER` empty, in the runs and in rust-analyzer's `cargo.extraEnv`), the toolchain pinned to what the file named when it was read (`RUSTUP_TOOLCHAIN`), and `cargo.autoreload` off. `cargo.noDeps` is not set, so dependencies stay navigable. Papote's own `.cargo/config.toml` has an `[env]` table (`TS_RS_EXPORT_DIR`), so on this repository rust-analyzer does not start until the setting is on. Turning the setting on is the person's way to say they trust the project.
- **Setting `trustBuildScripts`** ("Run this project's build scripts and proc macros", default off, `sensitive`): lets that code run, as the person, with their files and network; with it on, `checkOnSave` (default on) applies. Off, diagnostics miss what build scripts generate and macros expand. A value from the workspace's settings file applies only once the person approves it ([[Plugin manifest]]).
- **Program**: `rust-analyzer` from the PATH (`rustup component add rust-analyzer`), granted with `program:rust-analyzer` and `program:cargo`, plus `program:node` and `program:ping` as `optional` items (detected). The sandbox gives a program's PATH only the folders of the granted programs, and the plugin-host tests that `rust.test` runs start `node` and a `.cmd` that calls `ping`, so both are granted. `node` makes the add card say the plugin can run any code. A test that needs any other program must be run through `papote.run_trimmed`.
- **Root:** `cargo locate-project --manifest-path ${workspace}/Cargo.toml --message-format plain`, run in `/data` (above), gives the host path of the workspace's `Cargo.toml`; its folder is the `rootUri`. The component only sees `/workspace` and rust-analyzer needs real paths, so this is how the plugin learns them. A workspace without a `Cargo.toml` gets "not a Cargo project", and nothing starts.
- **Paths** (`paths.rs`): the server's `file://` URIs become paths relative to the workspace (percent-decoded, Windows drive letters compared without case). A place outside the workspace (the standard library, a crate in `~/.cargo/registry`) keeps its absolute path, marked `external: true`.
- **Positions:** Papote's are a 1-based line and a 0-based UTF-16 column (`LineCol`); LSP's line is 0-based, so only the line moves by one.
- **Calls never block for long.** A call that waits past its limit has its component started again, which kills rust-analyzer ([[Plugin runtime]]), so a request waits at most `requestTimeout` (default **15 s**, 1 to 60). A first start runs inside the call's own budget (12 s for an editor handler, which the host cuts at 15 s; 50 s for a tool, which it cuts at 120 s): `cargo locate-project` and `initialize` each take at most what is left, so a slow first start fails with a sentence and the component and its server stay. While the server indexes, a tool answers `indexing: true` with the progress, and the agent tries again.
- **Notifications** (`publishDiagnostics`, `$/progress`) are read on each call and on the timer `lsp` (`papote:plugin/timers`, every 500 ms while the server runs).
- **Open files** are sent with `didOpen` and `didChange` from the saved text; the shared host refuses a file over 4 MiB before reading it.
- **Idle:** no `keepAlive`, and the host never stops a plugin idle while a program of it runs, so the plugin stops rust-analyzer itself: after **`idleMinutes`** (advanced setting, default 10, 0 never) without a tool or editor call. The next use starts and indexes it again: a large project takes tens of seconds to index, but an idle workspace does not hold 1–2 GB. The host's own idle stop can then end the plugin.
- **Settings that restart it.** Rust-analyzer reads `trustBuildScripts` only at its start, so a change of it stops the server and the next call starts it with the new value.

### Tool homes
The runner starts each program with a home folder of its own under `${data}/.papote-runs/` and a `PATH` of the granted programs' folders only (`crates/papote-core/src/plugin/program_env.rs`). With rustup, `cargo` and `rust-analyzer` are **rustup proxies** that look for `~/.rustup` in the home folder, and rust-analyzer runs `cargo metadata` and `rustc`, which need `~/.cargo` (the registry). So the plugin asks **`programs.homes`**: `{ "rust-analyzer": ["RUSTUP_HOME", "CARGO_HOME"], "cargo": [...] }` (rules in [[Plugin manifest#7. Permissions]]), and `network` for `https://index.crates.io` and `https://static.crates.io`. The network items stay on purpose: programs get `HTTPS_PROXY` with the plugin's credential and cargo honours it, so the grant is what lets rust-analyzer's `cargo metadata` fetch crates through Papote's proxy; without it that fetch gets 403.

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
| `diagnostics` | rust-analyzer's errors and warnings for a file, or for all; `cargo check`'s too only while `trustBuildScripts` is on. An answer lists 200 at most (the cap lives in `papote-plugin-common`), errors first, with a `truncated` note and the whole counts |
| `build` | `cargo check` (default), `build` or `clippy`; `packages`, `allTargets`, `denyWarnings` (clippy), `timeoutSeconds` (default and at most 110). Answers pass or fail, error and warning counts and each diagnostic's path, line, column, code and message (at most 50, duplicates dropped), never the raw log |
| `test` | `cargo test --no-fail-fast`; `packages`, `filter`, `scope` (`all`, `lib`, `tests`), `timeoutSeconds` (default and at most 110). Answers `passed`, `failed`, `ignored` (summed over every test binary) and each failing test's name with the first 15 lines of its output; when nothing compiled, `compiled: false` and cargo's first lines in `note` |

**`build` and `test`** (`cargo.rs`) need no rust-analyzer: they run `cargo` from the plugin's `cargo` grant and homes, in `/workspace`.
- Every run adds `--offline` (an agent's build never downloads: what the project needs is fetched when the person builds it, and a build waiting on the network would use up the call) and `--target-dir <target>/agent`, `<target>` being the project's target directory as `cargo metadata` reports it, so Papote's own `../papote-target` is followed (the one target folder agents share: the running app locks `<target>/debug`). `cargo locate-project` and `cargo metadata` run once per plugin instance and are kept.
- **Limits.** A tool call has 120 s, the host's limit, so `timeoutSeconds` is at most **110** and a run gets no more than what is left of a 115 s call budget; a longer run goes through `papote.run_trimmed`, as the timeout message and the tools' descriptions say. A killed run is an error saying so. Both tools run the project's build scripts, and `test` its tests, as the person; the descriptions say so. A conversation whose working folder is not the workspace's (a worktree) is refused, so a build is never the main checkout's.
- **Windows linker variables.** Without `ProgramFiles`, `ProgramFiles(x86)`, `ProgramData`, `windir` and `SystemDrive`, rust-lld cannot find `kernel32.lib`. On a Windows host (read from the drive of the manifest `cargo locate-project` prints), each variable the component's environment lacks is given as `--config "env.'NAME'='VALUE'"`; the drive comes from `SystemDrive` if present, else from that manifest's drive, and the folders are the standard names under it. The answer lists `envAdded`.
- Diagnostics come from `--message-format=json`, their paths relative to the workspace or absolute with `external: true` (resolved against cargo's `workspace_root`); test results from libtest's text, a failing test keyed by its binary so two binaries' same-named tests are not merged.

### The agents
In `agents/`, lent as `rust.writer`, `rust.reviewer`, `rust.tester` and `rust.debugger`. Each uses `rust.*`, `papote.run_trimmed` and `papote.guide`, and calls `papote.guide` for `rust` once before its first build or test run, since the guide's **Running cargo yourself** says how to run cargo here (the `envAdded` `--config` values, the `rust-version` toolchain, `cargo fetch` after a dependency change). They prefer `rust.build` and `rust.test` to cargo through `papote.run_trimmed` (kept for `cargo fmt` and the like). Files and git, as their files' `tools` list them (2026-12-09):

| Agent | Files | Git |
|---|---|---|
| `rust.writer` | `files.*` | `git.status`, `git.diff`, `git.log` |
| `rust.reviewer` | `files.read`, `files.search` | `git.status`, `git.diff`, `git.log`, `git.show`, `git.blame` |
| `rust.tester` | `files.*` | `git.status`, `git.diff` |
| `rust.debugger` | `files.*` | `git.status`, `git.diff`, `git.log`, `git.show`, `git.blame` |

None of them can commit or push.
- **writer:** writes and changes Rust code in the project's style; checks every change with `rust.diagnostics` and `cargo check`; uses `references` before changing a signature.
- **reviewer:** reviews a change (`git.diff`) without editing: correctness, error handling, `unsafe`, panics, API shape, tests and clippy; `references` to see what a change reaches.
- **tester:** writes tests where the project keeps them (`#[cfg(test)]`, `tests/`), runs them, and reports failures caused by the code instead of bending the test.
- **debugger:** goes from a failure (a panic, a failing test, a compile error) to its cause, and proves it before proposing the smallest fix.

### Files' editor
The plugin fills `files.editor.definition`, `type-definition`, `implementation`, `references`, `hover` and `diagnostics` (handlers served by the shared `Driver`, `plugin.rs`), so F12, Ctrl+click and hover work on `.rs` files ([[Code editor widget#Extension points]]).

## Tests
Native tests against a fake server (`tests.rs`, `cargo_tests.rs`, `trust_tests.rs`: command lines, the refusals before any run, the trust rules); the shared crate's own tests and fakes (its `testing` feature) cover the idle stop, the restart on a changed setting, the start budget and the diagnostics cap. The backend's `Cargo.toml` declares `rust-version = "1.89"` and documents `cargo +1.89.0` / `RUSTUP_TOOLCHAIN=1.89.0`. Core and runner: `sandbox_tests.rs`, `permissions.rs`, `reload_tests.rs`, `revoke_tests.rs`, `programs_tests.rs`; shell: `refused.test.ts`.
