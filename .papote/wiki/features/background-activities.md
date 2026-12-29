# Background activities

A background activity is work Papote or a plugin does that no screen shows: a plugin being compiled, a repository being cloned, a fetch, an update downloading. The **background tray** at the right end of the status bar tells the person that such work runs and what it is. Part of [[Features]]. *Checked against the code on 2026-12-20.*

## What the person sees

- An icon after the status bar's own items and Do not disturb, before the power plugins' `statusBar.right` views ([StatusBar.tsx](file:shell/src/ui/frame/StatusBar.tsx), [BackgroundTray.tsx](file:shell/src/ui/frame/BackgroundTray.tsx)). A greyed check in a circle while nothing runs (no spinner: nothing loads); a spinner in the accent, turning, while something does, with what runs written beside it (the icon alone in a narrow window).
- A press opens a popover listing each activity: its label, its detail, who runs it (Papote's part or the plugin's name), for how long, the time left when it gave an estimate, and a bar when it gives a progress. Escape or a press outside closes it.
- A workspace shows its own activities and those tied to no workspace. An activity shows only 400 ms after it began, so a short one never flickers the icon ([background.ts](file:shell/src/state/background.ts)). The button's name says how many run; a change of that count is read aloud once it has held for a second.
- While the client is not connected, the popover says so instead of listing.

## Rules

- **Agent turns are never activities**: the conversation list shows those.
- **Display only, so no permission.** A plugin is bounded instead: its texts are put on one line, stripped of hidden characters and cut; its source and workspace are filled by Papote, never by the plugin.
- **Nothing is stored.** Activities live in the server's memory ([background/](file:crates/papote-core/src/background/mod.rs)) and end with what declared them: a Papote guard when dropped, a client connection when it closes, a plugin backend's process when it stops, a view when it goes.
- A view's activity is accepted only for a plugin added to that workspace.

| Limit | Value |
|---|---|
| Label | 80 characters, cut with `…` |
| Detail | 200 characters |
| Per plugin, per workspace (backend and views together) | 8 at once |
| Per part of Papote, per workspace or outside any | 32 at once |
| One plugin view | 4 at once (the shell's check) |
| All together | 256 |
| Estimate | at most a week ahead |

## Who declares them

| Declarer | How | Code |
|---|---|---|
| Core and server | A `BackgroundGuard` from the registry, held while the work runs | [registry.rs](file:crates/papote-core/src/background/registry.rs), [background_methods.rs](file:crates/papote-server/src/background_methods.rs) |
| Plugin host | Compiling a plugin's component (tied to no workspace), starting a plugin | [background.rs](file:crates/papote-plugin-host/src/background.rs) |
| Plugin backend | The `background.begin`, `background.update`, `background.end` notifications, or the Rust SDK's `BackgroundActivity` | [background.rs](file:crates/papote-plugin-sdk/src/background.rs), [[Plugin system › Runtime#Protocol]] |
| Plugin view | `beginBackground` and `trackBackground` of `@papote/plugin/view`, relayed by the shell | [background.ts](file:packages/plugin/src/view/background.ts), [viewBackground.ts](file:shell/src/plugins/viewBackground.ts) |
| Shell and desktop app | `beginBackground` and `trackBackground`; the app's update download as part `app` | [backgroundTrack.ts](file:shell/src/state/backgroundTrack.ts), [backgroundOwn.ts](file:shell/src/state/backgroundOwn.ts) |

The wire (topic `background`, methods `background.*`) is in [[Backend › Topics and notifications#Background activities]].

## Declared today

**Built 2026-12-20.**

| Source | Activities |
|---|---|
| Papote: core, server, plugin host | Compacting a conversation, running an automation, cloning a repository, checking a plugin source, downloading a plugin, starting the browser, compiling and starting a plugin |
| Papote: shell, app | Downloading an app update (with progress), detecting providers, detecting a plugin's programs, installing a plugin |
| Git | Fetch, pull, push, opening a pull request, fetching a pull request for review, adding and removing a worktree |
| Security | Running the scanners, building the scanners image, reading the Git history (with progress) |
| Docker | Compose up, starting and stopping Docker Desktop or the Podman machine, waiting for the engine, scanning a project's connections, starting and stopping containers |
| Rust, TypeScript | The language server busy (indexing, loading the project); Rust also `cargo` runs |
| Monitor | Measuring Papote's storage (the disk walk) |
