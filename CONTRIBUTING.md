# Contributing to Papote

Papote is a desktop app: a Rust server and core (`crates/`), a Tauri app (`crates/papote-app`), a SolidJS shell (`shell/`) and plugins (`plugins/`). This page covers building it, testing it and sending a change.

- Bugs and feature requests: [GitHub issues](https://github.com/papotelabs/papote/issues).
- Security problems: do not open an issue; follow [SECURITY.md](SECURITY.md).
- Conduct: [CODE_OF_CONDUCT.md](CODE_OF_CONDUCT.md).

## First pull request: sign the CLA

Before your first pull request can be merged, you agree to the [Contributor License Agreement](CLA.md). The CLA check (`.github/workflows/cla.yml`) marks the pull request as failing until you post this comment on it, exactly:

```
I have read the CLA Document and I hereby sign the CLA
```

Comment `recheck` to run the check again. You keep the copyright in your contribution; the CLA grants the licences the project needs.

## Prerequisites

- Rust 1.89 or later (`rust-version` in `Cargo.toml`, edition 2024; `rust-toolchain.toml` makes rustup use 1.89.0), with the `wasm32-wasip2` target for the plugin backends: `rustup target add wasm32-wasip2`.
- Node.js 22.6 or later and pnpm (the root `package.json` pins the version in `packageManager`).
- The Tauri prerequisites for your OS, to build the desktop app.

`rust-toolchain.toml` pins 1.89.0 with rustfmt and clippy. `.cargo/config.toml` links with `rust-lld` on `x86_64-pc-windows-msvc`; Windows is the platform the scripts are written and used on. Which other platforms are supported is not stated in the repository.

## Build and run from source

```sh
pnpm install            # at the root: one workspace for the shell, packages/ and plugins/
pnpm build:plugins      # builds @papote/plugin and every plugin, backends included (wasm32-wasip2)
cd shell
pnpm dev                # shell in a browser + papote-server, see below
pnpm dev:app            # the desktop app, through `tauri dev`
```

- `pnpm dev` (`shell/scripts/papote-dev.mjs`) starts Vite on `127.0.0.1:1420` and `cargo run -p papote-server` with the demo provider, which needs no API key. Options are listed in the script's header (`--provider`, `--workspace`, `--data-dir`, `--port`).
- `pnpm dev:app` (`shell/scripts/papote-app-dev.mjs`) runs `tauri dev --no-watch`. It does not rebuild on a file change; Papote's "Rebuild and restart" asks the script to do it.
- `shell/scripts/clean-target.mjs` runs before `pnpm dev` and trims stale output in cargo's target folder, `../papote-target` beside the repository (`build.target-dir` of `.cargo/config.toml`; the plugin backends build into its `plugins/`) (cap in `PAPOTE_TARGET_MAX_GB`, default 30; `PAPOTE_SKIP_CLEANUP=1` skips it).
- The `rtk` binary shipped beside the server is fetched with `node tools/rtk/fetch.mjs debug --optional` (pinned in `tools/rtk/pin.json`); the dev-loop script does this after a rebuild.

## Tests and checks

Run these before opening a pull request.

| What | Command |
| --- | --- |
| Rust tests (also the architecture checks, see below) | `cargo test` |
| Rust lints | `cargo clippy --all-targets -- -D warnings` |
| Rust format | `cargo fmt --check` |
| Shell typecheck | `pnpm typecheck` in `shell/` |
| Shell lint | `pnpm lint` in `shell/` |
| Shell tests | `pnpm test` in `shell/` (vitest) |
| All plugins: typecheck, lint, tests | `pnpm check:plugins` at the root |

A plugin's `pnpm test` runs vitest, then `cargo fmt --check` and `cargo test` on its backend; its `pnpm lint` runs `cargo clippy ... -- -D warnings` on the backend (see for example `plugins/git/package.json`). `cargo test` also regenerates the TypeScript types in `bindings/` (ts-rs, `TS_RS_EXPORT_DIR` in `.cargo/config.toml`): commit them with the change that alters the Rust types.

CI (`.github/workflows/ci.yml`) runs these checks on every pull request, on Windows: the jobs "Rust", "Shell" and "Plugins" must pass before a merge. It runs the workspace-level `cargo clippy` with `-D warnings`, so a warning fails it; the flag is not set in a config file. The [CI pipeline](.papote/wiki/project/ci-pipeline.md) page describes every workflow.

## Rules the design sets

The [backend design](.papote/wiki/backend/backend-design.md) (crate boundaries, "Every spawn goes through `papote-process`") sets three rules, checked by the `papote-guards` crate when you run `cargo test`:

- No IO crates in `papote-core`: it holds domain types and traits only; adapters do the IO.
- No raw `std::process::Command` or `tokio::process::Command` outside `papote-process`.
- No file over 500 lines.

Other pages worth reading first: [design principles](.papote/wiki/design-principles.md), [plugin anatomy](.papote/wiki/plugin-system/plugin-anatomy.md) and the [MVP scope](.papote/wiki/project/mvp-scope.md) (what is built, what is left).

## The wiki is the specification

The design lives in [`.papote/wiki/`](.papote/wiki/), indexed by `.papote/wiki.json`. A change that departs from it updates the page in the same pull request.

## Architectural decisions

A change that makes or changes an architectural decision (a new crate or module boundary, a protocol or format, how data flows, a dependency of weight, a plugin API) is thought out and justified, not only coded. State:

- the problem;
- the options considered;
- the one chosen, and why;
- what it costs.

Explain it with a Mermaid diagram when the structure or flow is not obvious from words (GitHub renders ```` ```mermaid ```` blocks; Papote's wiki does too).

Put that reasoning in the design wiki page it affects, or in a new page, in the same pull request, and summarise it in the pull request description. For a large decision, open an issue to discuss it before writing the code.

## Changing dependencies

A change to any `package.json` (a new package or plugin, a dependency added or removed) runs `pnpm install` at the root and commits `pnpm-lock.yaml` with it. The Runner's build installs with `--frozen-lockfile`, so a stale lockfile stops the build. `pnpm-workspace.yaml` sets supply-chain guards (a one-day minimum release age, a provenance policy); an install can be refused by them.

## Commits and pull requests

The repository's history is a single squashed commit ("Papote"), so it shows no commit convention yet. Until one is set: a short imperative subject that says what changes, a body that says why, one concern per commit.

### Keep a pull request to one goal

One pull request, one goal. Do not mix several aspects of the project in one (a core change, a new plugin and a UI restyle together): split them. Enormous pull requests are hard to review and are likely to be sent back to be split. For a large change, open an issue first and agree on the approach.

### What a pull request includes

- A clear description: what you did and, above all, the goal it achieves (the problem solved, for whom, why this way), and how you tested it. [The pull request template](.github/PULL_REQUEST_TEMPLATE.md) has the sections.
- If an agent did the work, the history of the conversation, attached as a file. In Papote, use the conversation's **Export conversation** action: it saves a `<title>.papote-conversation.json` file. Drag that file into the pull request description or a comment. If several conversations were involved, attach each.
- Before attaching, read the export for anything private (secrets, personal paths, customer data): it is published with the pull request.

## Working with AI agents

AI-assisted development is welcome; Papote is itself developed largely with agents running inside Papote. The code an agent writes meets the same bar as any other:

- The architectural principles: [the rules above](#rules-the-design-sets) and the design wiki.
- Quality: `cargo fmt`, clippy with `-D warnings`, no file over 500 lines, no dead code, readable names.
- Tests: new behaviour comes with tests, and all the checks above pass.

You are responsible for what you submit, whoever wrote it.

The root [`CLAUDE.md`](CLAUDE.md) holds the project rules, and `.papote/agents/` defines the workspace's agents: `rust-engineer`, `ts-engineer`, `plugin-writer` and `papote-wiki-writer`. Papote's own agents are `crates/papote-core/src/agents/*.md` and each plugin's are `plugins/<id>/agents/*.md`. Add or improve agents so the next agent knows what to do in that area; Papote's Teacher can propose such edits from past conversations. Put a rule in `CLAUDE.md` only when every agent needs it. A contribution that teaches the agents is as welcome as code.

## Licence

Papote is under the [Business Source License 1.1](LICENSE) (see also [NOTICE](NOTICE)). The plugin SDK (`crates/papote-plugin-sdk`, `crates/papote-plugin-common`, `packages/plugin`, `packages/plugin-common`, `bindings` and `crates/papote-plugin-runner/wit/plugin.wit`) is under the Apache License 2.0, and the example plugins `plugins/demo` and `plugins/dice-faces` are under the MIT License; each folder has its own `LICENSE`.
