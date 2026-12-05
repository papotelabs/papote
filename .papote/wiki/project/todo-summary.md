# TODO summary

Small fixes and checks to do before the first release: only what is still to do. Remove an item once it is done. Work after the release is on the [[Roadmap]]; work left before the release is on [[MVP scope]]; work before a private beta is on [[TODO before beta testing]]; work before the repository goes public is on [[TODO before going public]]; what the code review of 2026-12-05 left open (performance, code quality, decisions) is on [[Review 2026-12-05: performance, quality and open decisions]].

How to check the fixes in a running app: an agent runs its own full dev copy beside the person's app, with `CARGO_TARGET_DIR=../papote-target/agent-dev PAPOTE_VITE_PORT=1430 node shell/scripts/papote-dev.mjs` in the background (a separate target folder, because the running app locks `../papote-target/debug/papote-server.exe`), and once `CARGO_TARGET_DIR=../papote-target/agent-dev cargo build -p papote-plugin-runner` (without it, plugins with a backend show "Files failed"). Pages are at `http://127.0.0.1:1430/w/dev/<tab>`. After changing a plugin's views, press **Reload** from the plugin's right-click menu in the Marketplace, because the server serves a stored copy of the plugin. Stop the copy by its PID afterwards.

## Still open

1. **Not run, and not seen:**
   - `rust.test` run from an agent turn in the app (the plugin now has `programs.detect: ["node", "ping"]`, and the plugin-host tests pass with that PATH), after accepting the new programs (Grant in <workspace>) in a workspace that already had the Rust plugin;
   - Claude tab: the signed-out and missing-CLI sentences, now drawn with `richText`, have not been seen in a running app (they need Claude Code signed out or off PATH);
   - `Get::send` of the SDK (builds on wasm32 only: checked by clippy for `wasm32-wasip2`, not run), a custom `CARGO_TARGET_DIR`, and the shared build script's version-mismatch failure path;
   - in the running app: the Screenshot desktop route, which needs the Tauri window, so the person checks it on Windows: add Screenshot to a workspace, press its camera (the veil covers the whole screen the mouse is on, Enter takes the whole screen); switch to another app and press Alt+P (screen captured, Papote comes to the front); the notice when the key is taken; a display scale other than 100%.
