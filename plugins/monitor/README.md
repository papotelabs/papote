# Monitor

Shows what Papote itself costs the computer: `papote-server` and every process it started, their CPU and memory over time, and the disk space Papote's data takes. The spec is the wiki page *Monitor plugin* (`.papote/wiki/plugins/monitor-plugin.md`); the drawing is the mockup `monitor-plugin`.

**Built so far:** the process sampler and the agent tool `processes`; disk sizes and the agent tool `disk`; the LAN address and the public IP (handler `addresses`); the tab and its four pages; the four alerts, their notices, the status items and the `alerts` handler. The Dashboard panel, *Papote's health*. Who owns each process (`processes.owners`): the owner under a process's name, in its drawer with an agent session's next step, and the Memory page's **By conversation** card. The header shows the first alert that holds as a warning chip, with "+N" for the others.

## A power plugin

`"power": true` with a **native** backend (`backend.kind: "native"`): a Rust program that runs on the computer as the person, with no Papote sandbox, because it reads the process table. It is **read-only**: it never stops or signals a process and never deletes a file. Its only declared host, `https://api.ipify.org`, is for the public IP lookup, Monitor's only request; for a native backend that permission is advisory, so keeping to that host is a promise of Monitor's code.

## How it works

- The server starts `dist/backend/papote-plugin-monitor(.exe)` from a dev copy and speaks JSON-RPC 2.0 to it, one message per line on stdio. `backend/src/main.rs` reads the lines and hands them to `papote-plugin-sdk`'s `Server`.
- **The server is the backend's parent process.** Each sample reads the process table once, keeps the server's descendants (`tree.rs`, which refuses a stale parent PID reused by a younger process), then reads CPU, memory and command line of those processes only (`sampler.rs`), unless all mode is on (below).
- **All mode** (`all` on the handler `processes`, the Processes page's "All processes" checkbox): a call with `all: true` (even with `watch: false`) puts the sampler in all mode for 30 s. A sample at most every 9 s (`OTHERS_EVERY`) then also reads CPU, memory, name and executable of every other process on the computer (PID 0 left out), **never its command line** (another program's may hold its token), kept only as the latest list (`others`) in memory: never in the history, the totals, the kinds, the alerts or the status items. The agent tool never has it. Still read-only. It is an opt-in exception (decided 2026-12-08): with the box ticked, Monitor reads the name, program, CPU and memory of every process on the computer, without other programs' command lines, and the add card and store text say so.
- **Executables and command lines are asked once** (`asked.rs`): a process (PID and start time) is asked for them at most 3 times, until both came, so a protected process is not opened again at every sample.
- **Owners** (`owners.rs`, `core_ask.rs`): before a sample, at most every 10 s, the sampler asks the core `processes.owners` (a power plugin's request: who Papote started each process for) and waits up to 5 s; the answer comes on stdin, which the main loop hands over. Rows are joined by PID with the tree (a row whose PID is not in it, or whose process started after the row's registration, a reused PID, is ignored); what a registered process starts inherits its owner (`inherited: true`) unless it has a row of its own. An error (`-32001` while the core stops, no answer in time) keeps the last answer. A terminal shell's working folder is read at each sample, for "Terminal · pwsh in shell".
- **Kinds** (`kind.rs`): `server`, `agent`, `lsp`, `plugin`, `terminal`, `other`. A process with its own owner row gets the owner's kind (`conversation`, `compaction`: agent; `plugin`: plugin; `terminal`: terminal; `browser`: other); the rest are worked out from the name, the command line and the parent's kind.
- **History** (`series.rs`, `history.rs`), in memory only: every sample for 1 hour, minute averages for 24 hours, 10-minute averages up to `retentionDays`, each with its peaks. A restart starts it empty.
- **Pace:** `sampleSeconds` while a view called `processes` or `history` in the last 30 s, else every 10 s. A call with `watch: false` (the panel's) does not count.
- **Disk** (`measurer.rs`, its own thread): once at start, then every 10 minutes, and soon after a tool call shows a workspace not seen before (the workspace's root, not each working folder; at most a minute after the last walk began, `MIN_GAP`). A workspace seen during a walk asks for the next one. A size walk of listings (`walk.rs`): file lengths, nothing opened or hashed, **no symlink or junction followed**, nothing deleted.
  - The **data folder** is the server's `--data-dir`, read from its command line; when unreadable, the installed app's (`%APPDATA%app.papote`, …). The **log folder** (`papote.log`, `papote.old.log`) is the app's (`%LOCALAPPDATA%app.papotelogs`, its `dev` one for a debug build), known only when the data folder is the app's own (`places.rs`).
  - **Categories** (`disk.rs`): `store`, `plugin-data`, `plugins`, `claude-tmp`, `logs`, `other`; and, in the workspaces, apart from the data folder's total, `worktrees` (`.papote/work/`) and `mockups` (`.papote/mockups/`, where the Mockups plugin keeps them).
  - **Workspaces:** a native backend is given its workspace's slug, not its folder. A workspace is measured once seen: a tool call's working folder, or the working folder of an agent session, language server or terminal the server runs, up to the folder holding `.papote/`.
  - The 24 h change comes from earlier measurements kept in memory (`disk_report.rs`); a restart starts them empty.
- **Public IP** (`lookup.rs`, its own thread; `public_ip.rs`): one `GET https://api.ipify.org` (IPv4, plain text) at start and every `publicIpRefreshMinutes`, with `User-Agent: papote-monitor` and nothing else; none at all while `publicIp` is off, and none before Papote's settings arrive with `initialize`. It goes through `HTTPS_PROXY` (else `HTTP_PROXY`), Papote's proxy with the plugin's credential, so it shows in Activity; without one it connects directly. A failure keeps the last good address and says `unavailable`; the next try waits 1 min, doubling up to the refresh interval. HTTP is `ureq` with rustls (ring, webpki-roots): no OpenSSL.
- **Alerts** (`alerts.rs`, pure; `alerting.rs`, against the shared state; `words.rs`, the English the person reads): after each sample, *memory* (the counted processes above `memoryAlertPercent` of the computer's memory for `memoryAlertMinutes`; culprit, the biggest process now), *cpu* (above `cpuAlertPercent` for `cpuAlertMinutes`; culprit, the process with the most CPU-seconds since the crossing: each sample weighted by the seconds since the one before, as the pace changes) and *process* (one process above `processAlertGb`, at once; off by default); after each measurement, *disk* (free space under `diskAlertFreeGb`; no culprit). An alert clears once its value has stayed 5% under the bar for 1 minute (disk: on one measurement); switched off, it clears at once. Its start raises one `notice` (title and body, English) when `notify` is on, and only if it had stayed clear for 5 minutes. Notices wait in a queue and go out at least 6 s apart (the core drops any notice within 5 s of the last, and the same title within 10 minutes). State is in memory: a restart starts clear.
- **Status items** (`shell.status` `usage`, `memory`, `alert`, handler `status`; the manifest shows one by `statusItem`): `"1.2 GB · CPU 3%"` (or the memory alone), `activity` icon, neutral, linking to `/w/<ws>/monitor`; during an alert `triangle-alert`, tone `warning`, the tooltip naming it, and the link `/w/<ws>/monitor/processes/<pid>?filter=pid:<pid>` when it has a culprit. The `alert` item is `{ text: "" }` with no icon and no link while no alert holds: a value cannot hide its item. The sampler pushes a `status.changed` only when a value changed. Values carry no locale, so they are English.
- **LAN address** (`lan.rs`), read on each `addresses` call, no packet sent: the source address of the default route (a UDP socket “connected” to 192.0.2.1, which only consults the routing table), named by the interface sysinfo lists with it; without a default route, the first address that is not loopback or link-local, by interface name.

## What it answers

| | Params | Answer |
|---|---|---|
| tool `processes` | `kind?`, `range?` (`10m`, `1h`, `24h`; default `1h`), `top?` | the tree, JSON text, without command lines; each row has `owner` (the core's object plus `inherited`, or `null`); with every kind or `kind: agent`, `byConversation: [{ id, title, workspace, processes, memoryNow, memoryPeak }]` (bytes; the peak of the conversation's sum over the range; a compaction's processes count with their conversation), most memory first |
| handler `processes` | the same, `watch?` (default `true`; `false` leaves the sampler's pace alone) and `all?` (default `false`) | the same with `command` and `exe` per process, `folder` for a terminal session's shell, and `workspace` (this workspace's slug, so a view opens a conversation of it beside the tab and another's by `/c/<id>`); `totals.byKind.<kind>` has `counted` (false for a kind unticked in `kinds`); with `all: true`, also `others: [{ pid, parentPid, name, exe, startedAt, cpuPercent, rssBytes }]` (no command line) (the computer's other processes, `rssBytes` desc; CPU a share of the whole computer; empty until the first all-mode sample) and `othersTotal: { cpuPercent, rssBytes }`; both omitted without `all` |
| handler `history` | `range?`, `pid?`, `startedAt?`, `watch?` (as above) | the total and each kind, or one process; points are `[t, cpuPercent, rssBytes, peakCpuPercent, peakRssBytes]` |
| handler `clearHistory` | `{}` | `{}` |
| handler `addresses` | `{}` | `{ lan: { address, interface } | null, publicIp: { state: "on" | "off" | "unavailable", address?, checkedAt?, lastGoodAt?, error? } }`; times in Unix seconds, `interface` null when the default route's adapter is not listed (a VPN's on Windows) |
| handler `alerts` | `{}` | `{ settings: { notify, memory: { on, percent, minutes, bytes|null }, cpu: { on, percent, minutes }, disk: { on, freeGb, bytes }, process: { on, gb, bytes } }, active: [{ id, since, overSince, value, bar, notified, culprit: { pid, startedAt, name, kind, rssBytes, cpuPercent } | null }], events: [{ id, state: "started"|"cleared", at }] }`; `id` one of `memory`, `process`, `cpu`, `disk` (that order in `active`); `value` and `bar` in bytes (disk: free bytes) or a percent (cpu); events of the last day before the last sample (filtered when read, so a quiet day drops them), oldest first, at most 100 |
| handler `status` | `{ workspace, id }` | the status item `id`'s value `{ text, icon?, tone, tooltip, link? }` |
| tool and handler `disk` | `largest?` (0 to 100, default 10), `category?` | the categories with size, items and 24 h change, the workspaces, the volume, the largest files and folders (the deepest over `largestOver`: 250 MiB, or 1% of all of Papote's storage when less); the shape is in `disk_report.rs`. `{ measuredAt: null, measuring: true }` before the first measurement |

## The tab

`views/tab.ts`, bundled to `dist/views/tab.js` (`shell.tab` `monitor`), runs in a Web Worker and draws with the SDK's `ui-*` components only.

- **The address is the truth:** `/w/<workspace>/monitor[/<page>[/…]]?range=10m|1h|24h` (10 min when none). Choosing a page or a range navigates, so Back and Forward work and the range is kept per window.
- **The frame** (`views/frame.ts`): the header (state, version, PID, uptime, process count, the computer, CPU and memory, LAN address and public IP in its four states, each address with a copy button, "sampled every N s"), the pages' `ui-tabs` and the range's `ui-segmented`.
- **Polling** (`shared/poller.ts`, on the core it shares with the panel, `shared/store.ts`): `processes` every `intervalSeconds` kept within 2 to 10 s, so the backend stays at `sampleSeconds`; `history` (its whole window each time) every 10 s on 10 min and 1 h, 60 s on 24 h; paused while the tab is hidden.
- **The Memory chart** leaves out a kind unticked in `kinds` (`totals.byKind.<kind>.counted`), its chip greyed; its peak is the total's peak column (the Overview's figure) while every counted kind is shown, else the shown kinds' peaks summed.
- **The Events card** dates an event that is not today's (`formats.when`).
- **All processes** (Processes page, `?all=1`, off by default): a checkbox that makes the poller call `processes` with `all: true` once every 10 s (`OTHERS_MS`; the reads between keep the last list; only while the address holds it; the Dashboard panel never does) and lists the computer's other processes under a group header, flat, with the same columns, filter and sort (only the first 50 in that order, `OTHERS_DRAWN`: hundreds of rows go over the 1 MB a view may send in one message; the filter reaches the rest) but no kind (a kind chip leaves them out, and the chips count only Papote's); the filter matches their name, PID and executable (they have no command line). Their details open in the drawer without history, the executable standing for the command line.
- **Updates in place:** each page is built once and each answer sends only what changed (`shared/live.ts`), so the focus is never lost to a redraw.
- **Charts** are the lib's `ui-chart` nodes (areas, sparklines, the meters as a stacked horizontal bar): the view sends numbers, names and a palette index or tone per series, and the shell draws them in the theme's colours with a tooltip. `shared/chart.ts` keeps their props live.

| Shared module | What it gives a page |
|---|---|
| `shared/page.ts` | `Page { sources, build(env) }`, `PageEnv` (state, size, words, formats, path, query, now, `href`, `go`, `refresh`, `call`), `PageId` |
| `shared/poller.ts` | `Poller` (`want`, `setRange`, `pause`, `resume`, `refresh`), `Snapshot`, `Source`, `every`; the source `alerts` (`Snapshot.alerts`), read every 10 s (`ALERTS_MS`) once a page wants it |
| `shared/answers.ts` | the answers' types and checks (`asProcesses`, `asHistory`, `asProcessHistory`, `asDisk`, `asAddresses`, `asAlerts`), `Point` columns `T`, `CPU`, `RSS`, `PEAK_CPU`, `PEAK_RSS`, `RANGE_SECONDS`; for alerts `Alerts`, `AlertSettings`, `ActiveAlert`, `AlertEvent`, `Culprit`, `AlertId`, `ALERT_IDS`, `alertOf(alerts, id)` and `culpritTarget(alert)` (the page, path and query the status item opens) |
| `shared/format.ts` | `formats(locale)`: `bytes`, `bytesChange`, `percent`, `duration`, `clock`, `time`, `when`, `number`, `decimal` |
| `shared/chart.ts` | `LiveChart` (a `ui-chart` whose changed props are sent), `meterProps`, `niceMax` |
| `shared/series.ts` | `span`, `column`, `times`, `stats` (avg, peak, change, last) |
| `shared/store.ts` | `SourceStore`: the polling core of the tab's `Poller` and the panel's `PanelPoller` (one SDK poller per source, `want`, `invalidate`, `refresh`, `pause`, `resume`, answers checked into the state), `PollError`, `PollerDeps` |
| `shared/notice.ts` | `failures`, `notice`: the line above the page or the panel's rows (loading, or why reads failed) |
| `shared/live.ts` | `LiveText`, `LiveProp`, `Holder`, `Drawn` |
| `shared/i18n.ts`, `shared/strings.ts` | `catalogue(EN)` for a page's own words; the shared words (frame, kinds `kind.<kind>`, `range.<range>`) |
| `shared/palette.ts` | `KIND_COLOR`, `DISK_COLOR`, `CPU_COLOR`, `MEMORY_COLOR`: places in the lib's palette, no colour of its own |

**Adding a page:** replace the placeholder in `views/pages/<id>.ts` with a `Page`; keep its words and helpers in its own files (`views/pages/<id>/…`) and its tests in `test/<id>.test.ts`. A new page id also goes in `PAGE_IDS` (`shared/page.ts`), `PAGES` (`tab.ts`) and the frame's words.

## The Dashboard panel

`views/panels/health.ts`, bundled to `dist/panels/health.js` (`dashboard.panel` `health`, *Papote's health*, 1 column by 3 rows when added), with `views/panels/health/`: `model.ts` (pure: the context, the links, the alert line), `poll.ts`, `draw.ts`, `strings.ts`; tests in `test/panel.test.ts`.

- **Rows:** CPU (the total and a sparkline), memory (the total, its share of the computer and a sparkline) and the data folder's drive (free space, the data folder's size, a `ui-progress` of how full the drive is). `config.rows` (`["cpu", "memory", "disk"]`, read as untrusted) picks them; all three when absent. Each name links to its page: `/monitor`, `/monitor/memory`, `/monitor/disk`.
- **Width:** one column (or a compact box), sparklines over 10 min; from two, over 1 h, with each row's top consumer.
- **Alert:** while `alerts.active` holds one, a warning-toned line on top names the first ("Memory over 25%", "for 3 min · rust-analyzer 5.8 GB."), with **Show it** to `culpritTarget`; its row turns amber, draws its bar and links to the culprit too. The footer ("All normal · N processes", **Open Monitor**) gives way to it: three rows have no room for both.
- **Polling:** `alerts` every 10 s; `processes` and `history` together every 60 s (every 3 s until the backend's first sample). Both calls pass `watch: false`, so the backend does not count them as a view watching and an open panel never keeps the sampler fast. Both are read again at once when the alerts that hold change. `disk` every 60 s (5 s while measuring). Only what the shown rows need; nothing while hidden.

## Build and test

```sh
pnpm build   # the views (esbuild) and the backend (cargo build --release, copied to dist/backend/)
pnpm test    # vitest (views), cargo fmt --check, cargo test (no live process needed)
pnpm lint    # cargo clippy
pnpm typecheck
```
