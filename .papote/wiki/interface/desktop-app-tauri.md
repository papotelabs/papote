# Desktop app (Tauri)

`papote-app` ([main.rs](file:crates/papote-app/src/main.rs)) is the Papote desktop app: one Tauri window showing the SolidJS shell. It starts `papote-server` as a separate process (its sidecar) and never links it. For the developers and agents who change the app or how Papote starts. The server's side of the same handshake is in [[Backend › Local API security]]; the entry for the rest is [[Backend design]].

## Starting the server

- **Token.** A new token for every start: 32 bytes from the OS random generator as 64 lowercase hex characters ([token.rs](file:crates/papote-app/src/token.rs)). It goes to the sidecar's **stdin** and to the shell, never on a command line, in a file or in the log.
- **Command line.** Built in [options.rs](file:crates/papote-app/src/options.rs): it always has `--exit-on-stdin-close`, and `--dev-loop` when Papote runs in its dev loop.
- **Ready wait.** [sidecar.rs](file:crates/papote-app/src/sidecar.rs) reads the server's start-up lines through the strict reader of [boot.rs](file:crates/papote-core/src/boot.rs) until `ready { port, api }`. It waits at most 90 s (`READY_TIMEOUT`) and refuses a different `api`.
- **Launch info to the shell.** [init_scripts.rs](file:crates/papote-app/src/init_scripts.rs) defines `window.__PAPOTE_LAUNCH__()` in the main window; it answers `{ port, token }`. The shell calls it on every connect and reconnect ([launch.ts](file:shell/src/api/launch.ts)).
- **Single instance.** The app is single-instance per flavour.

## Restarting and the boot screen

[policy.rs](file:crates/papote-app/src/policy.rs) and [supervisor.rs](file:crates/papote-app/src/supervisor.rs) keep one sidecar running.

- `port-in-use`, `data-folder`, `database`, `missing-server`, `api-mismatch` and `bad-output` are permanent: the app gives up and waits for **Retry**.
- `could-not-start`, `timed-out`, `crashed` and `other` restart after 250 ms, 500 ms, 1 s, 2 s, 4 s. A run of 60 s forgives earlier failures. After 5 failures in a row the app gives up too.
- Each restart means a new token and port.
- [boot_status.rs](file:crates/papote-app/src/boot_status.rs) holds what the boot screen shows: the step, the count, the details and, when it could not start, the reason, with **Retry** (busy: "Retrying…") and **Open logs** ([BootPanel.tsx](file:shell/src/ui/boot/BootPanel.tsx)).
- The log is `papote.log`, rotated at start at 4 MiB to `papote.old.log` ([log_file.rs](file:crates/papote-app/src/log_file.rs)). It holds the boot lines and the server's stderr.

## Stopping the server

The supervisor closes the sidecar's stdin and waits 9 s (`STOP_GRACE`) for the server's own graceful stop, then kills its process tree. On Windows the process runs in a kill-on-close Job object, so it dies even if the app crashes. What the server does on that close is in [[Backend › Local API security#Stopping]].

## Flavours

[flavour.rs](file:crates/papote-app/src/flavour.rs) tells the installed release from a debug build started from source (`debug_assertions`), so both run at once. The shell reads it with the `app_flavour` command.

| Resource | Release | Dev build |
|---|---|---|
| Identifier | `app.papote` | `app.papote.dev`: own single-instance lock, window and WebView2 user-data folder |
| Data folder and lock | `<app data>/app.papote` | its `dev` subfolder, so its own `papote.lock` |
| Logs | `%LOCALAPPDATA%\app.papote\logs\` | `logs\dev\` |
| Window title | "Papote" | "Papote (dev)", and its own AppUserModelID on Windows |
| System-wide shortcuts | Registered | None: `takes_system_keys` is false, so every key answers `taken` ([global_keys.rs](file:crates/papote-app/src/global_keys.rs)) |

## The dev loop

There is no file watcher, so an agent's half-done change cannot kill the app it works in: Papote restarts only when asked, and a failed build never leaves the person without Papote.

- `pnpm dev:app` in `shell/` runs [papote-app-dev.mjs](file:shell/scripts/papote-app-dev.mjs): `tauri dev --no-watch` with `PAPOTE_DEV_LOOP_REQUEST` set to a request file under the cargo target folder. When Papote exits and the file exists, the script deletes it, runs `pnpm build:plugins` and the cargo build, then relaunches. On failure it keeps the output in a build-failed log and relaunches the last binaries that built. Without the file, the script ends.
- `pnpm dev` runs [papote-dev.mjs](file:shell/scripts/papote-dev.mjs) instead: the server and Vite, the shell in a browser.
- [dev_loop.rs](file:crates/papote-app/src/dev_loop.rs) (debug builds, main window only) has three commands: `dev_restart` writes the request file and exits with code 0 (refused outside the loop); `dev_loop_status` returns `{ active, buildFailedLog?, firstError? }`; `dev_open_build_log` opens the failed log. It reads `PAPOTE_DEV_LOOP_REQUEST` and `PAPOTE_DEV_LOOP_BUILD_FAILED`.
- The server started with `--dev-loop` offers `papote.request_restart` to agents; its notification button calls `dev_restart`.

## Other native parts

| File | What it does |
|---|---|
| [spelling.rs](file:crates/papote-app/src/spelling.rs) | Spelling suggestions for the right-click menu, from the Windows spell checker |
| [updater.rs](file:crates/papote-app/src/updater.rs) | Papote's own updates: check the feed, download the signed installer, install |
| [screen_capture.rs](file:crates/papote-app/src/screen_capture.rs) | A picture of the screen the mouse is on, for the Screenshot plugin |
| [notify_click.rs](file:crates/papote-app/src/notify_click.rs) | A system notification whose click comes back to the shell |
| [safe_mode.rs](file:crates/papote-app/src/safe_mode.rs) | Starts with every plugin's interface changes off |
| [frame_protocol.rs](file:crates/papote-app/src/frame_protocol.rs) | The `papote-frame` scheme: the loader page of render frames |
| [main_window.rs](file:crates/papote-app/src/main_window.rs) | The app's commands answer the main window's shell page only: a request with an `Origin` must come from the shell's one origin for this OS (`http://tauri.localhost` on Windows, `tauri://localhost` on macOS and Linux; the dev server's too in a debug build), never the other system's |
