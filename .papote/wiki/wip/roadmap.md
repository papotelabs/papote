# Roadmap

Papote is released publicly as a local Windows app for one use case, an AI IDE on a repository (releases 0.1.12 to 0.1.16 so far, before 1.0). Next come hardening the releases, then workflows, customisation, more providers, other platforms and remote boxes. Each item below is one thing that is still missing; when it is done it is removed, not ticked.

**Checked against the code, the release notes and the feature pages on 2026-12-18; the README, conversation renaming and Terminal lines checked again on 2026-12-21.**

## For the next releases

- Keep the updater key and the TUF root keys offline, backed up in two places, with who holds them written down; the TUF `.der` keys are unencrypted in a fixed folder today ([[Marketplace and updates]]).
- Build the release from CI: the workflows are CI, CLA, CodeQL, Security and Sonar only; `tools/release/` is run by the person (only the timestamp refresh runs in a workflow, in the releases repository).
- Try the installer on a clean machine with no dev tools: first run with no provider, and a `release.mjs build` after a `rotate-root` that changes a key.
- Decide Windows code signing: the NSIS installer is unsigned, so SmartScreen warns.
- Run the Security plugin's scanners on the installer and the bundled plugins for secrets, private paths and personal e-mail.
- **Security: a false "all clear" for the dependency audits and Trivy.** Selecting one of them in the Security tab's list, or passing its id as `scanner` to `security.scan`, leaves out its own findings, so its row can say "0 findings" when it found some; **All scanners** lists and counts them. Cause: the parsers tag a finding's `foundBy` with the program (`cargo-audit`, `npm-audit`, `pnpm-audit`, `trivy`; [parsers.rs](file:plugins/security/backend/src/parsers.rs), [sarif.rs](file:plugins/security/backend/src/parsers/sarif.rs)), while the filters and counts compare it with the scanner's id (`dependencies`, `trivyConfig`, `trivyImage`): `page` in [tools.rs](file:plugins/security/backend/src/tools.rs), `inScope` and `openCounts` in [model.ts](file:plugins/security/views/model.ts). Results already kept on disk carry the old tags. Read in the code on 2026-12-30, not yet reproduced on screen.
- Write the install notes the README lacks: where the logs are and where to report bugs.
- Run what has never been seen: the Terminal end-to-end suite, Unix-only code, the Screenshot desktop route, the Claude tab's signed-out and missing-CLI sentences, `rust.test` from an agent turn, the secret store's OS-vault switch with **Show** and **Copy**, Claude Code signed out and at its rate limit.
- Run Papote's own update end to end with a turn running, `on-quit`, the beta channel and a data migration ([[Marketplace and updates]]).
- On the first outside pull request, check that signing the CLA by comment turns its check green and writes `signatures/cla.json`.
- Measure a long streaming conversation, many plugins and a large file in the editor, and set the numbers the release must meet ([[Frontend performance principles]]).
- Write the user docs (getting started, providers and keys, workspaces, the shipped plugins), the plugin author docs, the threat model, and the plugin READMEs, which are four-line stubs.

## Decisions to settle

Each needs one rule, written on the page that owns it.

- **Workspace trust.** Should Papote ask whether the person trusts a folder before it loads that folder's `.papote/instructions.md`, `.papote/agents/*.md` and `.papote/agents/overrides/`, and start its conversations at a stricter level until then? Today these files enter the prompt as trusted text from the first message with no approval, an agent file chooses its tools but never the approval level, and at the default level (*Only most important*) an agent runs programs with no card ([[Approval levels]]). The Rust plugin already runs nothing of the repository on open: it refuses to start rust-analyzer when `rust-toolchain.toml` or `.cargo/config.toml` could run a program, and keeps build scripts and proc macros off until the person approves the setting (checked 2026-12-29).
- **`papote.create_workspace` with `open`** has no card and takes any absolute folder, the home folder included ([[Conversations outside a workspace]]).
- **Grants that should shrink.** A manifest that asks for less keeps the wider recorded grant ([[Plugin grants]]).
- **Wiki plugin grant.** `files.write ${workspace}/.papote` is wider than the wiki needs.
- **Revoking `terminal`** refuses later requests but ends no running session.
- **Terminal share.** Share set to Read hands an agent the whole history from before the share.
- **Browser.** Localhost on any port opens without asking; the proxy forwards a plain-HTTP `Host` unchecked and CONNECT does not check SNI.
- **Shell.** A `ui-dialog` can pose as Papote (no origin mark); a notification button's label is the agent's words with the command only in the tooltip.
- **Terminal profiles.** The profile lookup finds `.bat` and `.cmd` files that `papote-process` refuses on the ConPTY path.
- **Security plugin finding ids** are 64 bits of unsalted SHA-256 and sit in committed allowlists, so a weak secret can be brute-forced.
- **Junctions.** Every junction is refused, so a plugin cannot work in a pnpm `node_modules` tree on Windows; allow some, or accept it.
- **`claude.status`.** Any wasm plugin can ask for a refresh and read the CLI path and config folder.
- **Threat model leftovers.** The desktop updater does not check the TUF timestamp and snapshot, so a replayed feed goes unseen; hard links reaching outside a pre-open; a component's own DNS lookups ([[Plugin isolation]]).

