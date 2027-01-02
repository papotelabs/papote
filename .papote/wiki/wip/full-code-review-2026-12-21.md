# Full code review 2026-12-21

A review of the whole codebase at `dev` 40593c5, split into seven areas. Each finding has the place in the code, what goes wrong, and the fix. Remove an item once it is fixed.

The fixes were made on 2026-12-21 and 22 in the branch `papote/fix-every-issue-found-by-the-full-code-r`, split into pull requests by area. What is left is below.

## High

### Permissions and sandbox
- **An agent's browser page can still reach this computer or the local network through a top-level load.** WebSockets, and names that resolve to the machine, are held by the engine's own Local Network Access (checked 2027-01-02, [guard.rs](file:crates/papote-browser/src/guard.rs)): a page from a public address gets no connection to a loopback or private address, `fetch` and WebSocket alike, from every frame (sandboxed `srcdoc` included) and worker, judged by the address it connects to, so a name rebound to the machine is refused too. Measured on Chrome 159 and Edge 159, headless, by [local_network.rs](file:crates/papote-browser/tests/local_network.rs), which fails on an engine without it; older engines were not measured. It does not hold a top-level load: a window's first load ([popups.rs](file:crates/papote-browser/src/popups.rs); on Edge 159 a public page's `window.open` of `127.0.0.1` reached it) and a page moving itself to a name rebound to `127.0.0.1` ([resolve.rs](file:crates/papote-browser/src/resolve.rs)); and a page itself on a private or loopback address keeps its sockets. An agent's page also bypasses service workers (`Network.setBypassServiceWorker`, page and frames), so a worker the person's browsing installed no longer answers it unseen by the guard. WebRTC is closed in a Limited page's own documents (checked 2026-12-29 on Chrome 159 and Edge 159 by `crates/papote-browser/tests/webrtc.rs`, which counts a case closed only when `RTCPeerConnection` is absent, but for one: the page, its `about:blank`, `srcdoc`, rewritten, `data:`, `blob:` and other-site frames, a sandboxed frame loaded from an address and the next document lose it; a sandboxed `srcdoc` frame keeps it, since it runs in a process of its own that the browser attaches already committed, not paused, so its scripts run before Papote's, and there the engine-wide `--webrtc-ip-handling-policy=disable_non_proxied_udp` closes it, not the script: no candidate and no peer connected on both browsers; and no window `window.open` or `document.open` opens is handed back to it: they open it with `noopener`, still closed and logged, through `window.open` with `Reflect.apply` replaced, `document.open` with three arguments, a frame made in the same tick, and at a `javascript:` address, plain, in disguise (`' \tJava\nScript:'`) or on the name of a window a link opened, which opens `about:blank` instead; `documentPictureInPicture.requestWindow` is refused). It is open in a window such a page opens with an address (a link, a form, `window.open(url)`) until Papote closes it: that window runs without the script or the guard, and its first request reached the site before the close. A link or a form with a named target and a `javascript:` address also hands that window back to the page through `opener`, `RTCPeerConnection` included (Chrome 159 and Edge 159; the page's script cannot close it soundly, since a link's or form's address and target can change after any check and `form.submit()` fires no event). In such windows the engine-wide `--webrtc-ip-handling-policy=disable_non_proxied_udp` holds WebRTC on Chrome 159 but not on Edge 159, which applies it only to a page Papote starts at `about:blank`, not to a window a page opens, whatever its first document (4 mDNS candidates and two peers connected, as with no switch, in the window of a `javascript:` link or form, measured from the person's page where nothing closes it). And `crates/papote-browser/src/launch.rs` accepts a proxy address, but nothing passes one yet.
  - What is needed: a mode of `papote-proxy` that allows any public host and refuses internal addresses, a credential answered through CDP `Fetch.authRequired`, and one engine (or one proxy) per access level, since Unrestricted pages share the engine and Limited pages are allowed `localhost` today.
  - Decided 2026-12-22: a separate pull request designs and wires it. Not done as of 2027-01-02: the person's tabs share the engine, so a proxy would also take local addresses away from them. Whether to pay that cost is the person's decision, not taken yet.

## Medium

### Shell and plugins
- **The End dialog's confirmation is not bound to the plan.** Discard's worktree fingerprint went when discard became one click with no dialog (checked 2027-01-01); merge, push and pull request ends were never bound. A plan id or digest the server checks (`ui/dock/EndDialog.tsx:167-175`) would cover all of them.
- **Workspace delete re-reads the folder in the shell only.** `state/workspaceMenu.ts` aborts when the folder is no longer the one shown, but the server's delete takes no expected folder, so a change between the re-read and the delete is still possible.

### Providers
- **Claude Code streamed turns price every cache write at the 1-hour rate.** Compaction splits 5-minute and 1-hour writes, but core's `Usage` has one `cache_write_tokens` field, so a streamed 5-minute write is over-priced (errs high for the cap). An exact split needs a second field in `Usage`.
- **A failed Codex run may still record no cost** if the CLI's `turn.failed` event carries no `usage`. Not checked against the real CLI.

## Low

### papote-core
- The add-plugin card flow (`AddPluginData::shown_plan`) carries no wasm digest; only the plan path pins it.

### Server, app and process
- process: a small window to kill a reused group id remains when every member died and the id is reused before the drop. A pidfd would close it.

### Plugin backends
- The Runner plugin keeps its own path comparison (`worktree.rs`), apart from `plugins/shared/plugin-support`: it compares by components and keeps case on posix, so swapping it changes behaviour.

## Files at the 500-line guard
Split these before adding to them:
- `crates/papote-core/src/plugin/permissions.rs`: 500 lines.
- `crates/papote-server/src/plugin_methods.rs`: 500.
- `shell/src/api/connection.ts`: 498.
- `plugins/docker/views/tab.ts` (529) and `plugins/files/views/explorer.ts` (506) are over the cap already.
- About 30 more files are at 490 lines or more. See the review conversations.

## Tests and checks
- Tests that need `cmd`, `ping` or `node` fail in the agents' sandbox, where they are not on PATH and a proxy is forced on. A run on a real machine is needed to confirm `papote-process`, `papote-runs` and the `host_run` tests pass.
- Under a loaded full `cargo test`, three tests timed out once and passed alone: `papote-process` `git_bash_at_its_prompt_is_idle_and_busy_while_sleep_runs`, `papote-plugin-host` `hostile_plugins::a_line_over_the_cap_fails_the_plugin`, and `papote-server` `hostile_sources_ws::a_remote_that_answers_garbage_or_never…` (the last through the sandbox's forced proxy).

## Decided, not to change
- Plugin program grants keep a widened environment denylist rather than a strict allowlist (2026-12-22), so plugins can still set their own variables.
- Security finding ids stay plain SHA-256 hashes (2026-12-22), so allowlist entries by id keep matching.
- Plugin SVG assets are sent as base64 over `plugin.asset` and shown as `<img>`, with no HTTP response to carry a CSP: that finding does not apply.
