# Review 2026-12-07: open points

What Papote's full code review of 2026-12-07 and its fixes of 2026-12-07 and 2026-12-08 left for the person to decide or finish; read it to pick what to do next. Each item says what it is, why it was not done (a decision, another crate, a tool missing) and where to look: a file, or the report (R = Rust, S = shell, P = plugins).

The review made 41 reports and the fixes 41 runs (Rust 20, shell 11, plugins 10), plus follow-ups: 886 findings (10 S1, 83 S2, 436 S3, 357 Q), all S1s closed. The reports, each with a `## Fixed` section per finding, are in `tmp/review/` (untracked), index `tmp/review/README.md`; the raw extract of what was left is `tmp/review/OPEN-raw.md`.
Nothing is committed. The whole workspace passes `cargo clippy`, `cargo test` (bar one `papote-guards` test, which still fails on `shipped_manifests.rs` alone), the shell's typecheck, lint, test and build, the SDK's checks and every plugin's. The earlier review's decisions are on [[Review 2026-12-05: performance, quality and open decisions#Spec contradictions and decisions]]; the release's work is on [[MVP scope]].

## Core: plugins and permissions

- **`develop` install mode.** The wiki ([[Updates and distribution]]) says `mode: "develop"` is refused `not-built` and the shell adds a folder with `plugin.sourceAdd`; the code matches the wiki, R1 wanted it built. Decide which. `papote-core/src/plugin/` install code (R1).
- **`claude.status` refresh and paths.** Any wasm plugin can ask `refresh: true` (runs Detect) and reads `cli.path` and `cli.configDir`; [[Claude plugin]] specifies both, so rate-limiting or dropping them is a design change (R1).
- **`plugin.viewOpened` for a plugin not added.** Refusing it would turn the `{}` answer [[Backend design]] gives into an error, and server tests open views of unadded plugins (R1, `gateway` view bookkeeping).
- **`grant_log` vocabulary.** Unifying `programs.always` and `program`, and giving an unblock an outcome other than `allowed`, change stored Activity rows and what the shell filters on (R1, `plugin/grant_log.rs`).
- **`RunPerson` label.** It is worded for one plugin, but [[Runner plugin]] fixes the sentence word for word and the shell's `state/hostLines.ts` repeats it (R1).
- **Look-alike plugin names.** Refusing names such as "Papote" at install is not decided (R2).
- **Semver pre-releases.** Plain ranges accept pre-releases, where npm excludes them; taking npm's rule would make a Papote pre-release build (`0.2.0-dev`) fail `^0.2.0` (R3, the range reader in `papote-core/src/plugin/`).
- **Root inside a plugin's own data folder.** The settings page may flag it as unusable, but `HostPlace` would need each plugin's folders; it is a public type the plugin host fills (R3, `plugin/root_paths.rs`).
- **Manifest items for the other OS.** `files.read:C:/…` on Linux is still read as the other OS reads it; refusing it would break a manifest written once for both OSes, and "does not apply here" needs a new field on the add card's view (R9, `plugin/permissions.rs`).
- **Narrow network globs.** `network:https://*.github.com` counts large when a `network:*` row exists; [[Permissions and approval levels]] says nothing about it (R9).
- **"Your Git token".** The sentence for `secret:git/token` is hard-coded because the wiki's table gives it; generalising passes the manifest's `SecretDecl` label into `Item::words` and changes every caller (R9).
- **Risk sizes view.** `RiskSizesView.declared` lists tools that declare a size, so the shell makes one `plugin.details` call per added plugin to fill the "Size a plugin tool" picker; listing every tool of the added plugins would spare them (S11 follow-ups, request for rust-engineer).

## Core: engine, agents and top level

- **`eprintln!` in `engine/compact.rs`.** The core logs to stderr; removing it needs a log port on `Ports` or a field on the result, both public-type changes. `engine/output_retention.rs` has the other one (R5, R6).
- **Two calls of one plugin in one workspace** share its process and its lends; document it or pass the lend per call, which changes the runner protocol (R6).
- **Core tools reachable by a lent agent.** Only `papote.*` globs are refused now; whether `delete_workspace`, `set_settings`, `create_workspace` and `call_agent` stay out of reach even when named is undecided (R7, `agent_file`).
- **`create_workspace {open}` and the home folder.** Drive roots and `..` are refused; refusing the home folder needs the core to know it (a `WorkspaceFolders` method or the server's check). Open decision 6 stands (R7).
- **Export redaction of hex runs.** Runs of 32+ hex characters are redacted for the window console only; redacting them in an export would hide every commit hash and digest in a shared transcript (R8, `secret_text.rs`, `HexRuns`).
- **Saved outputs of conversations outside any workspace** are never pruned. Options: the instance defaults in `prune_all_outputs` (30 days, 200 MiB for all), drop the text when `workspace.delete` moves the conversations out, or keep; the first changes `OutputStore::prune_outputs` (R19).
- **Notifications on workspace delete.** Conversation notices follow the conversation out and plugin notices are deleted; to confirm (R19).

## Server and providers

- **`expiresAt` on the install plan.** The shell now counts down from `expiresInMs`, so the field can be removed; it stays, documented as the server's clock, until you decide (R11, `PluginInstallPlanResult`).
- **`ANTHROPIC_API_KEY` from the environment.** `papote-server/src/provider_factory.rs:60` still reads it though [[Secrets]] says keys live in the secret store (R20).
- **Unknown `terminal_reason`.** A good result with a reason the CLI version does not know fails the turn as `other`, as the wiki's table says, so a newer `claude` adding a harmless reason fails turns until `TERMINAL_REASONS` lists it; log only instead? (R20, [[Claude Code provider]]).
- **`model_usage_since_last_result`.** Compactions are priced from it, and the CLI marks it `@internal`: if a release drops it, a compaction costs 0 (R20, `compact.rs` of the provider).
- **Junction swapped after the folder check.** A link retargeted after the check is no longer followed, but a real folder replaced by a junction is; closing it needs a different mechanism (R20, `resolve_cwd`).
- **Secret store with a lost key.** A vault store whose key is gone has no way out but deleting `secrets.json`: a reset method, or `set_password` without the current one after a confirmation. [[Secrets]] says neither (R18).

## Browser

- **DNS rebinding.** Names are now resolved and judged, but the answer can differ at connection time; closing it needs a loopback proxy that connects to the checked IP (R4, R17, `papote-browser/src/resolve.rs`).
- **A held `open` and its tool call.** Holding now refuses when two calls of the plugin run at once; tying it to the exact call needs the call id through `PluginHost::call_tool_titled` (R4, `requests_browser.rs`).
- **New windows run before they are paused.** Pausing every new window needs auto-attach and a real engine to test (R17).
- **One `ProgramChoice` for every workspace.** The `browser` program should travel with each call (`BrowserSource::call`, core, plugin host, server), and it is undecided whether workspaces with different `browser` settings get their own engine or the setting becomes app-wide (R17, R13).

## Plugin host, runner and SDK

- **`error.data.reason` in the SDK.** The WIT `run.request` error is a plain string; passing the reason needs a new import returning `{message, reason}` across the WIT, runner, SDK and `plugins/runner/backend/src/pump.rs` (R14).
- **Runner plugin backend.** It reads neither `papote/actsForPerson` nor the reason codes, so `allow`/`save` cannot check the person is asking and `pump.rs` still matches the core's English message (P4, R13, R14).
- **`papote-plugin-common`.** A non-blocking `initialize` (about a day of work across `session.rs`, `backend.rs` and both plugins) and the test fakes under a `testing` feature, also wanted to move the `diagnostics` cap there (R14, P10).
- **`hardening.rs` duplicated.** Git and Security carry the same 170 lines; move them to the SDK or to a `plugins/shared/git` crate, the question being whether the generic SDK should carry Git policy (R14, P3, P6).
- **Working folder sent to wasm plugins.** The host sends the absolute path; map it to `/workspace/…` or write the exception, as [[Agent protocol]] and [[Plugin sandbox]] disagree (R13).
- **Name lookups with no `tcp://` grant** stay off, so a plugin connecting by name to an ungranted host fails with no card. Keep, turn lookups on for all, or ask on the lookup (R15, `plugin-runner/src/lookups.rs`).
- **Plugin notifications** are bounded by a 16 MiB backlog only; say if a per-window rate is wanted too (R15).
- **File grant outside pre-opens.** A wasm plugin cannot request a grant for a path outside its pre-opens, so the Wiki plugin refuses a Folder outside `.papote` itself (P5, [[Wiki plugin]]).
- **File modes.** Files keeps the executable bit only for `#!` scripts; the rest needs a host call (P1).
- **15 s handler limit.** A pane push in [[Git plugin]] is limited to 12 s by it (P3).
- **`RunLink`/`TerminalLink`.** The registries share `PerPlugin<T>`; one link shape would change `papote-server`'s reads (R14).
- **`papote-core/tests/shipped_manifests.rs`** (another conversation's untracked file) uses `std::fs` and fails the `papote_core_uses_no_io_of_std` guard: skip core's `tests/` in the guard or read the manifests another way (guards run, `papote-guards/tests/guards.rs`).

## App

- **Dev build.** It still shows the "held by another program" toast and has no system-wide key alone; keep or silence (R16, `Flavour::takes_system_keys`).
- **Frame cannot call `launch`.** The check from a real frame (`__TAURI_INTERNALS__.invoke("launch")`) needs a running app (R16, `main_window::shell_only`).

## Shell

- **No visual pass.** None of the shell fixes was looked at in a browser: settings pages, cards, the editor, the log widget, graph node clicks, `content-visibility` focus rings, the install views and the Risk sizes tool picker.
- **Touch sizes** follow the window or the container; `Button.tsx:56` and `TagInput.tsx:74` stay on window breakpoints, rule 3 of [[UI component guidelines]] (S3).
- **Add rule suggestions and glob preview** in the approval-level editor are not built; build them or mark them "not built" on [[Permissions and approval levels]] (S1).
- **Virtualizing a long conversation.** `content-visibility` is the stopgap; a windowed list must keep scroll-to-bottom, `#m_…` anchors and find-in-page ([[Frontend performance principles]], S5).
- **Lens items.** A lens item runs only a `link`; sending `handler` as `action` like gutter marks needs a decision and a page change ([[Code editor widget]], S10).
- **Two nodes showing one document.** Only the view drawn last takes edits, though the wiki says they share a buffer (S10, `editor/`).
- **Diffs and regexp find** still run on the UI thread in Keep mine and a dirty buffer's `proposal.show`; a worker would fix it (S10).
- **View worker prelude.** The deny-list was checked against MDN, not `Object.getOwnPropertyNames(self)` under WebView2 (S10).
- **Import paths.** `RichText` should move to `ui/lib`, and about 25 files still import `isRecord` through `patch.ts` instead of `api/json.ts` (S2, S11).
- **Memory page stack.** The stacked chart in Monitor still draws a slope over a pause; its time, total and peak arrays are shared (P2, `pages/memory/model.ts` `stackKinds`).
- **Tests.** No render test yet for `SourceAddForm`, `SourceEditDialog`, `ShortcutRow`, `StorePage` and the update dialogs (S2), nor Bell, HeaderTabs' drag, Home (S6).

## Plugins

- **Git.** `credential.*` refuses every call, so a repository with `credential.helper=store` loses the Git tab: narrow to helper keys? Local pushes are refused entirely (P3, `hardening.rs`).
- **Runner.** Approvals per folder use the `wasip2` folder identity, unverified on Windows, and every script needs one Allow again (P4, [[Runner plugin]]).
- **Security.** Finding ids as a keyed hash would change committed allowlists (decision 12 of the 2026-12-05 review); `allow` by folder asks nothing, so make every `allow` ask or split a tool; Semgrep pinned by hash needs `pip-compile --generate-hashes` on Linux; `credential.helper` and `core.hooksPath` are not refused on purpose; `.npmrc` `registry` is still followed; the scanners image tag changed, is rebuilt on first use and was never run here (P6, [[Security plugin]]).
- **Docker.** The view's i18n and layout need a whole rewrite as its own task; ESLint for plugin views is a repository-wide decision (P7, [[Docker plugin]]).
- **Browser plugin.** Should `click`, `type` and `press` be medium size? `browser:` links now wait for Enter instead of "opens at once" (wiki updated); the full address on the link chip needs a detail field in `ResolvedLink` (P9, [[Browser plugin]]).
- **Rust and TypeScript.** `rust.build` and `rust.test` run project code with no approval: set `size: medium` or `large` in `plugin.json`; dropping `program:node`/`program:ping` would stop `rust.test` on Papote itself; Papote's `.cargo/config.toml` has `[env]`, so rust-analyzer will not start here until "Run this project's build scripts" is on (P10, [[Rust plugin]]).
- **Dashboard.** `views/page.ts` is 493 lines, near the cap (P8).
- **Mockups.** `check` cannot read `.papote/design/papote/generic`; `core-cards`, `log-filtered` and `marketplace-plugin` are to be looked at in the Mockups tab; the "working folder is gone" title variant and the per-question Notes field were left out (mockup run, [[Mockups plugin]]).

## Repository and environment

- **Toolchain.** `RUSTUP_TOOLCHAIN=1.88.0` in AIDE's shell overrides `rust-toolchain.toml` (1.89), so every plugin's `pnpm test`/`lint` and the Runner's builds fail in such a shell until the variable goes.
- **Uncommitted tree.** Nothing is committed and the tree mixes this work with another conversation's (`Topic::McpLinks`, `papote-mcp-client`, `papote-process`, `papote-provider-claude-code`). Decided 2026-12-08: it stays uncommitted for now; the person commits once the other conversation's work is done.
- **Never run.** The Terminal e2e suite was not run, Unix-only code was not compiled (no Linux target installed), and Docker images and scanners were never run.
- **Stale agent doc.** `.claude/agents/plugin-writer.md` says plugin `agents` are not served; `engine/agents.rs` loads them.
