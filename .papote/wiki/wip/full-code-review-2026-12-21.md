# Full code review 2026-12-21

A review of the whole codebase at `dev` 40593c5, split into seven areas. Each finding has the place in the code, what goes wrong, and the fix. Remove an item once it is fixed.

The fixes were made on 2026-12-21 and 22 in the branch `papote/fix-every-issue-found-by-the-full-code-r`, split into pull requests by area. What is left is below.

## High

### Permissions and sandbox
- **A Limited browser page can reach localhost and the local network through WebSocket.** WebRTC is closed in a Limited page's own documents (checked 2026-12-29 on Chrome 159 and Edge 159 by `crates/papote-browser/tests/webrtc.rs`, which counts a case closed only when `RTCPeerConnection` is absent, but for one: the page, its `about:blank`, `srcdoc`, rewritten, `data:`, `blob:` and other-site frames, a sandboxed frame loaded from an address and the next document lose it; a sandboxed `srcdoc` frame keeps it, since it runs in a process of its own that the browser attaches already committed, not paused, so its scripts run before Papote's, and there the engine-wide `--webrtc-ip-handling-policy=disable_non_proxied_udp` closes it, not the script: no candidate and no peer connected on both browsers; and no window `window.open` or `document.open` opens is handed back to it: they open it with `noopener`, still closed and logged, through `window.open` with `Reflect.apply` replaced, `document.open` with three arguments, a frame made in the same tick, and at a `javascript:` address, plain, in disguise (`' \tJava\nScript:'`) or on the name of a window a link opened, which opens `about:blank` instead; `documentPictureInPicture.requestWindow` is refused). It is open in a window such a page opens with an address (a link, a form, `window.open(url)`) until Papote closes it: that window runs without the script or the guard, and its first request reached the site before the close. A link or a form with a named target and a `javascript:` address also hands that window back to the page through `opener`, `RTCPeerConnection` included (Chrome 159 and Edge 159; the page's script cannot close it soundly, since a link's or form's address and target can change after any check and `form.submit()` fires no event). In such windows the engine-wide `--webrtc-ip-handling-policy=disable_non_proxied_udp` holds WebRTC on Chrome 159 but not on Edge 159, which applies it only to a page Papote starts at `about:blank`, not to a window a page opens, whatever its first document (4 mDNS candidates and two peers connected, as with no switch, in the window of a `javascript:` link or form, measured from the person's page where nothing closes it). And `crates/papote-browser/src/launch.rs` accepts a proxy address, but nothing passes one yet.
  - What is needed: a mode of `papote-proxy` that allows any public host and refuses internal addresses, a credential answered through CDP `Fetch.authRequired`, and one engine (or one proxy) per access level, since Unrestricted pages share the engine and Limited pages are allowed `localhost` today.
  - Decided 2026-12-22: a separate pull request designs and wires it.

## Medium

### Shell and plugins
- **The End dialog's confirmation is bound to the plan only for a discard.** The Git plugin now puts a fingerprint of the worktree (branch tip and uncommitted files) in the discard plan and refuses when it changed. Merge, push and pull request ends are not bound yet. A plan id or digest the server checks (`ui/dock/EndDialog.tsx:167-175`) would cover all of them.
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
