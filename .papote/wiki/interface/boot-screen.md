# Boot screen

The first thing the person sees when Papote opens: a screen that says what the server is doing while it starts, and, if it cannot start, why and what to do. It is for the person at the keyboard and for whoever debugs a start that hangs. Design: [papote/generic#boot](../../../.papote/design/papote/generic/boot.html).

Plugins start on demand, so no start-up step waits on them.

## The states

| State | When | What shows |
|---|---|---|
| Starting | From the window opening until the server is ready | The current step ("Starting the server…", "Loading plugins…" with a count, "Opening your workspace…") and, when the server says so, what it waits on |
| Slow | 15 s on one step (`SLOW_MS` in `shell/src/state/boot.ts`, timed by the shell, so it needs no server cooperation) | The same, with **Show details**: the log |
| Failed | The app gave up (see [[Boot screen#When it fails]]) | The reason ("Papote couldn't start: …"), **Retry**, **Open logs** |
| Ready | The server printed its ready line | The screen is gone; the shell starts its client only now (`window.__PAPOTE_LAUNCH__()` answers at once) |

The screen is static markup in `shell/index.html`, so it is there before any script loads; `src/ui/boot/BootPanel.tsx` takes it over, fed by `src/state/boot.ts` and `src/state/bootController.ts`, with `src/api/boot.ts` as the transport (Tauri events and commands, or the dev server's routes, below) and `src/styles/boot.css`.

## What the server says

`papote-server` prints JSON lines on stdout before its ready line, one object each with an `event` tag. The format and its strict reader are `crates/papote-core/src/boot.rs`; the writer is `crates/papote-server/src/boot_out.rs`.

```text
{"event":"boot","api":1}                              first line
{"event":"step","step":"plugins"}                     a step begins
{"event":"progress","done":14,"total":17}             how far the step is
{"event":"log","text":"…"}                            a line for the details log
{"event":"waiting","text":"calendar 1.2.0"}           what the step waits on now
{"event":"failed","kind":"port-in-use","reason":"…"}  last line on failure; the server exits
{"event":"ready","port":4317,"api":1}                 last line, unchanged from before
```

Steps, in order: `server` (data folder, listening socket, plugin proxy, database), `plugins` (reading every plugin folder's manifest, with `progress`; `Catalog::load_reporting` in `papote-plugin-host/src/catalog.rs`), `workspace` (the workspace, its Activity log, interrupted turns). The server **binds its port first**, so a port in use fails at once, before the slow steps. After the ready line it prints no more start-up lines.

The reader is strict, as the ready line always was. Limits: a line up to 4096 bytes, at most 4096 lines before ready, a `text` or `reason` up to 400 characters, `progress.total` up to 100000. A line that is too long, is not one of these objects (an unknown field included), holds a control or bidirectional-override character, or comes past the limit ends the start as `bad-output`; so does a ready line with port 0. The writer cleans its text (`clean_text`) so a plugin folder's odd name cannot break a line.

## When it fails

Each failure has a kind. The *permanent* kinds give up at once, since starting again would fail the same way; the others go through the restart policy and give up after **5 restarts in a row**, after 250 ms, 500 ms, 1 s, 2 s and 4 s (a run of 60 s forgives earlier failures; `policy.rs`).

| Kind | Raised when | Permanent |
|---|---|---|
| `port-in-use` | The port asked for with `--port` is taken, or reserved by Windows (the server, `of_bind`) | yes |
| `data-folder` | The data folder cannot be made (server) | yes |
| `database` | `papote.db` cannot be opened: locked, damaged, newer (server) | yes |
| `missing-server` | `papote-server` is not beside the app (app) | yes |
| `api-mismatch` | The server's `boot` or `ready` line has another `api` (app) | yes |
| `bad-output` | The server printed something other than start-up lines (app) | yes |
| `could-not-start` | The OS refused to start the server (app) | no |
| `timed-out` | No ready line in **90 s** (`READY_TIMEOUT` in `sidecar.rs`) | no |
| `crashed` | The server stopped while starting, or later (app) | no |
| `other` | Anything else the server reported, such as wrong arguments or a failed listen | no |

The reason is a clause that reads after "Papote couldn't start:", for example "port 4317 is already used by another program."

**Retry** (`boot_retry`) starts the server again with a fresh restart policy and does nothing while a start is under way or the server runs. **Open logs** (`boot_open_logs`) opens the log file with the system's default program for `.log` files (Notepad on Windows). These commands, and `boot_status`, answer the main window only.

After a start reached ready the screen has handed over to the shell, so a later give-up has no boot screen to show it; the app then shows a native dialog ("Papote stopped working", `gave_up` in `crates/papote-app/src/main.rs`). A give-up before any start was ready shows no dialog, only this screen.

## What the app keeps

```mermaid
sequenceDiagram
    participant B as papote-server
    participant R as boot_read.rs
    participant T as Tracker (boot_status.rs)
    participant S as Shell (BootPanel)
    participant L as papote.log
    B-->>R: stdout lines (boot, step, progress, log, waiting)
    R->>T: server_line / ready / failed
    T->>L: each log line
    T-->>S: event boot-status (whole BootStatus, seq)
    S->>T: command boot_status (page loaded late)
    S->>T: command boot_retry / boot_open_logs
    B-->>R: ready line
    T-->>S: phase ready, screen gone
```

`BootStatus` (`boot_status.rs`, types generated for the shell by ts-rs) holds `seq` (the shell keeps the highest, since events may arrive out of order), `attempt` (1 for the first start, one more for each restart or Retry), `phase` (`starting`, `ready` or `failed` with the failure), `step`, `stepElapsedMs`, `progress`, `waiting` (text and `elapsedMs`) and `log` (at most 100 lines, across restarts, each with time, source `app`/`server`/`plugins`/`workspace`, level and text). Times that are durations are sent as elapsed milliseconds, so the shell's timer does not depend on two clocks agreeing.

### The log file

| | |
|---|---|
| Path | `%LOCALAPPDATA%\app.papote\logs\papote.log`; a debug build uses the `logs\dev\` subfolder |
| Holds | The app's own lines (starting, restarting, giving up) and the server's start-up lines and **stderr**, each with time and source |
| Rotation | At 4 MiB it becomes `papote.old.log`; at most 16 MiB written per session; a line is cut at 4000 characters |

The status carries only the last 100 lines; the file keeps them all. If the file cannot be opened, the screen still works and **Open logs** answers with a sentence saying why.

## Under `pnpm dev`

No desktop app reads the server's lines there, so `shell/scripts/papote-dev.mjs` and `shell/scripts/dev-boot.mjs` do, with the same `BootStatus` shape and the same bounds:

- **Vite starts first** (127.0.0.1:1420), so the page can show the boot screen while `cargo run` compiles and the server starts.
- The same page serves `GET /__papote/boot` (the status), `POST /__papote/boot/retry` and `POST /__papote/boot/open-logs`. They need the header `X-Papote-Dev: 1` (else 403).
- **No automatic restarts** (Retry only) and **no 90 s limit**: the first build takes minutes.
- **Vite stays up when the server dies**, so the screen can show the failure and Retry. Retry starts the server with a new token and the page reloads once it is ready.

Related: [[Backend design#Starting the sidecar]], [[App shell and workspace]], [[Backend class diagram#papote-app]].
