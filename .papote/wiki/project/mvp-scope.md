# MVP scope

What the first release of Papote is, what is left before it, and where each part of the design is described. What comes after the release is on the [[Roadmap]]. What must be done before the repository goes public is on [[TODO before going public]]. The release's open bugs and checks are on [[TODO summary]]. Unsettled questions are in section 10 of the [[Roadmap]].

## What the first release is

A local desktop app for Windows, for one use case: Dev, an AI IDE on a repository. It runs on Papote's own agent loop and on Claude Code. Linux and macOS are on the [[Roadmap]].

```mermaid
flowchart LR
  subgraph R1[First release]
    A[Tauri + Rust sidecar + TS frontend]
    B[Plugin host and sandbox]
    U[Updates: Papote's own]
    C[Providers: Anthropic, Claude Code]
    D[Dev core: Files, Git, Wiki, Claude]
    E[Helpers: Diagrams, Mockups, Screenshot, Dashboard, Security]
    F[Languages: Rust, TypeScript]
  end
  subgraph Later[Roadmap]
    H[Power plugins, safe mode]
    G[Runner]
    I[Plugin updates, remote sources, Share to catalogue]
    J[Remote boxes, auth, phone]
  end
  R1 -.-> Later
```

### Plugins that ship

The list is `tools/release-plugins/plugins.json`: a plugin not listed there is not bundled. It holds 15 plugins: the 13 of 0.1.0 to 0.1.2 and, from 0.1.3, Terminal (experimental) and Monitor.

| Group | Plugins |
|---|---|
| Dev core | Files, Git, Wiki, Claude |
| Helpers | Diagrams, Mockups, Screenshot, Dashboard, Security, Monitor (0.1.3) |
| Languages | Rust, TypeScript |
| Bundled but experimental | Browser, Docker, Terminal (0.1.3) |

Browser, Docker and Terminal are on the [[Roadmap]] but stay bundled. All three are marked `"experimental": true` in their `plugin.json`, so the Marketplace lists them only while Settings › Experimental's "Experimental plugins" is on. The Demo and dice-faces plugins are examples and do not ship.

Plugin updates and remote plugin sources are not in the release. Plugins come from the built-in source only; Papote's own update is built.

## What is left before the first release

Each item is to finish (an unfinished feature), to decide (a choice for the person) or to check (built, not yet tried where it will run). Remove an item when it is done. Work already listed on [[TODO summary]] or [[TODO before going public]] is not repeated here.

### Core and updates

