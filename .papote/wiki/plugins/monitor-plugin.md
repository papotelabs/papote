# Monitor plugin

**Monitor shows what Papote itself costs the computer: the processes `papote-server` started, their memory and CPU, and the disk space Papote's data takes. It raises an alert when a threshold is crossed.** It is for the person who finds Papote slow or heavy and wants to know which part is to blame, and for an agent asked "why is Papote slow?". It is **built** (the backend, the tab's four pages and the alerts, 2026-12-04; the Dashboard panel and the alert states in the pages, 2026-12-05: [Built and not built](#built-and-not-built)) and no longer `experimental`. What is left are requests to the platform ([Gaps in the tab](#gaps-in-the-tab)). The design is drawn in [[mockup:monitor-plugin#overview]].

## Rules
- **It watches Papote's backend only:** `papote-server` and every process it started (agent provider sessions, language servers, plugin processes, terminal sessions and what they run, other helpers). By default it never lists the rest of the computer; the one exception is the Processes page's **All processes** box, below. Two numbers are given for scale: the computer's total memory and the free space of the data folder's drive.
- **It measures three things:** processes, memory (resident set size, RSS) and disk (Papote's data folder by category, plus the drive's free space). **CPU is a share of the whole computer** (16 cores is 100%), so 3.6 cores busy reads 22%.
- **"All processes" is an opt-in, off by default** (the Processes page's checkbox, `?all=1`). With it on, the page also lists every other process of the computer under Papote's own: name, executable, CPU and memory, **never a command line** (another program's may hold its token). The list is read by the backend only while a view asks for it (a call with `all: true` keeps the mode on for 30 s), at most every 9 s (`OTHERS_EVERY`), and the view asks once every 10 s (`OTHERS_MS`); it is the latest list in memory, never in the history, the totals, the kinds, the alerts or the status items, and the agent tools never have it. The Dashboard panel never asks. Whether the mode stays is the person's decision ([To decide](#to-decide)).
- **It is read-only.** It never stops a process or deletes a file. A process or a big folder shows its owner (the conversation, the plugin that started it) and the next step is the owner's: "restart it from the Rust plugin". It changes nothing on the machine.
- **Its one network request is the public IP lookup** (decision 2026-12-04). Monitor may reach one host, `https://api.ipify.org`, only to learn the computer's public IP address for the Overview header; the request carries nothing else. It is the only network use, and it can be switched off (`publicIp`). What the permission enforces for a native backend is on [[Plugin sandbox#The proxy and its credential]]: it is declared and shown to the person, but it is advisory, not a wall.
- **It is a workspace tab, added per workspace like any plugin, but it shows the whole server.** Two workspaces with Monitor show the same processes ([To decide](#to-decide) asks how many samplers that costs).
- **It is a power plugin** (`"power": true`, `backend.kind: "native"`): its backend reads the process tree, memory, CPU and folder sizes itself, on the machine, as the person. It asks the core for one thing, `processes.owners`, the request that tells it who owns each process ([Who owns a process](#who-owns-a-process)); a native backend may make it without any grant, so Monitor needs **no new grant**. The rules of power plugins are on [[Plugin sandbox#Power plugins]] and are not repeated here.

## What the person sees
The pages are drawn in [[mockup:monitor-plugin]].

### Adding it ([[mockup:monitor-plugin#add]])
The add card carries the line **Power plugin: runs on your computer as you, with no Papote sandbox**, instead of a list of grants, then what Monitor reads (the processes `papote-server` started with their name, command line, memory and CPU; on request, the computer's other processes with their name, program, CPU and memory, never their command line; the sizes in Papote's data folder and its drive's free space), the promise that it changes nothing, what it lends (the tab, a status item, the Papote's health panel, two agent tools), "Can put things on your clipboard" (`capability:clipboard.write`, for the copy buttons) and "Network: api.ipify.org only, to show this computer's public IP". The card is the confirmation ([[Plugin sandbox#What the add card says]]).

### The tab
One **Monitor** tab with four chips, **Overview**, **Processes**, **Memory** and **Disk**. A header above them names the server (version, PID, uptime, process count, the computer's cores and memory), says when the last sample was taken, and holds the **Range** switch (10 min, 1 h, 24 h) that sets every chart of the tab. The range is kept in the address (`?range=10m|1h|24h`, 10 min when none), so Back and Forward restore it.

The Overview header also gives the computer's addresses, each with a **copy** button: the **public IP** (what the internet sees) and the **LAN address** (the one on the local network). The LAN address is read from the machine's network interfaces, with no network request. The public IP is fetched from `api.ipify.org` ([[Monitor plugin#Public IP]]); it is read again every `publicIpRefreshMinutes` and kept between reads, and when the lookup fails the header shows "public IP · unavailable" with the time of the last good value. With `publicIp` off the header shows "public IP · off" and no request is made.

| Page | What it shows |
|---|---|
| Overview ([[mockup:monitor-plugin#overview]]) | Three tiles with a sparkline each: CPU, memory against the computer's, Papote's data folder and the drive's free space. Each tile says "normal" or the alert it is under, and opens its page. Then the top consumers by memory and the events of the day (alerts and their clearing, a memory peak, agent sessions starting and ending) |
| Processes ([[mockup:monitor-plugin#processes]]) | `papote-server` and its children as a tree, sorted by memory within each parent, or flat. A filter box and kind chips (All, Agents, Language servers, Plugins, Terminal, Other). Columns: name and what owns it ([The owner under the name](#the-owner-under-the-name)), PID, kind, CPU, memory, uptime, state; the name, PID, kind, CPU, memory and uptime headings sort the table, and the tree draws its guides and chevron from each row's depth. An **All processes** box adds the computer's other processes (name, program, CPU and memory only). A row's menu (right-click or ⋯): details, open the conversation that owns it, copy PID, copy command line. A drawer shows one process |
| Memory ([[mockup:monitor-plugin#memory]]) | A stacked area of RSS by kind over the range with the peak marked, a legend that hides a kind, a **To the alert** scale that shows the threshold above the data (a kind unticked in the `kinds` setting is left out of the stack and its chip is greyed, since the totals and the alerts leave it out too), the top consumers with their change over the range, and the computer's memory and Papote's share of it, then a **By conversation** card ([By conversation](#by-conversation)). The peak it marks is the total's own peak column (the figure of the Overview's tile) while every counted kind is shown; with a kind hidden, it is the sum of the shown kinds' peaks |
| Disk ([[mockup:monitor-plugin#disk]]) | A stacked bar and table of Papote's storage by category with the 24 h change, the drive's free space against the alert, an estimate of the days to the alert, and the largest items, each with **Show in Explorer** (the data folder is outside the workspace, so Files cannot open it) |
| Culprit ([[mockup:monitor-plugin#culprit]]) | Processes filtered to the process an alert named, its parent kept greyed for context, its row marked and its drawer open with the climb against the threshold. **Show all** clears the filter |

A process's drawer says what started it (the **Started by** line names the owner), its kind, parent, start time, CPU and memory now and an hour ago, a memory chart, its command line and the **next step**, which is always the owner's ("Restart it from the Rust plugin"; for an agent session, see [The owner under the name](#the-owner-under-the-name)). It has **Copy PID**, **Copy command line** and **See on Memory**, as buttons that put the text on the clipboard (`ui-copy-button`, the plugin's `capability:clipboard.write`). The Overview header's two addresses have the same kind of button. The drawer of one of the computer's other processes shows no command line (Copy command line is disabled).

### The owner under the name
**Built 2026-12-08** (`views/shared/owner.ts`, `views/pages/processes/owner.ts`), to the mockup ([[mockup:monitor-plugin#processes]]); the backend answer is in [Who owns a process](#who-owns-a-process). Under each process's name the Processes table says who it is for:

| Owner | Shown as |
|---|---|
| A conversation (`conversation`, `compaction`) | the conversation's **title**, as a link that opens the conversation |
| A plugin | "Rust plugin", named from the plugin's id (`rust` gives "Rust"): a view cannot get a plugin's display name |
| A terminal session | `Terminal · <shell> in <folder>`, the last folder of the shell's working folder, for example "Terminal · pwsh in shell" (the drawer shows the full path) |
| The Browser plugin's Chromium | "Browser" (the mockup has no Browser row yet) |
| A child with no row of its own | the owner it inherits from its nearest registered ancestor, in a muted tone (an inherited conversation is still a link) |
| A process with no row and no registered ancestor (the Runner's runs, probes, `rtk`) | nothing under the name; its kind comes from [the kind rules](#kind-rules) |

The **Started by** line of the drawer names the owner the same way, with two differences: a plugin's reads `Rust plugin · for <workspace slug>`, and it has no agent name, since the core gives none (the mockup's "· rust-engineer" is not built). **Next step** for an agent session is a `ui-callout` reading "Stop its turn from the conversation. Monitor only reads; it stops nothing.", with a link **Open the conversation** (a link, not a button: `ui-button` has no `href`); the drawer's footer keeps **Copy PID**, **Copy command line** and **See on Memory**. The row's menu item **Open the conversation** is enabled only for a process whose owner is a conversation **of this workspace**.

**The filter** also matches a conversation's title and id and a plugin's id, and its placeholder says so ("Name, PID, conversation or command"). The culprit view is the Processes page filtered, with the same wording.

**Where a conversation link goes.** A conversation of this workspace opens as the current Monitor page with `c=<id>` added (for example `papote:monitor/processes/22610?c=c_1&range=…`), so it opens beside the tab ([[URL format]]). Another workspace's conversation, or one whose workspace is unknown, opens at the entry address `/c/<id>`, which finds its workspace.

The mockup designer's notes: the Overview page still says "Rust plugin · papote" where the other pages say "Rust plugin", and the mockup has no Browser row. The mockup is being aligned to the build (no cap bar, the callout, the footer).

### By conversation
**Built 2026-12-08** (`views/pages/memory/conversations.ts`), to the mockup ([[mockup:monitor-plugin#memory]]; the culprit page, [[mockup:monitor-plugin#culprit]], is aligned with it) except the cap bar below. A card on the **Memory** page, under the chart and the consumers, answers "which conversation is holding the memory?": what a conversation's `claude` and everything it starts hold together. It shows the **top 5** conversations by memory now, and is hidden when the **Agents** kind is not counted (`kinds` setting).

| Column | Meaning |
|---|---|
| Conversation | the title, as a link that opens the conversation ([where it goes](#the-owner-under-the-name)) |
| Processes | how many processes it owns now (its `claude`, a compaction's, and what they start) |
| Memory now | their RSS summed |
| `Peak, <range>` | the peak of that sum over the page's range ("Peak, 1 h"), never below Memory now |

**The cap bar is not built** (decided with the build 2026-12-08). The mockup draws a column **Of the cap**, a bar with a percent against the workspace's `claudeMaxMemoryMb` (default 4096 MB, amber from 80%), and a note under the table; the built card has neither. A native backend's `settings.get` answers only the plugin's own settings, and `claudeMaxMemoryMb` is a workspace setting of the Claude Code provider ([[Claude Code provider#Limits (workspace settings)]]), so Monitor cannot read it. The bar and its note are coded behind a `capMb` argument that the Memory page passes as `null` (`views/pages/memory.ts`, `conversations.ts`); the card shows top 5 with no bar, no note and no cap column. See [Gaps in the tab](#gaps-in-the-tab) for what it would need.

### The Dashboard panel ([[mockup:monitor-plugin#dashboard]])
**Built 2026-12-05** in `views/panels/health.ts` and `views/panels/health/` (`model.ts`, `poll.ts`, `draw.ts`, `strings.ts`), bundled to `dist/panels/health.js`. Monitor lends the **Papote's health** panel through `dashboard.panel` as `monitor.health` ([[Dashboard plugin#Lending a panel]]), 1 column by 3 rows on adding.

- **Rows:** CPU, memory and disk, chosen by `config.rows` (`["cpu", "memory", "disk"]`, read as untrusted input like any panel's `config`; all three when absent). Each row's name links to its page: `/monitor`, `/monitor/memory` and `/monitor/disk`.
- **Width:** at one column the sparklines cover 10 min. A wider panel gets 1 h sparklines and names each row's top consumer.
- **In the alert state:** a warning line on top names the culprit ("Memory over 25%", "for 3 min · rust-analyzer 5.8 GB") with **Show it**, which opens the culprit view; the row turns amber and shows a dashed threshold line; the footer ("All normal · N processes", **Open Monitor**) is dropped, because three rows have no room for both.
- **Polling:** `alerts` every 10 s; `processes` and `history` every 60 s (every 3 s until the backend's first sample), both with `watch: false`, so an open panel never keeps the sampler at its fast pace ([The `alerts` and `status` handlers](#the-alerts-and-status-handlers)); `disk` every 60 s. Only what the shown rows need, and nothing while the panel is hidden.
- **Departures from the mockup:** the sparkline sits in a frame under the row's name (a `ui-svg` is a framed box of at least about 50 px); the disk row has a bar of how full the drive is, not a sparkline; the panel's frame is not tinted in an alert; only the row's name is a link, not the whole row.

### The alert states in the pages
**Built 2026-12-05.** The pages read the `alerts` handler every 10 s (`ALERTS_MS` in `shared/poller.ts`) once a page wants it; the arithmetic is in `views/pages/alerts/model.ts` and the words in `pages/alerts/`.

| Page | The alert state |
|---|---|
| Overview | Tiles show "normal" or the alert badge, each with a footer stating the bar. The CPU sparkline has a threshold line. The **Events** card lists only alert starts and clearings (a clearing says how long the alert held), worded with today's settings |
| Memory | The **Fit / To the alert** switch, the alert line on the chart and a note stating the bar |
| Disk | The alert mark on the drive's meter, the warning badge, and the **days to the alert**: the data folder's change plus that of the workspaces' worktrees and mockups over the measurements kept, taken as a rate per day, against the free space above the bar (`diskEstimate` in `alerts/model.ts`). It says "not growing" when the pace is zero or negative, and shows nothing when the alert is off or already holds, the drive is unknown or less than an hour of measurements is kept |
| Processes | A dot on each process over an alert, with a legend. **From the alert at…** shows whenever the `pid:` filter names exactly an active alert's culprit (`alertOfFilter`), and the drawer gives the alert's text |

### The status item and the alert ([[mockup:monitor-plugin#alert]])
**Built 2026-12-04.** `plugin.json` has three `shell.status` items, all with handler `status`, side `right` and a `when: { setting: { statusItem: … } }` that shows exactly one for the `statusItem` setting ([[Plugin manifest]]); *Hidden* shows none.

| Item `id` | Shown when `statusItem` is | Text |
|---|---|---|
| `usage` | `memoryAndCpu` | memory and CPU, "1.2 GB · CPU 3%" |
| `memory` | `memory` | memory only |
| `alert` | `alert` (*Only during an alert*) | empty while no alert holds |

Normally the item shows "memory · CPU" with the `activity` icon, neutral, and links to `/w/<ws>/monitor`. During an alert **that has a culprit** it is amber (icon `triangle-alert`, tone `warning`, the tooltip naming the alert) and links to `/w/<ws>/monitor/processes/<pid>?filter=pid:<pid>`, the culprit view ([[mockup:monitor-plugin#culprit]]). An alert with no culprit (disk) turns the item amber and keeps the link to the tab. The sampler pushes a `status.changed` only when a value changed. Values carry no locale, so their words are English.

**Known flaw:** the `alert` item sends empty text when clear, with no icon and no link, and that leaves an **empty item** in the bar, because a handler's value cannot hide its item and a `when` condition tests settings only, not the alert state. Needs a shell request: hide an item whose text is empty, or a `when` condition on the item's own state ([Requests](#requests)).

An alert has five faces, all built: the amber status item, a toast with an entry in the bell, the Dashboard panel's alert line, the alert states in the tab's pages ([The alert states in the pages](#the-alert-states-in-the-pages)) and a **warning chip in the tab's header** (the first alert that holds, "Memory over 25% since 14:57", with "+N" for the others; `views/alertChip.ts`, used by `views/frame.ts`, **built 2026-12-05**). The toast is a plain notice, a title and a body with no buttons; titles carry the numbers, and they are English only because the core gives notices no locale. It names the alert and its figures, never an offer to stop anything. **A notice cannot carry an action, so the bell entry does not open the culprit**: only the amber status item, the panel and the pages open Processes filtered to it ([To decide](#to-decide)). With *notify* off, an alert still shows everywhere but the toast and the bell.

### How alerts are evaluated
**Built 2026-12-04** in `alerts.rs` (pure rules), `alerting.rs` (against the shared state) and `words.rs` (the English text). Checked after each sample, the disk after each measurement.

| Alert | Raised when | Culprit |
|---|---|---|
| Memory | the counted processes are above `memoryAlertPercent` of the computer's memory for `memoryAlertMinutes` | the biggest process now |
| CPU | above `cpuAlertPercent` for `cpuAlertMinutes` | the process with the most CPU-seconds since the crossing: each sample is weighted by the seconds since the one before, since the pace changes |
| One process | a process is above `processAlertGb`, at once; off by default | that process |
| Disk | free space on the data folder's drive under `diskAlertFreeGb`, after each measurement | none |

- **Clearing:** an alert clears once its value has stayed 5% under the bar for 60 s (disk: on one measurement). Switching an alert off clears it at once.
- **Kinds:** processes of an unticked kind are left out of the alerts.
- **Notices:** one per start of an alert, and only if it had been clear for 5 min, when `notify` is on. They go through a queue and leave at least 6 s apart, because the core drops any notice within 5 s of the last and the same title within 10 min (`crates/papote-core/src/plugin/plugin_notice.rs`).
- **State is in memory:** a restart clears the alerts and the events.

### The `alerts` and `status` handlers
`alerts` (params `{}`) answers what views need to draw the thresholds and the alerts:
`{ settings, active, events }`, where `settings` is `{ notify, memory: { on, percent, minutes, bytes|null }, cpu: { on, percent, minutes }, disk: { on, freeGb, bytes }, process: { on, gb, bytes } }`; `active` is `[{ id, since, overSince, value, bar, notified, culprit: { pid, startedAt, name, kind, rssBytes, cpuPercent } | null }]` with `id` one of `memory`, `process`, `cpu`, `disk` (in that order), `value` and `bar` in bytes (disk: free bytes) or a percent (CPU); and `events` is `[{ id, state: "started" | "cleared", at }]`, the last day before the last sample, filtered when read (a quiet day drops them without a new event), oldest first, at most 100. The Events card dates an event of another day. Times are Unix seconds.

`status` (params `{ workspace, id }`) answers the status item `id`'s value `{ text, icon?, tone, tooltip, link? }`.

The view handler `processes` answers `totals.byKind.<kind>` with `counted`, false for a kind unticked in `kinds`, so a page can leave it out of what it adds up. `processes` also takes `all` (default `false`; the tools do not): with `true` the answer has `others: [{ pid, parentPid, name, exe, startedAt, cpuPercent, rssBytes }]`, largest memory first, and `othersTotal: { cpuPercent, rssBytes }`, no command line.

`processes` and `history` take an optional `watch` (default `true`). A call marks the tab as watched for 30 s, which keeps the sampler at `sampleSeconds`; with `watch: false` it does not. The panel passes `false`; a value that is not a boolean is refused. **Built 2026-12-05.** The agent tools take no `watch`.

## The agent tools
Two read-only tools, lent to every agent in the workspace ([[mockup:monitor-plugin#agent-tools]]). Outside the plugin they are `monitor.processes` and `monitor.disk`. Neither is in `confirm`: they only read. Every result is JSON text for the model ([[Agent protocol]]).

| Tool | What it answers | Parameters |
|---|---|---|
| `monitor.processes` | `papote-server` and what it started as a tree: each one's kind, CPU and memory now, and its peak over the range | `kind?` one of `server`, `agent`, `lsp`, `plugin`, `terminal`, `other` (all when left out); `range?` `"10m"`, `"1h"` or `"24h"` (default `1h`); `top?` number: only the most memory-hungry processes with their parents (default all) |
| `monitor.disk` | Papote's storage: the size of each part of the data folder, the drive's free space and the largest items | `largest?` number of items to list (default 10); `category?` one of `store`, `plugin-data`, `plugins`, `claude-tmp`, `logs`, `other`, `worktrees`, `mockups` (all when left out); `worktrees` and `mockups` are reported separately as "In workspaces" and are not counted in the data-folder total |

**Owners in the answer** (**built 2026-12-08**, `backend/src/report.rs`). Each row of `monitor.processes` gains `owner`: `null` with no owner, else the core's `ProcessOwner` fields (`{ kind, … }` as in [Who owns a process](#who-owns-a-process)) plus `inherited: boolean`, true when the process took the owner from an ancestor's row. The answer also gains `byConversation: [{ id, title, workspace, processes, memoryNow, memoryPeak }]`, **present only when `kind` is `agent` or left out**, sorted by memory, largest first, in bytes. A compaction is counted with its conversation; `memoryPeak` is the peak of the conversation's summed memory over the `range`, never below `memoryNow`. It is the data of [By conversation](#by-conversation). The views' `processes` handler (the one that returns command lines) also answers `workspace`, this workspace's slug, and `folder` (the working folder) on a terminal shell's row; the tools give neither.

An agent that finds the cause cannot act on it: the tools say so, and its answer names the owner's remedy.

## Settings and alerts
Settings are saved in `<workspace folder>/.papote/settings/monitor.json` like any plugin's, only what differs from the defaults ([[Plugin manifest]] § Settings). That file is a flat object of scalars and string lists. The defaults come from [[mockup:monitor-plugin#settings]].

| Setting | Default | Meaning |
|---|---|---|
| `sampleSeconds` | 2 | How often CPU and memory are read: 1, 2, 5 or 10 s. While no Monitor view is open, every 10 s, enough for the alerts. Disk sizes are measured every 10 minutes whatever this is |
| `retentionDays` | 7 | History kept: 1, 7 or 30 days. Older samples are averaged: every sample for 1 hour, a minute's average for 24 hours, then 10 minutes'. About 9 MB for 7 days. **Clear the history** empties it |
| `notify` | on | A toast and a bell entry at the person's Notifications level. Once per crossing; again only after it has cleared for 5 min |
| Memory alert: `memoryAlert` (on), `memoryAlertPercent` (25), `memoryAlertMinutes` (1 or 5) | above 25% of the computer's memory, held 1 or 5 min | Papote's processes only, never the rest of the computer (25% of 32 GB is 8 GB) |
| Disk alert: `diskAlert` (on), `diskAlertFreeGb` (20) | free space under 20 GB on the data folder's volume | Checked when sizes are measured |
| CPU alert: `cpuAlert` (on), `cpuAlertPercent` (80), `cpuAlertMinutes` (2) | above 80% of the computer, held 1, 2, 5 or 10 min | Sustained, so a build's burst does not ring |
| One-process alert: `processAlert` (off), `processAlertGb` (4) | off; when on, a process above a number of GB | Catches a runaway language server before the total does |
| `kinds` | all ticked | Process kinds counted: agent sessions, language servers, plugin processes, terminal sessions and what they run, other children. An unticked kind is left out of totals, charts and alerts and shown greyed in Processes. `papote-server` itself is always watched |
| `statusItem` | memory and CPU | See the status item above |
| `publicIp` | on | Shows the public IP in the Overview header. Off: "public IP · off" and no lookup. The LAN address is always shown |
| `publicIpRefreshMinutes` | 60 | How often the public IP is looked up again: 10, 30 or 60 min or 6 h (360), default 1 h, as in the mockup. Also looked up when Monitor starts and when the header's refresh is pressed |

The settings file is flat, so each alert has flat keys (in the table); the mockup shows them under each alert. The settings page also lists what Monitor can reach (the same two sentences as the add card) and the two agent tools.

## What it reads
Everything below was checked in the repository on 2026-12-04.

### The processes
- **`papote-server`** is the desktop app's sidecar (`crates/papote-app`). The server takes `--data-dir <dir>` (`crates/papote-server/src/config.rs`), so its data folder is on its command line.
- **Plugin runners.** A `wasm` plugin runs as one `papote-plugin-runner` process per plugin per workspace, started through `papote-process` ([[Plugin runtime]], [[Plugin sandbox#The runner]]). It appears under that name, not as a "plugin host". A **native** plugin's process is its own program, so Monitor's own backend is a child of the server too, and shows as a plugin process.
- **Terminal sessions.** A [[Terminal plugin]] shell and its children (a dev server started in it) are the `terminal` kind.
- **Language servers and agent sessions** (Rust, TypeScript, Claude Code) are started by their plugins or the provider; each is a process whose parent is the server or a plugin process. The kind of a process with no owner row is worked out from its name, command line and parent ([Kind rules](#kind-rules)); one with a row takes it from its owner ([Who owns a process](#who-owns-a-process)).
- **A tree kill is the core's:** every spawn goes through `papote-process`, which puts the child in a Job object on Windows, so the tree under the server is reliable there ([[Backend design#Crates]]).

### Who owns a process
The core records it. **Built in the core 2026-12-08** (`papote-core::process_owners`, [[Backend design#Crates]]): each adapter that starts a process registers its pid with what it was started for, and a native backend reads the rows with the request **`processes.owners`** ([[Plugin sandbox#Power plugins]]; no params, answered to native plugins only). **Monitor's side is built the same day** (`backend/src/owners.rs`, `core_ask.rs`, `main.rs`).

- **The answer:** `{ "processes": [ { "pid", "owner", "since" } ] }`, oldest first, one row per pid, `since` in Unix ms. `owner` is tagged by `kind`: `conversation { id, workspace, title }`, `compaction { conversation, workspace, title }`, `plugin { id, workspace }`, `terminal { session, conversation, workspace }`, `browser`, `server-child`. A field not known is `null`; the conversation's `title` and `workspace` are read from the store at each ask, so a rename shows at the next one.
- **What is registered:** each segment's `claude` and the compaction's (the Claude Code provider), the Browser plugin's Chromium, each Terminal session's shell (with the conversation when an agent opened it) and each plugin's process per workspace. **Not registered:** the Runner's runs, the core command tool (`papote.run_trimmed`), `rtk`, git clone and the detection probes: direct children of the server with no row. What a plugin's runner starts sits under that plugin's row in the tree.
- **When it asks:** the sampler asks `processes.owners` before a sample, at most every 10 s (`EVERY`), and waits at most 5 s for the answer (`WAIT`), so a sample can wait that long while the core is slow. Between asks the last answer is used.
- **On the sampling pass** the backend **joins the rows by pid with the live tree**: a row means something only while its pid is a descendant of `papote-server`, since the OS may give a dead child's pid to another process before its row is dropped. A row whose pid is not in the tree is ignored, and so is a process that started more than 2 s after its row's `since` (`START_SLACK`: start times are whole seconds, `since` milliseconds), taken as a reused pid: it gets no owner.
- **Inheritance:** a process with a row gets its owner; its descendants inherit it unless they have a row of their own (a terminal's `node` under a `pwsh` row is the terminal's; a plugin's language server is the plugin's).
- **Kind:** the owner decides the kind of the process **with its own row** (`conversation` and `compaction` are `agent`, `plugin` is `plugin`, `terminal` is `terminal`, `browser` is `other`; `server-child` and a kind this version does not know say nothing, and the rules decide). A process that only **inherits** an owner keeps the kind the [kind rules](#kind-rules) give it, so a language server a plugin's runner starts stays `lsp`. The name and command-line rules below remain the fallback for processes with no row at all (the Runner's runs, probes, `rtk`).
- **Failure:** a runner or an old core answers `-32601`, a core that is stopping `-32001` ("the core is stopping"); a timeout or an answer of another shape is an error too. Any of them **keeps the last owners** (none yet at the start, so no owner is shown), and the backend logs the reason once per change of error (`main.rs`). The kind rules still decide every process no row names.

The mockup's "Review Git G1 step 2" and "Rust plugin" labels come from this ([The owner under the name](#the-owner-under-the-name)).

### Kind rules
Decided at step 1 and built in `plugins/monitor/backend/src/kind.rs`. They decide the kind of every process no row names (descendants of a registered process included, as [above](#who-owns-a-process)), and every process when the core gives no rows. The first rule that matches wins:
1. The tree's root is `server`.
2. A console host (`conhost`, `OpenConsole`) is `other`, whatever its parent.
3. A language server by name (`rust-analyzer`, `rust-analyzer-proc-macro-srv`, `tsserver`, `gopls`, `clangd`, `pyright`, `pylsp`, `jdtls`, `omnisharp`, `lua-language-server`, `taplo`, or a name ending `-language-server` or `-ls`), or `node`, `bun` or `deno` running a script whose name contains `tsserver`, `language-server`, `langserver`, `pyright` or `vtsls`, is `lsp`. The script is read by the rule of "Command lines never reach the tool" in [Built and not built](#built-and-not-built) (a path-looking argument or the `-m` module, never code after `-c`, `-e`, `--eval`, `-p`, `--print`).
4. An agent session, `claude` or `node`, `bun` or `deno` running `@anthropic-ai/claude-code`, is `agent`.
5. A plugin process, `papote-plugin-runner`, Monitor's own backend, or a program run from a plugin's dev copy (`plugin-dev/`, where the server starts every native backend), is `plugin`.
6. A shell (`pwsh`, `powershell`, `cmd`, `bash`, `zsh`, `sh`, `fish`, `nu`, `wsl`) whose parent is the server is `terminal`.
7. Otherwise the parent's kind, so what an agent, language server, plugin or terminal runs counts as theirs; a child of the server that matches nothing is `other`.

### The data folder
**Which folder.** `papote-server` requires `--data-dir` (`crates/papote-server/src/config.rs`), and the backend reads it from the server's command line (a relative one is taken against the server's working folder). Only when the command line cannot be read does it fall back to the desktop app's folder, the app data folder of `app.papote` (`%APPDATA%\app.papote` on Windows, `~/Library/Application Support/app.papote` on macOS), with `dev\` below it for a debug build ([[Backend design]]). The answer says which in `dataFolder.from` (`commandLine` or `default`). What the folder holds, from the code:

| Category (`monitor.disk` key) | What | Where |
|---|---|---|
| SQLite store (`store`) | `papote.db`, its `-wal` and `-shm` files, and migration snapshots named `papote.db.before-v<N>.<UTC time>.sqlite` | the data folder |
| Plugin data and caches (`plugin-data`) | each plugin's `${data}` and `${cache}`, per workspace | `plugin-data/<workspace>/<plugin id>/`, `plugin-cache/<workspace>/<plugin id>/` |
| Installed plugins (`plugins`) | the installed packages and their compiled code | `plugins/`, `compiled/`, `plugin-dev/`, `plugin-incoming/` |
| Claude Code's temporary files (`claude-tmp`) | copies of the images sent, one folder per conversation | `claude-code/tmp/<conversation id>/` |
| Logs (`logs`) | `papote.log` and `papote.old.log` of the desktop app, the only files counted | Tauri's log folder, **outside the data folder**: `%LOCALAPPDATA%\app.papote\logs` on Windows, `~/Library/Logs/app.papote` on macOS (with `dev\` below for a debug build). Known only when the data folder is the app's own; a server started with another `--data-dir` has no `papote.log` and `logs` is 0 |
| Everything else (`other`) | the rest of the data folder, one entry each: `browser/` (the Browser plugin's profile, and its temporary profiles in `browser/temp-profiles/`), `.papote-runs/`, `undo/`, `plugin-sources/`, `claude-code/home` and `claude-code/mcp` (only `claude-code/tmp` is `claude-tmp`), `experimental.json`, `papote.lock`, and in a release data folder `dev/`, the debug build's whole data folder | the data folder |

The log files count in the data folder's total as Papote's own storage though they live elsewhere. Conversations, their messages and the saved output of runs are rows in the SQLite store, not files.

Two more categories are **in the workspaces**, outside the data folder, and the Disk page and `monitor.disk` report them separately, not counted in the data-folder total: `worktrees` (`.papote/work/<name>`) and `mockups` (`.papote/mockups/`, where the Mockups plugin keeps them: `plugins/mockups/backend/src/store.rs`; not `.papote/design/`, which is the design folder of the repository's own agents). Nothing creates `.papote/work/` worktrees yet ([[Git plugin]]), so `worktrees` is 0 for now.

**How it measures.** By walking the folders' listings, never opening a file. **Sizes are file lengths**, not allocated space, so a hard link counts once per name and pnpm's `node_modules` (hard links into its store) is overstated; a sparse or compressed file counts at full length. **Junctions and symlinks are never followed** (they count 0), so a link cannot count another folder twice or loop. What cannot be read is counted in `unreadable`.

**Workspaces.** The backend is given only the workspace's slug (`PAPOTE_WORKSPACE`), not its folder. It finds workspace folders from the `papote/workingFolder` of tool calls it receives and from the working folders of the agent sessions, language servers and terminals it sees running; the folder is the nearest one up with a `.papote` holding `work` or `mockups`. What is kept is the workspace's root, not each working folder (a worktree of it is the same workspace), and a folder in no workspace is ignored. So **a workspace counts only while something of it runs** or has called a Monitor tool; a new workspace seen starts a measurement soon, but never within 60 s (`MIN_GAP`) of the last walk's start, and one seen during a walk is measured next.

### The answer of `disk`
The tool and the handler answer the same JSON (`disk_report.rs`; paths absolute, sizes in bytes, times in Unix seconds). Before the first measurement it is `{ "measuredAt": null, "measuring": true }`.

| Field | Meaning |
|---|---|
| `measuredAt`, `nextAt`, `tookMs` | when it was measured, when the next is due (10 min later), how long the walk took |
| `dataFolder` | `path`, `from` (`commandLine` or `default`), `found` (the folder exists), `size` (the categories in the data folder, logs included) and `change` |
| `logFolder` | the log folder, `null` when not known |
| `changeSince` | when the `change` figures start: 24 h before, or the first measurement kept when the backend started less than 24 h ago (history is in memory); `null` and every `change` `null` with no earlier measurement |
| `categories` | one per category (or the one asked): `key`, `inDataFolder`, `size`, `items`, `change` (bytes, signed). `items` counts files for `store` and `mockups`, workspaces for `plugin-data`, plugins for `plugins`, conversations for `claude-tmp`, worktrees for `worktrees`, entries for the others |
| `workspaces` | per workspace found: `folder`, `workspace` (slug, or `null`), `worktrees` and `mockups` as `{ size, items }` |
| `inWorkspaces` | the sum of the workspaces' `worktrees` and `mockups` |
| `volume` | `mount`, `total`, `free` of the drive holding the data folder, `null` if none |
| `largestOver`, `largest` | the threshold and the largest files and folders (`path`, `size`, `folder`, `category`), largest first, the deepest only (a worktree's `target`, not the worktree). The threshold is 250 MiB, or 1% of all storage when that is less, never under 1 MiB; items are kept down to three levels below a category's root |
| `unreadable` | entries that could not be read, not in the sizes |

### History and disk
**History is kept in memory for now (decision 2026-12-04) and is lost on restart.** It uses the averaging of `retentionDays`: every sample for 1 hour, minute averages for 24 hours, then 10-minute averages, each with its peaks. At most 2,000 ended processes are kept, and a process is keyed by PID plus start time, so a reused PID is a new process. A native backend gets `PAPOTE_WORKSPACE` and `PAPOTE_PLUGIN` but **no data folder variable**, and `${data}` is not given to it ([[Plugin sandbox#Power plugins]]; file roots for native backends are on the [[Roadmap]]), so persisting is [To decide](#to-decide). Disk sizes are measured on their own thread, once at start and then every 10 minutes (and soon after a new workspace is seen, at least 60 s after the last walk began), not at every sample, so a long walk never delays a sample. The earlier measurements kept for the 24 h change are in memory too.

### Public IP
Decision 2026-12-04: the Overview header shows the computer's public IP and LAN address with a copy button each.
- **Provider and family (decision 2026-12-04):** `api.ipify.org`, IPv4 only. No IPv6 address is looked up or shown (no `api6.ipify.org`), and the URL is not configurable, so the network permission never depends on a setting.
- **Public IP:** one HTTPS GET to `https://api.ipify.org` (plain text answer, the address). It sends no identifier, no cookie and no Papote data; the service sees the computer's address, which is what is being asked for.
- **LAN address (decision 2026-12-04, settles "which LAN address wins"):** read locally, no request, on each `addresses` call (`lan.rs`). It is the address of the **default route**, found by a UDP socket "connected" to `192.0.2.1` (TEST-NET-1; connecting only consults the routing table, nothing is sent), named by the interface sysinfo lists with that address; the interface is `null` when sysinfo does not list the adapter (a VPN's virtual adapter on Windows). Without a default route, or when its address is loopback, link-local, unspecified, broadcast or multicast, the answer is the first address that is none of those, going through the interfaces by name; `null` when there is none.
- **The lookup** (`lookup.rs`, `public_ip.rs`) is `ureq` 3 with rustls, blocking, on its own thread. It waits for the settings that come with `initialize` before any request, so a `publicIp` turned off is never overridden by the default; off means no request. A change of settings wakes it. A first failure waits 1 min, then 2, 4, 8 and 16, never more than `publicIpRefreshMinutes`; the last good address is kept with its time. The request is HTTPS only, follows no redirect, times out at 15 s, reads at most 64 bytes of the answer, sends `User-Agent: papote-monitor` and keeps no cookie. The answer must be exactly one IPv4 address (white space around it aside) that is not unspecified, loopback, broadcast or multicast; anything else is an error.
- **The proxy:** the lookup reads `HTTPS_PROXY`, `https_proxy`, `HTTP_PROXY`, `http_proxy`, in that order, and uses the first non-empty one if it is an `http://` URL (Papote's proxy speaks HTTP `CONNECT`); `ALL_PROXY` is never read, and with no usable variable it connects directly. The credential in the URL goes as `Proxy-Authorization` on `CONNECT api.ipify.org:443` (what `ureq` does with it), and the password is masked in any error text.
- **The `addresses` handler** (params `{}`, no agent tool: an agent has no need of it) answers `{ lan: { address, interface } | null, publicIp: { state: "on" | "off" | "unavailable", address?, checkedAt?, lastGoodAt?, error? } }`, times in Unix seconds. `off`: `publicIp` is off. `on` with no address yet: before the first answer. `on` with `address`, `checkedAt` and `lastGoodAt`: the last lookup succeeded. `unavailable`: the last lookup failed, with `error` and `checkedAt`, and `address` and `lastGoodAt` when an earlier lookup succeeded.
- **Permission:** the manifest declares the item `network:https://api.ipify.org` (the format is `https://host`, which allows `host:443`: [[Plugin sandbox]]). For a native backend this is parsed and shown on the add card, and gives the process `HTTPS_PROXY` with a credential scoped to that host, but nothing stops it from connecting elsewhere: the proxy variables are advisory ([[Plugin sandbox#The proxy and its credential]], [[Plugin sandbox#Power plugins]]). So "that host only" is a promise Monitor's code keeps, not one the sandbox enforces. Monitor should send the request through the proxy variables so that it is reported in the Activity log.
- **Built 2026-12-04** (step 3 of the backend); the views that show it are not ([Built and not built](#built-and-not-built)).

## Where it is
- **A tab,** `shell.tab` with the id `monitor`, address `/w/<workspace>/monitor` ([[URL format]]); a `shell.status` item; a `dashboard.panel` contribution `health`; two tools. The tab is **not** drawn from a native process: the backend serves it through handlers and the views run in workers as any plugin's do.
- **Keep it running.** A sampler that is stopped by the idle stop misses the time it was off, so the manifest sets `backend.keepAlive: true` ([[Plugin manifest]]), the same reason [[Terminal plugin]] weighed for its sessions. The cost is one small process always on.
- **Notices.** The backend raises an alert with the `notice` notification (a title and a body, kept in the bell and shown as a toast signed with the plugin's name). The core drops the same title within 10 minutes and any notice within 5 s of the last (`crates/papote-core/src/plugin/plugin_notice.rs`).

## Manifest
Abridged from `plugins/monitor/plugin.json`.
```json
{
  "id": "monitor", "name": "Monitor", "category": "Tools", "version": "0.1.2", "api": 1,
  "description": "Watches papote-server and what it starts: processes, memory and disk, with alerts.",
  "power": true,
  "backend": {
    "kind": "native",
    "run": ["dist/backend/papote-plugin-monitor"],
    "windows": ["dist/backend/papote-plugin-monitor.exe"],
    "keepAlive": true
  },
  "permissions": ["network:https://api.ipify.org", "capability:clipboard.write"],
  "tools": { "processes": {}, "disk": {} },
  "contribute": {
    "shell.tab": [{ "id": "monitor", "title": "Monitor", "icon": "activity", "view": "dist/views/tab.js" }],
    "shell.status": [
      { "id": "usage", "handler": "status", "side": "right", "when": { "setting": { "statusItem": "memoryAndCpu" } } },
      { "id": "memory", "handler": "status", "side": "right", "when": { "setting": { "statusItem": "memory" } } },
      { "id": "alert", "handler": "status", "side": "right", "when": { "setting": { "statusItem": "alert" } } }
    ],
    "dashboard.panel": [{ "id": "health", "title": "Papote's health", "view": "dist/panels/health.js", "width": 1, "height": 3 }]
  }
}
```
A view's path in the manifest is a **built file** (`dist/views/tab.js`), not a source path (`views/tab.js`). The `run` argv is `dist/backend/papote-plugin-monitor`, with `windows` giving the `.exe`. `permissions` holds the one lookup host (`network:https://api.ipify.org`) and `capability:clipboard.write`, which the copy buttons need, and nothing else. The icon is `activity`; the status handler is `status` (the file also gives each item a title and icon, left out above).

## Built and not built
**Built (2026-12-04), step 1 of the backend, in `plugins/monitor/`:** the plugin skeleton and manifest (`experimental: true`), the native Rust backend, the process sampler and its history, the `processes` handler, the `history` and `clearHistory` handlers, and the `monitor.processes` tool.

**Decided at step 1 (2026-12-04):**
- **Finding the server:** `papote-server` is Monitor's own parent process, because the host starts the native program directly; the backend walks down the tree from it.
- **Language:** the backend is Rust, using `sysinfo` 0.38.
- **Command lines never reach the tool:** they can hold tokens. `monitor.processes` gives only the script name for `node` and `python`, and only when it is sure it is one: the first argument that is not a flag and looks like a path (it has a `/` or `\`, or a script extension: `.js`, `.mjs`, `.cjs`, `.jsx`, `.ts`, `.mts`, `.cts`, `.tsx`, `.py`, `.pyw`, `.pyc`), as a lowercase file name, or the module `-m` names. The argument of `-c`, `-e`, `--eval`, `-p` or `--print` (alone, attached, or last in a group such as `-pe`) is code that may hold a token: it is never shown, nor anything after it, and the process then has no script name (`script` in `backend/src/kind.rs`). The views' `processes` handler returns `command` and `exe`.
- **Sampling pace:** the core does not tell a plugin when its views open or close, so a call to the `processes` or `history` handler marks the tab watched for 30 s, unless it passes `watch: false` (the Dashboard panel does). Samples come every `sampleSeconds` while watched and every 10 s otherwise. The views must therefore poll at least every 30 s.
- **Experimental (until 2026-12-05):** the plugin was `experimental: true` until the Dashboard panel and the alert states in the pages were built. **Built 2026-12-05:** the flag is removed from `plugin.json`.

**Built (2026-12-04), step 2, disk:** measuring every 10 minutes and once at start (also soon after a new workspace is seen), in `disk.rs`, `places.rs`, `walk.rs`, `disk_report.rs` and `measurer.rs`; the `disk` handler and the `monitor.disk` tool, answering as in [The answer of disk](#the-answer-of-disk). 

**Built (2026-12-04), step 3, public IP and LAN address:** `lan.rs` (the default route's address), `public_ip.rs` and `lookup.rs` (the lookup thread, backoff, proxy), the `publicIp` and `publicIpRefreshMinutes` settings in `config.rs`, and the `addresses` handler in `plugin.rs`, answering as in [Public IP](#public-ip). No agent tool.

**Built (2026-12-04), the tab,** in `plugins/monitor/views/` (`tab.ts` bundled to `dist/views/tab.js`, a Web Worker drawing with the SDK's `ui-*` components):
- **The frame** (`frame.ts`): the header (state, version, PID, uptime, process count, the computer, CPU and memory, LAN address, public IP in its four states, "sampled every N s"), the page chips and the **Range** switch. The address is the truth: `/w/<workspace>/monitor[/<page>[/…]]?range=`, 10 min by default; choosing a page or a range navigates.
- **Polling** (`shared/poller.ts`): `processes` every `intervalSeconds` of its last answer, kept within 2 to 10 s (so the backend stays inside its 30 s "watched" window); `history` every 10 s on 10 min and on 1 h (it returns the whole window, so it is not read at the sample pace), every 60 s on 24 h; `alerts` every 10 s; `processes` carries `all: true` once every 10 s while the **All processes** box is on, the reads between keeping the last list; `disk` every 5 s until the first measurement, then every 60 s; `addresses` every 60 s. All timers stop while the tab is hidden and a source read again at once on return or when the range changes.
- **The four pages:** Overview, Processes, Memory and Disk (`pages/*.ts`).
- **Processes addresses:** `/monitor/processes/<pid>?filter=pid:<n>&kind=&sort=&dir=&view=flat` (`kind` one of the kinds, `view=flat` only when flat). The page filtered to a process with its drawer open is the culprit view of the mockup; the alerts step will link to these addresses.
- **A process's state is derived from CPU:** *active* at 0.1% or more in the last sample, otherwise *idle*. It is not read from the operating system.

**Built (2026-12-04), alerts and status items:** the four alerts, their notices, the three status items and the `alerts` and `status` handlers, in `alerts.rs`, `alerting.rs`, `words.rs`, `config.rs`, `plugin.rs` and `plugin.json`, as in [The status item and the alert](#the-status-item-and-the-alert) above.

**Built (2026-12-05), the Dashboard panel and the alert states in the pages:** as in [The Dashboard panel](#the-dashboard-panel) and [The alert states in the pages](#the-alert-states-in-the-pages). With them, four small changes:
- the header's alert chip (`views/alertChip.ts`, in `views/frame.ts`): confirmed in the code;
- `watch: false` on the `processes` and `history` handlers, used by the panel: confirmed (`plugin.rs`, `plugin_tests.rs`, `panels/health/poll.ts`);
- `experimental: true` removed from `plugin.json`: confirmed;
- a wrap fix: **built**. The shell's table cells break words anywhere and `ui-table` has no no-wrap prop, so the Memory page's Top consumers table (`views/pages/memory/consumers.ts`) now has column headers ("Process", "Change", "Memory"). A header never wraps, so "Change" gives that column a minimum width. A no-wrap option on `ui-table` is under [Requests](#requests).

**Built (2026-12-08), owners and memory by conversation,** version 0.1.1 to 0.1.2 (`plugin.json`, `package.json`, `Cargo.toml`, `Cargo.lock`). The core side is the registry and `processes.owners` ([Who owns a process](#who-owns-a-process)). In `plugins/monitor/`: the backend joins the owners with the tree (`owners.rs`), asks the core (`core_ask.rs`, `main.rs`), computes `byConversation` (`conversations.rs`) and answers it (`report.rs`, `plugin.rs`); the views show the owner under each name, the drawer's owner and **Open the conversation**, and the **By conversation** card ([The owner under the name](#the-owner-under-the-name), [By conversation](#by-conversation)). **Not built from the design:** the cap bar ([Gaps in the tab](#gaps-in-the-tab)).

**Not verified by the builder (2026-12-08):**
- the real `papote-server`'s answer to `processes.owners`: the titles, and the compaction and terminal rows were tested against made-up answers, and the core's latency is not measured (a sample can wait up to 5 s while the core is slow);
- whether the shell opens another workspace's conversation from `?c=` (avoided: it uses `/c/<id>`);
- how the owner line wraps in narrow tables;
- the Add card's "What Monitor reads" string does not yet mention owners (a plugin string; see the add card, [Adding it](#adding-it)).

**Not built:** nothing else of the plan is left unbuilt. What remains are requests to the platform and the backend, listed under [Gaps in the tab](#gaps-in-the-tab) and [Requests](#requests). The mockup `.aide/mockups/monitor-plugin` is the approved drawing.

## Gaps in the tab
What the tab does not yet do as the mockup draws it, and why (2026-12-04). The requests are collected under [Requests](#requests).

- **Kind and category colour keys:** views can use only the shell's tones, and `ui-svg` is a framed box of at least 48 px, so a small swatch cannot be drawn.
- **Show in Explorer:** no view action opens a local path.
- **The Memory page's stacked chart draws a slope across a pause.** The gap is **built 2026-12-08** everywhere else: `ChartSeries.values` takes `null` for a missing sample and `ui-chart` breaks the line or area there ([[Plugin SDK]]), and the tab puts a `null` where two points are more than 3 times the usual spacing apart (the median, at least 30 s; `shared/series.ts` `gapped`), on the Overview's CPU and Memory tiles, the health panel's rows and the process drawer's memory chart. The Memory page's stack (`pages/memory/model.ts` `stackKinds`) shares its times, totals and peaks in aligned arrays, so a gap there needs a change of its own: not built.
- **The Events card** has no peaks and no agent sessions, only alert starts and clearings.
- **Measure now, NTFS, in-use memory and the commit size:** the backend does not provide them.
- **The bell entry** offers only "See Activity", not the culprit (a core and shell request).
- **The `activity` icon** is missing from the shell's icon set, so the tab and the status item show a square (a shell request).
- **The Disk page** may list a workspace folder that has moved, since workspace folders are found from the processes' working folders.
- ~~**Owner labels and Open the conversation:** the owner of a process is unknown.~~ **Closed 2026-12-08:** the core gives it (`processes.owners`) and the views show it ([The owner under the name](#the-owner-under-the-name)). A process with no row (the Runner's runs, probes, `rtk`) still has no owner.
- **The cap bar of By conversation:** a bar against the workspace's `claudeMaxMemoryMb` needs the core to offer that value to native backends (`settings.get` answers only the plugin's own settings). It would also be approximate: the cap is per `claude` run and, on Windows, counts commit charge (private bytes), while Monitor reads resident memory, so the percent is not the figure that triggers the provider's limit ([[Claude Code provider#Limits (workspace settings)]]).
- **Chart text:** charts carry no text, so the axis labels and the peak are said in words above the chart.

## Differences between the mockup and the code
The mockup was updated to follow this page and draws sample data, so its numbers and names are illustrations. Where the built tab departs from it, [Gaps in the tab](#gaps-in-the-tab) lists each with its cause.

## To decide
- Whether the **All processes** mode stays. It lists the computer's other processes, which the Rules otherwise rule out, and was built on purpose on 2026-12-06; removing it, or keeping it and stating it on the add card as it is above, is the person's choice.
- Persisting history (a file of samples, SQLite) and where, since a native backend gets no `${data}`; it is in memory for now. And whether it is kept per workspace or once for the server.
- Threads and handles in a process's drawer.
- A process whose parent ended drops out of the tree (it is no longer a descendant of the server); whether to keep it, re-parented.
- An optional core change forwarding `plugin.viewOpened` and `plugin.viewClosed` to the plugin, which would make the sampling pace exact instead of the 30 s "watched" window.
- One sampler per workspace that adds Monitor, or one shared. As it stands each workspace runs its own process and measures the same thing.
- ~~How a process's owner (conversation, plugin) is learned when the core answers a native backend only `settings.get`, `slot.call` and `slot.list`.~~ **Decided 2026-12-08:** the core records it and answers `processes.owners` to native plugins ([Who owns a process](#who-owns-a-process)).
- Whether the core should offer the workspace's `claudeMaxMemoryMb` to native backends, so By conversation can have its cap bar (not built; [Gaps in the tab](#gaps-in-the-tab)). The figure would be approximate either way.
- How the bell entry opens the culprit: a notice carries no action, so it cannot today; what the core could let a notice open is to be checked ([[Plugin manifest]]). The amber status item does open it.
- Whether `browser/` (the Browser plugin's profile) and `dev/` (a debug build's data folder inside a release one) get categories of their own; both are `other` for now.
- `reveal(path)`: whether a view action may open a local path in the file manager, scoped to the folders the plugin knows (the data folder, a workspace's `.papote`). It needs a design decision on what scope is safe ([Requests](#requests)).
- The host giving native backends the workspace folder and the data folder as `PAPOTE_*` variables, so Monitor need not read the server's command line or guess workspace folders from tool calls and process working folders (a workspace with nothing running is missed today).

## Requests
What the tab needs from the platform or the backend to close the [gaps](#gaps-in-the-tab), by who would build it (2026-12-04).

| To | Request | Closes |
|---|---|---|
| Shell, SDK | A colour swatch component, or a `color` on `ui-badge` / `ui-chip` | The kind and category colour keys |
| Monitor | A gap in the Memory page's stacked chart (the SDK and `ui-chart` take `null` now) | The slope across a pause on the Memory page |
| Shell | A `reveal(path)` view action scoped to the plugin's known folders (needs a design decision) | Show in Explorer |
| Shell | A **Reload** for a running plugin. A rebuilt view shows only after the plugin restarts, and Reload is offered only on a failed plugin | Development: seeing a rebuilt view |
| Backend | ~~A settings or thresholds field in the answers views read~~ **Done 2026-12-04:** the `alerts` handler answers `settings`, `active` and `events`; ~~the pages use it~~ **Done 2026-12-05** | The threshold lines, Fit / To the alert, the disk alert mark, days to the alert, the events card |
| Backend | ~~An optional `watch: false` on `processes` and `history`~~ **Done 2026-12-05** | The panel keeping the sampler fast |
| Shell | The `activity` icon in the icon set | The square shown for the tab and the status item |
| Backend | An on-demand measurement, NTFS, in-use memory and commit size | Measure now, NTFS, in-use memory, commit size |
| Shell | Hide a status item whose text is empty, or a `when` condition on the item's own state | The empty "Only during an alert" item while no alert holds |
| Core, Shell | A notice that can carry an action (open an address) | The bell entry opening the culprit (today only "See Activity") |
| Shell | A no-wrap option on `ui-table` (cells break words anywhere today) | The Top consumers table relying on column headers for minimum widths |
