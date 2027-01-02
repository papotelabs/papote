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

- Rust 1.90 or later (`rust-version` in `Cargo.toml`, edition 2024; `rust-toolchain.toml` makes rustup use 1.90.0), with the `wasm32-wasip2` target for the plugin backends: `rustup target add wasm32-wasip2`.
- Node.js 22.6 or later and pnpm (the root `package.json` pins the version in `packageManager`).
- The Tauri prerequisites for your OS, to build the desktop app.

`rust-toolchain.toml` pins 1.90.0 with rustfmt and clippy. `.cargo/config.toml` links with `rust-lld` on `x86_64-pc-windows-msvc`; Windows is the platform the scripts are written and used on.

**Supported OS: Windows.** The only installer built is the Windows NSIS one; macOS and Linux bundles are planned. Linux has had a first trial: on 2026-12-30 a debug build of the app started in an Ubuntu 24.04 container and most plugins worked, but it has not been tried on a real desktop session, and what is missing there is on the wiki's [Roadmap](.papote/wiki/wip/roadmap.md#platforms-and-remote). CI also builds and tests on `ubuntu-latest`, which shows that the code compiles and the tests pass there, not that the app is supported. macOS is untested.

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

CI (`.github/workflows/ci.yml`) runs these checks on every pull request. Its jobs run on `windows-latest` and `ubuntu-latest`. The required checks are "Rust", "Shell" and "Plugins", each on both systems ("Rust (windows-latest)", "Rust (ubuntu-latest)" and so on): all six must pass before a merge. It runs the workspace-level `cargo clippy` with `-D warnings`, so a warning fails it; the flag is not set in a config file. The workflow files are in `.github/workflows/`.

### Branches

Open every pull request against `dev`, the default branch. Betas (`0.2.0-beta.1`, …) are built from `dev`; when a beta is ready, `dev` is merged into `main` and the release (`0.2.0`) is built from `main`. A fix that cannot wait for the next cycle goes to `main` as a pull request of its own (`pnpm prepush --base origin/main`), is released as a patch (`0.2.1`), and `main` is then merged back into `dev`. Version numbers are described in the wiki page "Version numbering".

### Before you push

`pnpm prepush` (or `node scripts/prepush.mjs`) runs what CI fails on, for the files your branch touched only, so it is quick. Humans and coding agents run it before every push. It lists the files changed since the merge base with `origin/dev` (committed, staged, unstaged and untracked), then runs:

- the main check: how far behind the base (`origin/dev`) the branch is, and a conflict test (`git merge-tree`, the working tree untouched); a conflict fails, merge the base first;
- the 500-line limit on changed files (`guards.rs` for Rust, eslint's `max-lines` for TypeScript): split the file, never raise the limit;
- Rust touched: `cargo fmt --check`, `cargo clippy --locked --all-targets -- -D warnings`, `cargo test --locked` for `papote-guards` and each touched crate, then a check that `bindings/` did not change; a warning tells when an added line gates code on the OS (`cfg(windows)` and so on), which CI's other OS lints differently;
- a plugin or package touched: its `typecheck`, `lint` and `test` scripts and its backend's `cargo fmt --check` (`packages/plugin` is rebuilt first), and `papote-guards` when its Rust changed;
- `shell/` touched: `pnpm typecheck`, `pnpm lint` and `vitest run --changed <merge base>`; `tools/release/` touched: its tests; `scripts/` touched: their tests and eslint;
- a scan of the added lines for what Semgrep, CodeQL and Gitleaks flag (a process started through a shell, bidirectional control characters, token-shaped strings, a secret formatted into a message), and Gitleaks over your commits when `gitleaks` is on the PATH.

Flags: `--base <ref>` (default `origin/dev`; `origin/main` for a fix to `main`), `--full` (the whole `cargo test` workspace and all of the shell's tests), `--no-coverage` (by default, when TypeScript or JavaScript sources changed, it runs `node scripts/coverage.mjs ts` and fails when under 80% of the changed lines are covered, as Sonar would, and a duplication step fails when over 3% of the new lines copy a block of 100 tokens / 10 lines found elsewhere in the sources; this flag skips the coverage run and warns instead when sources changed with no test; `--coverage` is accepted and does nothing), `--plan` (print the steps and stop) and `--fail-fast` (stop at the first failure; by default every step runs). It ends with a table of the steps and exits 1 when one failed.

## Rules the design sets

The backend design (crate boundaries, "Every spawn goes through `papote-process`") sets these rules, checked by the `papote-guards` crate when you run `cargo test`:

- No IO crates in `papote-core`: it holds domain types and traits only; adapters do the IO.
- No raw `std::process::Command` or `tokio::process::Command` outside `papote-process`.
- No file over 500 lines.
- No `.rs` file left out of its crate: a `mod` line or a `Cargo.toml` target leads to each, in `crates/` and `plugins/`. Cargo skips the others in silence, so their tests never run.
- No code made for one plugin in the core (`crates/`, `shell/`, `packages/`): the core names no shipped plugin (its id, tools, slots, handlers, settings or files), in code or in the text it ships (prompts, tool descriptions, guides), and never behaves differently for one. When a plugin needs something from the core, the core changes in a general way that any plugin can use through its manifest (a field, a slot, a host capability, a contract component). Two guards fail on a core string literal that names a plugin, outside the tables that hold today's cases: `plugin_names.rs` in `papote-guards`, and `shell/test/pluginNames.test.ts` in the shell's tests. Make the code general rather than add a row, unless the word means something else there.

The design docs are being rewritten and will be published later.

### UI state comes back as the person left it

- What is shown (the selected item, the open sub-tab, an open page) goes in the address.
- Lasting choices (filters, sort, toggles, collapsed groups, sizes) and typed text are declared with `shell/src/state/kept.ts` in the shell, `keptState()` in a plugin view (`packages/plugin/src/view/kept.ts`): never a new `papote.*` key by hand. Their header comments are the manual.
- What an element owns and its owner never reads (a splitter's size, a scroll) is kept by naming the element with `keep`; a component keeps it through `useKept` (`shell/src/ui/lib/useKept.ts`).
- Never kept: secrets, consent answers, and what is transient (an open menu, hover, focus, a busy flag).

## The wiki is the specification

The design docs are being rewritten and will be published later. A change that departs from the design updates its page in the same pull request.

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

- A subject in the imperative that says what changes, with an optional area prefix naming the plugin, crate or file it touches.
- A body that says why.
- One concern per commit.
- No `Co-authored-by` or AI attribution line.

From the history (`git log --format=%s`):

```
Git: update the plugin for the new plugin APIs
CI: pin actions to commit SHAs, add Dependabot cooldown, cap the Sonar analyser's memory
README: publish the Docker setup animation it shows
Keep SystemDrive, SystemRoot and windir in a cleared environment on Windows
```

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

Papote's own agents are `crates/papote-core/src/agents/*.md` and each plugin's are `plugins/<id>/agents/*.md`. Add or improve agents so the next agent knows what to do in that area; Papote's Teacher can propose such edits from past conversations. A contribution that teaches the agents is as welcome as code.

## Licence

Papote is under the [Business Source License 1.1](LICENSE) (see also [NOTICE](NOTICE)). The plugin SDK (`crates/papote-plugin-sdk`, `crates/papote-plugin-common`, `packages/plugin`, `packages/plugin-common`, `bindings` and `crates/papote-plugin-runner/wit/plugin.wit`) is under the Apache License 2.0; each folder has its own `LICENSE`. The example plugins to read before writing your own live in their own repository, [papotelabs/papote-example-plugins](https://github.com/papotelabs/papote-example-plugins), with their own licence.