- To decide: the small choices the builders left. The agent-call card shows nested messages by default, and its fold is kept in memory only. The `bell` icon and a Settings link carry no `?ws=`. The Claude Code limits' ranges (5 to 600 s, 1 to 240 min, 1 to 16, 512 to 32768 MB) are the builder's. Rename is not in the bulk menu. The shell waits 45 s (`SETTLE_WAIT_MS`) for an older server's boot news. The notice of the model that ran is not raised for nested runs or a skipped Settings default.
- To check, in the running desktop app: the dev loop; Claude Code signed out and at its rate limit ([[Claude Code provider]]); the `agent-call` card; Claude Code's limits as Settings; the model-that-ran notice; Rename; the command limits.
- To finish (decided 2026-12-04, being built): the Assistant of a conversation outside a workspace creates a workspace itself, `papote.create_workspace` and the **New workspaces go in** setting ([[Core tools and cards#`papote.create_workspace`]]). To check in the running app once built: a clone with and without git, an existing non-empty target, and the conversation continuing in the new workspace.
- To check: a real update of Papote end to end, from `papote-publish` to an installed app on a clean machine ([[Updates and distribution]]).

### The release's plugins

- Git: what [[Git plugin]] lists for the first release.
- Diagrams: the IPC check from the frame, in the running app ([[Diagrams plugin]]).
- Mockups: what [[Mockups plugin]] says is left to check.
- Files, Wiki, Claude, Dashboard and Screenshot: the open items are on [[TODO summary]].

### Security

- **Decision 2026-12-04: this release allows native backends** in power plugins. The manifest reader refuses a `"kind": "native"` backend unless the manifest says `"power": true` (`check_backend` in `crates/papote-core/src/plugin/manifest.rs`); with `"power": true` it is accepted, and the add card shows its warning. A native backend is the one path with no sandbox ([[Plugin sandbox]]). The separate confirmation step and safe mode stay on the [[Roadmap]].
- Settle or accept in writing each proposed mitigation of the [[Threat model]] and each leftover of the abuse review. The decisions still open are listed on [[TODO summary#Decisions to settle before the release]].
- Try the secret store paths never run: switching to the OS vault, Show and Copy, the locked line and toast ([[Secrets]]).
- Check junctions and symbolic links in a workspace ([[TODO summary]]).
- The CSP item is on [[TODO summary]].

### Performance

- Measure against [[Frontend performance principles]]: a long streaming conversation, many plugins in the shell, and a large file in the editor. Set the numbers the release must meet.

### Housekeeping

- Work through [[TODO summary]], then the bugs of the release's plugins. The Demo's items matter only as far as it is the SDK's example.
- Fix stale docs. Triage the open questions in section 10 of the [[Roadmap]] and the decisions on [[TODO summary]]: what blocks the release stays on the summary, the rest stays on the roadmap.
- To check: a real `tauri build` with the real TUF keys (`node tools/release-plugins/build.mjs --require-keys`, or `PAPOTE_BUNDLE_REQUIRE_KEYS=1`), then an install. `../papote-target/release/builtin-plugins` holds the 15 plugins (`node tools/release-test/release.mjs build`). The NSIS installer puts `builtin-plugins` beside `papote-server.exe`. `node tools/release-test/bundle.mjs check "%LOCALAPPDATA%\Papote\builtin-plugins"` is ok. The source "Papote (built in)" lists and installs a plugin with `remoteMarketplace` off ([[Updates and distribution]]).

## Index of the design

| Topic | Page |
|---|---|
| What Papote is, the vocabulary | [[Overview]], [[Glossary]] |
| Aim and UI practices | [[Design principles]], [[UI component guidelines]] |
| Window, tabs, panes, Home | [[App shell and workspace]], [[Boot screen]] |
| Addresses of the UI | [[URL format]] |
| `show:` links and the places catalogue (built 0.1.10) | [[Show links]] |
| Conversations, images, agent calls | [[Conversations and agents]], [[Prepared conversations]], [[Learning from conversations]] |
| How an agent reaches the person | [[Agent–user interaction]] |
| Changing a workspace while using it | [[Customisation]] |
| Frontend speed rules | [[Frontend performance principles]] |
| Model providers | [[Providers]], [[Claude Code provider]] |
| Agent loop and tools | [[Agent protocol]], [[Core tools and cards]], [[Token savings]], [[External MCP servers]] (built 2026-12-08) |
| Backend, contract, crates | [[Backend design]], [[Backend class diagram]], [[Deployment]] |
| Updates and distribution | [[Updates and distribution]] |
| What a plugin looks like | [[Plugin anatomy]], [[Plugin manifest]], [[Core slot handlers]] |
| Plugin runtime and rendering | [[Plugin runtime]], [[Remote rendering]], [[File selector]] |
| Writing plugins | [[Plugin SDK]], [[Plugin writer agent]], [[Architecture by example: Dashboard and Claude plugins]] |
| Security | [[Threat model]], [[Plugin sandbox]], [[Plugin isolation]], [[Secrets]] |
| Widgets | [[Widgets]], [[Code editor widget]], [[Log widget]], [[Diff widget]], [[Grid widget]], [[Graph widget]] |
| Shipped plugins | [[Files plugin]], [[Git plugin]], [[Wiki plugin]], [[Claude plugin]], [[Diagrams plugin]], [[Mockups plugin]], [[Screenshot plugin]], [[Dashboard plugin]], [[Security plugin]], [[Rust plugin]], [[TypeScript plugin]], [[Browser plugin]], [[Docker plugin]] |
| Planning | [[Roadmap]], [[TODO summary]], [[TODO before going public]] |