## Next features

- A permission card raised after a tool call has already returned does not hold the turn, so the conversation shows no **Needs you** while the card waits; a card raised while the tool runs already does ([[Cards and questions]]).
- An agent starts another conversation and runs it without the person validating, when its level allows; `call_agent` mode `new` only prepares one, and `papote.send_message` starts a turn in an idle conversation only after a card at every level ([[Agent calls]], [[Prepared conversations]]).
- A development process for a huge task: a project-owner agent writes specs, splits them into stories, then dev, then test ([[Agents]]).
- Automatic compaction between steps past a threshold, **Compact and retry** on a `context-full` card, summaries in chunks; compaction is by hand only ([[Compaction]]).
- Providers: an OpenAI-compatible adapter for any URL, Ollama at an address other than `127.0.0.1:11434` (`OLLAMA_HOST` is not read), **Add provider** with a key, a rate-limit choice (wait, retry once, keep retrying), and on a budget stop the choices to raise the budget or switch model ([[Providers and models]], [[Usage and caps]]).
- `call_agent` running several at once (one after another today) and a `review` flag that leaves the call pending ([[Agent calls]]).
- Skills, agent memory and todo tools; personal agents in `~/.papote/agents/` ([[Agents]]).
- Customisation as a loop: ask, one change as a plugin-shaped folder, preview, **Keep** or **Discard**, with history, Undo and **Share to catalogue**; none of it exists yet.
- Workflows (the "wf plugin"): named chains of agent, command, pause, notify and http steps, started by hand, on a schedule or on an event, run by the core; there is no `plugins/workflows` and no workflow crate ([[Automations]] is the unattended-run part that exists).
- Home and shell gaps: starters (Dev first), a notice when a workspace folder is gone, search in the text of messages, a **Usage** pane and a `/new/<starter>` address.

## Plugins and the platform

