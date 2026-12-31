# Rust

The Rust plugin runs **rust-analyzer** on the workspace (a Cargo project with a `Cargo.toml` at its top) and answers questions about the code with its tools. Prefer them to a text search when you need to know what a name **is**. A search finds every `parse`; `rust.references` finds the uses of *this* `parse`, through imports, re-exports and macros.

**A place** is `path` (relative to the workspace folder, `/`-separated) and `line` (1-based), and either `symbol` (the name on that line, where its first occurrence is taken) or `col` (0-based, in UTF-16 units). Give `symbol` when you can: it is more reliable than counting columns.

- `rust.status`: whether rust-analyzer runs, its version, the project's root and the indexing progress. Call it first when another tool says it is busy.
- `rust.definition`: where the symbol is defined. `kind`: `definition` (default), `type` (the definition of its type) or `implementation` (the impls of a trait, or of a trait method).
- `rust.references`: every use of the symbol, grouped by file, each with its line's text. `includeDeclaration` is false by default.
- `rust.hover`: its type, signature and docs, as Markdown.
- `rust.symbols`: with `path`, the file's outline (functions, types, impls, fields, nested); with `query`, a fuzzy search for a name across the workspace and its dependencies.
- `rust.diagnostics`: rust-analyzer's errors and warnings, with `cargo check`'s after a save, for one file (`path`) or for every file it has looked at. Right after a start they may be incomplete: the answer says when it is still indexing or checking. An answer lists 200 at most, errors first (`truncated` says so): give `path` for one file's whole list.

**Untrusted projects.** Until the person turns on *Run this project's build scripts and proc macros*, rust-analyzer runs no build script or proc macro, and does not start at all on a project whose `rust-toolchain.toml`, `.cargo/config.toml`, `rust-analyzer.toml` or `rust-project.json` could make it run a program of the repository: the tools then say which file and key. Tell the person; do not try to work around it. Those files are checked again before and after each time rust-analyzer loads the project: one changed while it runs stops it with the same answer, at the latest when it would load the project again. The toolchain a project names is pinned for rust-analyzer's life; one that names none is not pinned by the plugin: a rust-analyzer installed through rustup keeps the toolchain it started with, but one installed without rustup could take a toolchain file added later, until the next check stops it. While the project loads, a tool answers `busy` with "loading the project": call again in a few seconds. When `rust.status` shows a warning that the standard library cannot be loaded, the project's own code still answers but nothing from `std`: tell the person to run `rustup component add rust-src`.

**Indexing.** The first call starts rust-analyzer, which indexes the project before it can answer: from a few seconds to a minute on a large workspace. Meanwhile a tool answers `busy: true` with the progress: wait, then call again. Do not conclude that a symbol has no references from a busy answer.

Places outside the workspace (the standard library, a crate from the registry) come with an absolute `path` and `external: true`. `files.read` cannot open them.

- `rust.build`: `command` `check` (default), `build` or `clippy`; optional `packages`, `allTargets`, `denyWarnings` (clippy) and `timeoutSeconds`. Answers `ok`, the error and warning counts, and each diagnostic's `path`, `line` and `message`, never the raw log.
- `rust.test`: runs `cargo test`; optional `packages`, `filter` (a test name), `scope` (`all`, `lib`, `tests`) and `timeoutSeconds`. Answers `passed`, `failed` and `ignored`, and each failing test's name with the first lines of its output. When the code does not compile, `compiled: false` and cargo's errors in `note`. The tests see a `PATH` of the plugin's granted programs only: `cargo`, `rust-analyzer`, and `node` and `ping` when they were found when the plugin was added (or by **Detect again**). A test that needs another program fails here: run it with `papote.run_trimmed` and say which program was missing.

Each run takes at most 110 s (`timeoutSeconds`, default 110: a tool call has 120 s); a longer build or test run goes through `papote.run_trimmed`. Both run the project's build scripts, and `rust.test` its tests, as the person. A diagnostic's `path` is relative to the workspace, as the other tools give it, or absolute with `external: true` (a path dependency outside it). A conversation working in another folder than the workspace's (a worktree) is refused: run cargo there with `papote.run_trimmed`.

Prefer `rust.build` and `rust.test` to running cargo through `papote.run_trimmed`: they always add `--offline` (an agent's build never downloads; what is missing is fetched when the person builds) and `--target-dir <target>/agent`, `<target>` being the project's target folder as `cargo metadata` reports it (the one target folder agents share: the running app locks `<target>/debug`), and on Windows the `ProgramFiles`, `windir`… values rust-lld needs to find `kernel32.lib` when the sandbox lacks them (`envAdded` names them). Never make another target folder and never run `cargo clean`. They do not start rust-analyzer. Run `cargo fmt` and other commands with `papote.run_trimmed`.

**Running cargo yourself** (through `papote.run_trimmed`: a test that needs a program `rust.test` lacks, a crate that is its own Cargo project, which takes `--manifest-path`):
- Pass `--config env.<NAME>='<value>'` for each variable `rust.test` lists under `envAdded`, so linking finds the system libraries; without them it fails on `kernel32.lib`.
- Use the toolchain the root `Cargo.toml`'s `rust-version` names (`cargo +<version> …`) when the default one is older.
- After a dependency changes, run `cargo fetch` before `rust.build` or `rust.test`, which run offline.

Hand bigger tasks to the plugin's agents: `rust.writer` (write or change code), `rust.reviewer` (review a change, no edits), `rust.tester` (write and run tests), `rust.debugger` (find the cause of a failure).