- **Plugin updates and catalogue.** Root-key rotation of a badge source with a "Key renewed" row, pinning a plugin, compatibility resolved across several plugins, data snapshots before a migration ([[Marketplace and updates]]).
- **SDK.** Publish `@papote/plugin` to npm after one worker per card instance and an instance id on `view-event` ([[Plugin system › SDK]], [[Plugin system › Remote rendering]]).
- **Slots.** Contribution toggles and the person's choices on `one` and `chain` slots, conflicts found at add or update, richer slots (badges, bottom and global panes) ([[Plugin system › Core slots]]).
- **Runtime.** WASI 0.3 asynchronous exports so a long tool call does not block the plugin; `card.raise` and `card.update`; a file watcher for local folder sources ([[Plugin system › Runtime]]).
- **Plugin interface file.** The doc comment of `interface browser` in [plugin.wit](file:crates/papote-plugin-runner/wit/plugin.wit) still says a request made while serving no view of the person's is refused, which `browser.check` no longer is (any view of the plugin may ask, acting for the person or not). The file's hash is pinned by a test fixture ([[WIP]], the `test-plugin` entry), so changing the comment needs that fixture rebuilt and its stamp rewritten.
- **Plugin writer.** A personal plugins folder `~/.papote/plugins/` and a core check tool for a plugin folder ([[Plugin system › Writing a plugin with an agent]]).
- **Widgets.** A calendar widget, a data table beyond `ui-table` (column filters, edit mode, raw view, as in the Mockups plugin's `ui-lib/data-table` set), an unsaved-buffer backup in the code editor, and a visual code viewer plugin ([[UI guidelines › Component library]]).
- **Dashboard.** A page-runtime panel has no `saveConfig`; the add card's **Add** stays enabled in a workspace with no folder ([[Dashboard plugin]]).
- **Runner.** A plugin answering view calls while a tool call waits; preview of the running app; port detection; script detection from `package.json`, `Cargo.toml` and others; a status item and palette commands; build steps and `ready` conditions; **Debug with agent**.
- **Files.** Replace across files, watching the folder instead of the 2 s look, a local history of replaced versions, the edge-states strip for huge files, **Open with…** gaps.
- **Git.** Stash, a branch against another with a commit list, push over SSH and credentials (a `credential.helper=store` repository loses the Git tab), pull-request review ([[Git plugin › Worktrees]]).
- **Wiki.** A **This page** pane with the outline, a `page` card, in-page find, tools writing in the conversation's working folder.
- **Claude.** Sign-in from the plugin and an opt-in usage endpoint.
- **Rust and TypeScript.** Semantic colouring in the editor through a Files slot, `rename` and `call_hierarchy` tools, one language server for all workspaces.
- **Browser.** Page tabs in the tab, lending `ui-browser` to other plugins, deleting a conversation's screenshots with it; run the engine on macOS and Linux.
- **Browser, known limits** (from the plugin's review on 2026-12-31). An agent's `open`, `wait_for` or `request_access` still holds up a new tab and an address typed in the bar (the calls the runner relays, tab list and Stop sharing among them, no longer wait: [[Plugin system › Runtime]]); Escape does nothing in the address bar; on two occasions a tab whose page failed to load kept its spinner for 10 to 15 s, cause not confirmed; the plugin has its own copy of the marking helpers, which the SDK should share.
- **QA scenarios.** Very long typed text in the Conversations, Diagrams, JSON editor, Dashboard and QA error scenarios can freeze a QA run.
- **Terminal.** An agent tool for `share` (agents already open, type into, read and close sessions), and Activity entries for create, write and close.
- **Security.** The leak watch raising a bell entry, **Investigate…** on one finding (only **Investigate all findings** exists), a scanner settings dialog.
- **Docker, Screenshot, Mockups, Diagrams.** Try Docker against a real engine; Screenshot capture on macOS and Linux; a Mockups viewer; a Diagrams SVG export.

## Platforms and remote

- Linux and macOS bundles and updates: only the Windows NSIS installer is built; Apple notarisation if macOS ships ([[Desktop app (Tauri)]]). A Linux bundle needs its own step that places `papote-server`, the plugin runner and `rtk` beside the app, and the release scripts expect `.exe` names.
- **Linux desktop gaps.** In an Ubuntu 24.04 container on 2026-12-30, a debug build of the app started, drew its window and closed cleanly, and most plugins worked. Still missing there: spell check; clicks on a desktop notification, and removing the old ones; the guard on where the main window may navigate; capturing the whole screen (Screenshot). Never tried: a real desktop session, Wayland, a release build, the lookup of the default browser.
- **Rust plugin on Linux.** A build script that compiles C (the `cc` crate) finds no `cc` or `ar`, since a plugin's programs get a `PATH` of the granted programs' folders only; a system with no `/usr/bin/cc` (NixOS) cannot link.
- A second sandbox line: a separate OS user for programs with a firewall keyed on it, and per-OS walls around the runner (AppContainer and a Job object, bubblewrap and Landlock) ([[Plugin isolation]]).
- Remote boxes: one isolated Docker box per user reached by a phone app; hosted updates, the server image on GHCR ([[Remote backend]]).
- A phone app and phone-width top bar.

## Dependency majors held back

Dependabot's major updates of 2026-12-19 (#108, #111) were closed, and `.github/dependabot.yml` ignores these majors until each is ported in a pull request of its own. None fixes a security advisory (`cargo audit` and `pnpm audit`, 2026-12-19); patch and minor updates of the same crates still come. Remove a package's `ignore` entry when its port starts.

- **SolidJS 2.0** (from 1.9): a rewrite of the reactivity the shell and the SDK's `ui-*` components are built on.
- **TypeScript 7** (from 6): the native compiler ships no `bin/tsc` JavaScript, which `packages/plugin/scripts/build.mjs` loads; every `typecheck` script moves with it.
- **@types/node 26** and **jsdom 31**: move with the Node version CI and the app run on (22 today), and the shell's test setup.
- **wasmtime 41+** (from the 36 LTS line, kept patched): the plugin runner's exact pins, `preopen.rs`'s hashing and the WASI host move together; the next LTS (48) is the target. **wit-bindgen 0.57** and **wasip2 2** change what every plugin backend is built against, so they go with an SDK release.
- **windows 0.101**, **windows-registry**, **global-hotkey 0.11**, **tauri-winrt-notification 0.8**: Windows API changes in the app and the process crate, best taken with a Tauri update.
- **rusqlite 0.44**, **ulid 3**, **jiff 1**, **toml 1**, **getrandom 0.4**, **process-wrap 11**, **tokio-tungstenite 0.30**, **dirs** (Monitor): API changes to port crate by crate.
- **sha1 and sha2 0.11**: the hashers no longer implement `io::Write`, used to hash files with `io::copy` (papote-plugin-host's `files.rs` and others).

## Later and ideas

- Performance: the engine re-reads every image of the history from the store each step and clones the whole history twice; `prune_outputs` measures every stored output after each command; `activity.usage` over all rows on one connection; the shell rebuilds every `ui-markdown` block on each change.
- Code quality: `eprintln!` in `engine/compact.rs` and `engine/output_retention.rs` instead of a log port; files over the 500-line guard in the Security and Wiki plugins.
- Redo the old design pages not yet ported ([[WIP]]).
- Git and Security plugins refuse a workspace path given with Windows 8.3 short names (rare; only their tests were fixed).
- Open questions: how Papote's version and its data version relate, who operates a plugin artifact server, whether a plugin source may be removed while one of its plugins is added.
