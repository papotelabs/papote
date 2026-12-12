# Roadmap

What comes after the first release ([[MVP scope]]). Roughly in order: the first sections come first, the later ones have no order yet. Undecided questions are in section 10 at the end. When one is settled, write the answer into the page it concerns and remove it here.

## 1. Power plugins and safe mode (next)

- Plugins with extended rights: no sandbox, native backends in any language, able to change the whole shell. Native backends are already allowed in plugins whose manifest says `"power": true`, with the add card's warning (decision 2026-12-04, [[MVP scope]]); what remains is the rest of this section.
- A separate confirmation step before adding a power plugin (the add card is the only one today). A native plugin added before has `power` false in its stored grant and is refused until removed and added again.
- Safe mode: start with power plugins off, after two failed shell loads, with Shift held or `--safe-mode`.
- Replacing or hiding core parts; core parts as bundled plugins.
- A power plugin's `shell` module: an ES module imported into the shell's window, receiving a versioned `papote` host API object. `power` is a plain boolean in the manifest today ([[Plugin manifest]]).
- A warning after a Papote update that power plugins may break; a shared power plugin labelled **Power plugin** on the store page, the add card and Settings › Marketplace.
- A native backend's program found on `PATH` at spawn, not from the recorded path.
- File roots for native backends: listing `appData`, a literal root inside the plugin's own `${data}` flagged `appData`, and the stored add card's `unusableHere`.
- The first plugin that needs a native backend would be [[Monitor plugin]] (proposed, read-only). It no longer waits on the roadmap: this release allows native backends in power plugins (decision 2026-12-04, [[MVP scope]]).

## 2. The Runner

- Run the workspace's scripts: the third plugin of the Dev starter, after Files and Git. **Specified 2026-12-05 (simplified the same day), built 2026-12-05/06:** [[Runner plugin]], a list of scripts, a Run and History view, a Dashboard panel, MCP tools and an agent. It uses the log widget's lines ([[Log widget]]) and the core's `run` host capability for the processes ([[Runner plugin#Where the processes live]]).
- **Left after the build:**
  - A plugin answering view calls while a tool call waits: today a wait holds the plugin (one call at a time), so tool waits are capped at 10 s.
  - Hosted slot views following a `navigate`, or an `href` on `ui-list-item`, and a list that grows in a panel, so the Dashboard's rows can be whole links.
  - A Dashboard entry field for a head link (**Open Runner** in the frame's head).
  - Widening the `.cmd` launcher character set (`~ # $ [ ] { } * ? '` and non-ASCII), the person's decision.
  - Whether a plugin's own gated tools should skip the core's first-use card.
  - The fixture stamp in `crates/papote-plugin-runner` should cover `test-plugin/src/fetch.rs`.
  - A test that compares the shell's `HOST_WORDS` with the core's labels (`HostCapability::label()`).
- **Later** (cut from the first release on 2026-12-05, Person: "simplify a lots"; the decisions already taken stay):
  - **Preview** of the running app. **Decided 2026-12-05:** a `browser:` link first, then an embedded `ui-browser` beside the log, under a narrow, loopback-only `browser.preview` permission (not `browser` or `browser.person`, both able to reach the person's signed-in page). It needs the Browser plugin to lend `ui-browser` a `url` and a `chrome` prop that open a page of the view's own ([[Browser plugin]]).
  - **Ports.** A preferred or `"auto"` port, loopback-only probes, the URL read from the output (the first `http://localhost:N` it prints). **Decided 2026-12-05: first come keeps the port**: a later run of the same app takes the next free port, or is refused when its script fixes the port and cannot move, offering **Stop it and start here**, **Start anyway** and **Cancel**.
  - **Detection** of scripts from `package.json`, `Cargo.toml`, `manage.py`, `pyproject.toml`, `go.mod`, `Makefile`, `justfile`, `deno.json` and `Procfile`: reads files, runs nothing, the person adds a suggestion; the runner picked from the lockfile. A compose file gets none (the [[Docker plugin]]'s).
  - **Files gutter ▶ marks** on `package.json` scripts, `Cargo.toml` targets and `Makefile` targets, as a link action to the tab (the editor does not run `handler` actions). Needs the Runner back among the `files.editor.gutter` contributors of [[Files plugin]].
  - **Status item and palette commands:** a status item for live runs (fed by a core push, since a status handler may not ask the core), **Run…**, **Stop all runs**, **Restart last run**, **Go to run…**, and `runner:` links.
  - **Runs in:** a run in a conversation's working copy, with the scope switch.
  - **Build steps** inside a script, `kind` (service or task), `ready` (port, log pattern or delay), `stop.command` and `after` ordering.
  - **Debug with agent:** a prepared conversation with `runner.engineer`, the run's last lines fenced as untrusted, capped at 700 characters.
  - Also: tests pane, debugger, a run in a terminal, restart on crash or file change, `secret:` references in `env`, a process count (`papote-process` does not list a Job's members).

- **Workflows** (designed 2026-12-08, not built): named chains of agent, command, pause, notify and http steps, started by hand, on a schedule or on an event: [[Workflows plugin]].

## 3. Plugin updates and the catalogue

The first release ships Papote's own update and the built-in plugin source only; much of plugin updates and remote sources is built behind flags ([[Updates and distribution]]).

- **To finish:** the update card when a new version asks for more permissions, and whether it is raised once or per workspace; what happens to a running conversation when a plugin it uses is updated; turn on `remoteMarketplace` by default (off in `crates/papote-core/src/experimental.rs`), or remove the flag. `updates` is on by default (**done 2026-12-04**).
- **To decide:** a plugin source removed or turned off while one of its plugins is added to a workspace (refuse the removal too, or keep the "unavailable" state and word it in the shell); whether security fixes are told despite automatic updates being left out of the digest; whether the built-in export refreshes when Papote updates; the "Built in" derived row of the Marketplace's source filter.
- **To check:** a real plugin update end to end, from `papote-publish` to an installed app.
- Root key rotation of a badge-granting source (ask the person again, show "Key renewed" on its row; the TUF chain is followed with no re-confirmation today); pinning a plugin and a per-plugin update policy.
- Compatibility resolved all or none across several plugins; plugin data migrations with a snapshot first; the update's Undo blocked with a warning when a later step depends on the new version; a race in the auto-update pass (a turn starting between the last check and the install).
- Per-publisher delegated targets (a badge naming the publisher, several publishers in one source); a Mirror source kind; signing a **file** install; install counts, ratings, reviews and publisher accounts (a static repository holds none, so "Most used" is not in the sort list).
- Publishing `@papote/plugin` to npm ([[Plugin SDK]]). Before it: one worker per card instance (fifty cards run fifty workers, [[Remote rendering]]); the `view-event` message carries no instance id, so the shell sends it to each worker. The Demo plugin, the SDK's example, reads its journal from the last 256 KiB only, so its roll count is capped.
- Small gaps in the sources UI: a download progress for a plugin install; the toast's **Show in Marketplace** action; `InstalledPlugins.local` not refreshed by a hot add of a local folder; the "Sources in Advanced" links not scrolling to Sources.
- Settings › General update card: the "plugin isn't ready" section in the pre-flight, a release notes link, holding new turns while an install waits, and the data snapshot sentence.
- Papote's own update: the pre-flight with a running turn, the `on-quit` setting, the beta channel and a data migration across an update were never run end to end.

## 4. Agents and providers

- Other outside agents: Codex, Zed's ACP ([[Agent protocol]]).
- Skills, agent memory, todo tools ([[Agent protocol]]).
- Personal agents in `~/.papote/agents/`.
- `call_agent` running four at once (calls run one after another today), and a `review` flag that leaves the `agent-call` card pending with **Run** and **Decline** ([[Core tools and cards]]).
- Provider plugins: a plugin that supplies a model endpoint and usage ([[Providers]]).
- Providers: the OpenAI-compatible (OpenAI, Mammouth) and Ollama adapters, each turning its "detected, not supported yet" row into available; the Codex adapter; **Add provider** with a key stored in Papote; Detect for other OpenAI-compatible keys and for Ollama on another address; the **Who runs on what** and **Usage & budget** cards (usage per workspace and provider against a monthly budget, with threshold notifications); **Own working folder by default** in Settings › This workspace.
- Rate-limit choice in Settings › Providers & models (wait for me, retry once, keep retrying with backoff), with a workspace override; today the card counts down and Retry is enabled at zero.
- Budget reached: the card (raise the budget, continue once, switch model) and `budget-paused` for the workspace and provider scopes ([[Providers]], [[Core tools and cards]]).
- Compaction runs by hand only. To build: running it between steps past a threshold (85% of the window, a setting), **Compact after this step**, summarising in chunks, keeping the open state and a verbatim tail of about 20% of the window, the `compaction-failed` reason raised by the core (**Retry**, **Switch model**), and **Compact and retry** on a `context-full` `turn-failed` card ([[Agent protocol]]). In Advanced: **Model that compacts** and the result-size settings.
- Claude Code provider ([[Claude Code provider]]): the plan usage as a status-bar item; a "do not count" per provider for the estimated cost; `call_agent` of a nested agent on this provider (it needs its own session); `WebFetch` and `WebSearch` stay off until a web plugin exists; capturing the `rate_limit_event` statuses past `allowed`, the signed-out `result` and the exit code of `claude auth status`; checking macOS and Linux; a retry after the corrupt-image failure re-sends the message into a session that already has it.
- Agent model order: a workspace-wide default step; the notice line does not say when a Settings default was skipped, nor when a model the file asks for is unavailable later.
- Agent names: core agents as `papote.<name>` (the Assistant is `assistant` today), no repeated id in a plugin's agent name (`git.engineer`, not `git.git-engineer`), a warning in Settings › Agents when a workspace and a personal agent share a name; name rules for plugin ids and tool names.
- Automatic matching of a Home request to a workspace.
- **External MCP servers** (**built 2026-12-08**, [[External MCP servers]]): Papote as an MCP client of remote servers over Streamable HTTP, their tools served as `<link>.<tool>` for every provider, defined once in Settings › MCP servers and turned on per workspace, added by the person or by an agent's `papote.link_mcp` card. In steps: names and registry; the HTTP client; storage and the engine; secrets and bearer or header sign-in; the settings page; `papote.link_mcp` and its card; OAuth; review of new and changed tools (all built). After v1: resources and prompts, the stateless MCP revision, legacy SSE, OAuth on a hosted box.

## 5. Customisation

- A customisation as a **plugin-shaped folder** (manifest, code, views, rules) inside the workspace folder, git-trackable, run by the plugin runtime. No Git in the core.
- The loop: ask in the conversation → one change (plugin, link, script, view, schedule or rule; a schedule is a [[Workflows plugin]] trigger) → a preview outlined on the page → **Keep** (listed in Customisations, with its own Undo) or **Discard**. Code may go to a cheaper local-model agent.
- History: each step versioned and restorable; steps may depend on each other (undoing one warns about and pauses the rest); "Edit with the Assistant". Addresses `/w/<workspace>/customisations[/<custom>[/<step>]]` ([[URL format]]).
- **Share to catalogue**: package a customisation as a plugin, ending on a confirmation; version, category and description matter only when shared ([[Customisation]]).

## 6. Plugins and slots

- Conversation hooks (turn start and end, around tool calls): a per-turn view and undoing a turn in Git ([[Git plugin]]).
- Services and triggers, plugin-to-plugin calls ([[Plugin isolation]]). Triggers that start workflows (schedules and four events) are designed in the core, not as plugin triggers: [[Workflows plugin#Triggers]].
- A TypeScript backend SDK (`@papote/plugin/backend`, compiled with `jco componentize`), if wanted: a prototype found `fetch` works but does not follow redirects, and Node's `fs` does not exist, so it would need a file helper over `wasi:filesystem` ([[Plugin SDK]]).
- A `slot.list` / `slot.changed` helper in `papote-plugin-sdk` (the Dashboard's backend does it itself).
- Richer slots: badges, bottom and global panes, a richer `when`, `shell.iconTheme`; the link's hover `preview`. Slot serving: `slot.call` for `offer`, `shell.widget` and `conversation.workingFolder`.
- **Manifest and settings** ([[Plugin manifest]]): core menu items **Copy link** and **Add to the conversation** for a menu place with a `link` field; the add card's conflict card for a key two plugins claim; node keys of views listed read-only in Settings › Keyboard shortcuts; an optional `settings.view` for sign-in or list editors; **Browse…** on `format: "glob"` settings; a workspace with no folder keeping its settings in its record; a note under plain-text settings that the file may be committed; one Lucide version pinned per `api`, with an alias table and a placeholder for an unknown icon name; who hosts the `$schema` URL (a placeholder today); how the add card renders unknown permissions.
- **Plugin runtime** ([[Plugin runtime]]):
  - Slots: the contribution toggles (`disabled`) and the person's choices on `one` and `chain` slots (every contribution is on today and a `one` slot takes the first by priority); conflicts between contributions found at add or update; cancelling a contributor still running at the `slot.call` deadline; the add card's line for a `live` contribution; `conflicts`, `before` and `after` read on a view slot.
  - Protocol additions not in the code: `_meta` on `tools/call` beyond `papote/workingFolder` and `papote/conversation` (built 2026-12-06): `papote/step`, with `ctx.step` in the SDK, so a refusal can say "at step 4, by <title>", `card.raise` and `card.update` (cards that change after they are shown, with `ref` and `status: "pending"`), `badge.changed`, `search.update`, `fs.events` into `rpc.handle`.
  - Reload: finding new plugin folders without a restart; a reload when the backend kind changed starts nothing ("add it again"); a file watcher on local folders; the confirmation dialog lacks the large-permission lines.
  - The settings page does not draw a plugin's start time, last use, exit code or dev-copy line.
  - A canvas view (an `OffscreenCanvas` the shell places in a slot); a second component instance for handler calls if the single lane proves too slow.
  - WASI 0.3 asynchronous exports, so the runner serves calls at once (it serves one call at a time per plugin, and a long tool call blocks the others).
- **Plugin writer agent** ([[Plugin writer agent]]): an agent for the person who wants a plugin that does not exist; it writes the folder, builds and checks it, and asks the person to add it through the add card.
  - Lent by a new optional plugin `plugin-dev` (agent `plugin-dev.writer`), not bundled; its `GUIDE.md` holds the authoring rules.
  - Its own file tools on one root, `${home}/.papote/plugins`, so the write boundary is a grant; `cargo` and `node` as large program permissions, or the core's `papote.run_trimmed`.
  - A core check tool for a plugin folder (such as `papote.check_plugin`), since a plugin cannot call the core.
  - A personal plugins folder `~/.papote/plugins/<id>/` passed as `--plugins-dir` and shown as a Local folder source; plugins that belong to a cloned repository stay inert until approved.
  - Testing its own plugin (an allowlist cannot name a plugin not yet written); re-proposing after a `permissions` change (an update path comparing a newer manifest with the grant).
  - To decide: whether the guide sends the agent to `papote-plugin-sdk`, to a component by hand or to views-only plugins; whether it also writes customisations; whether `best` is worth its cost; the consent wording for a power plugin it writes; the instruction rules (no widening of `permissions` without `papote.ask`, no secrets in files, never adding a plugin itself, never reporting a build as passed on a guess).

## 6b. Linux and macOS

- The first release is Windows only. The runner's tests and prototypes ran on Windows only; Apple notarisation if macOS ships.
- Papote's own update: macOS and Linux bundles (only the Windows NSIS installer is built).
- Screen capture for the Screenshot plugin on macOS (Screen Recording permission) and Linux Wayland (a portal).

## 7. Sandbox, second line

- A separate OS user for the programs a plugin runs, with a firewall keyed on it. Wrinkles: the workspace must be shared with it, git's "dubious ownership" check needs `safe.directory`, toolchains are downloaded again into `${data}`. The Windows AppContainer was set aside for programs: git cannot open `NUL`, cargo and rust-analyzer fail below Rust 1.89, Node children with piped stdio hang, and the fix needs administrator rights.
- The per-OS walls around the runner: AppContainer and a Job object, bubblewrap and Landlock, `sandbox-exec` ([[Plugin sandbox]]).
- `papote:watch`, a runner import to watch a granted root: events pushed into `rpc.handle` as `fs.events` (batched, capped, `ignore` globs applied by the host, at most 4 watchers per plugin), built on the `notify` crate.
- Junctions: every junction is refused, even one inside the root, so a plugin cannot work in a pnpm `node_modules` tree on Windows; whether to allow some.
- Restart an idle component after a memory spike (linear memory never shrinks), which also loses its in-memory state.
- `papote:trash`: restore does not remove the item from the OS trash; the undo life and size are constants, not the settings `trash.undoMinutes` and `trash.undoMaxMegabytes`.
- File selector on the same roots as the runner: a plugin's folder picker listing only what the recorded grant resolves to, with the runner's refusal of links ([[File selector]]).
- Threat model, left open ([[Threat model]]): a TUF timestamp and snapshot check in the desktop updater (a replayed or frozen feed is not detected); plugin signatures with the plugin catalogue; checking a component's own DNS lookups against the grant; a link-count check for hard links reaching outside a pre-open.

## 8. Remote and phone

- Remote boxes: one isolated Docker work box per user (workspaces, conversations, secrets, files), reached by the desktop app, a browser or a phone app; a gateway and idle stop. The box is the outer wall; the plugin runner runs inside it unchanged. Files are cloned or uploaded into it; schedules run while the box is on; no shared workspaces. The API is versioned for clients of different versions ([[Deployment]]).
- Authentication, accounts, secure reach, and a listen address other than `127.0.0.1`: `bind()` is hard-coded to `127.0.0.1` (`crates/papote-server/src/lib.rs`), the `Host` check requires exactly `127.0.0.1:<port>` and a release build refuses `--allow-origin`.
- Secrets in a box: the same file, its key from an environment variable or a key-management service; external managers (Vault, 1Password, cloud) as other stores; no shared secrets ([[Secrets]]).
- The phone app, Activity on the phone ([[App shell and workspace]]).
- Hosted updates ([[Updates and distribution]]): `papote-server` serving the shell's files (it has no HTTP router or static files); the hosted card in Settings › General; the "Papote server was updated" and "New frontend available" toasts (the second needs a toast with **Reload** and **Later**); a client-server handshake by range instead of equality of `api`.
- The server image: pushing to GHCR from CI, `verify-image` reading a repository over https, whether the image bundles an offline export of the 15 plugins (`/opt/papote/starter` is reserved, empty), installed plugins in a box updated by the server's own TUF client, and a signal during start-up (a migration) that still kills the process.

## 9. Smaller items

**Power plugins, found 2026-12-11** ([[Plugin SDK#The JSON editor example]], [[Core tools and cards#`papote.add_plugin_source` and `papote.reload_plugin_source`]])

- A page-runtime Dashboard panel has no `saveConfig`, so a panel such as the JSON editor example's cannot keep a setting of its own ([[Dashboard plugin]]); only a worker view has it today.
- A plugin added with no backend cannot get one without being removed and added again, since the grant records the backend kind. The workspace's power plugin is written with a minimal Node backend from the start to avoid it; a plugin from elsewhere is not helped.

**Shell** ([[App shell and workspace]], [[URL format]], [[UI component guidelines]])

- A **Usage** pane in the right toolbar; agents, runs and schedules in Activity (only the plugins' sandbox log exists; workflow runs are on the [[Workflows plugin#Runs]]).
- Phone-width top bar: Search hidden and a ☰ menu in its place; whether iOS needs an edge swipe of its own for Back; links to Papote's own pages in the top bar.
- **Workspace folder gone**: the core checking that the folder exists (on a timer, and when Papote comes to the front), a shell notice over every plugin's tab, **Locate it…** (sets the Folder setting, using the file dialog) and **Create it again**.
- Home: each card's model, cost this month, customisations and state badge; starters, Recent activity and Sort; a cost estimate and the real default model on the prompt; **＋ A new workspace** from the prompt; the conversations panel's title switcher; **＋ New workspace** in the header switcher.
- **Starters**: pick a starter (Dev first: Files, Git, Runner); the Assistant proposes its plugins in one add-plugin card.
- Searching the text of messages (`conversation.search` over an SQLite FTS index).
- A shareable Copy link in the desktop app (a `papote://` address); the per-turn cap of a conversation outside any workspace made editable.
- Notifications: a "N notifications went to the bell only" line under Do not disturb; swiping a phone toast away. Not tried in the running app: desktop notifications through Tauri's plugin, the dev loop's **Rebuild and restart** button and failed-build toast.
- Focus at boot (bug): on Windows, Papote's window takes the focus when it starts (tao's show and maximize, then WebView2's first paint). Not fixed.
- Boot screen: Retry after a give-up that comes once a start was ready; check the hand-over in the real Tauri app and under `pnpm dev`.
- Addresses not built: `/new/<starter>`; `/w/<workspace>/conversations` (read as a plugin tab today; the all-conversations view is `/conversations`); `/settings/keyboard-shortcuts`; the `palette`, `preview` and `hl` hints; cross-workspace links.
- Right-click menus: a Remove tag item and an Activity "Open the conversation" (both wait on the backend); the editor's Go to line. Not tried: the spelling suggestions of the desktop app.
- i18n: a layer in the shell (library or own, key naming, catalogue format, fallback chain, lazy loading), a locale setting, plugin catalogues and a `t` helper in the SDK, localised manifest fields, `formatCost` with a fixed `$`, the English sentences and unit words of `settingsForm.ts` and `SLOT_WORDS`.
- Component library: a `controls` prop on `ui-rail-item`; a splitter's width kept across launches; a `direction` prop on `ui-row` that keeps the nodes; moving `ui/keys/Palette.tsx` off `NOT_MIGRATED`.
- Styling: retire `keys-kept.css` and the `bp()` plugin after a pass of the keys UI to Tailwind, with a test that the `@theme` numbers equal `BREAKPOINTS`.
- Palette search: the `detail: { count }` form; the limits (results per provider, in all, typing pause, provider timeout) as settings in Settings › General › Advanced; recent files for an empty query.
- Performance budgets with numbers: a bundle limit and a cost view per plugin, smaller budgets on a phone; a view's memory cap. Incremental Markdown parsing while a message streams ([[Frontend performance principles]]).

**Conversations** ([[Conversations and agents]], [[Prepared conversations]])

- Prepared conversations: the agent's `propose_conversation` tool (specified, not in the code); a conversation prepared with `call_agent` `mode: new` shown as ✎ awaiting review in the list; reordering presets in Settings; deleting a conversation also dropping its prepared-note key; a start-up sweep of draft keys of conversations no longer listed; keeping pasted images in a saved draft and in a draft restored by undo.
- The engine setting `done` itself when nothing is left for the person; the undo window of a deletion (10 s) as a setting.
- Working folder, later parts: `status`, `remove`, `release` and `workingFolder.changed`; deleting a conversation asking the filler to remove its folder. In the shell: the "Own working folder" switch in the new-conversation form and a header chip whose popover shows the path, `details`, the `status` and **Open folder** ([[Core slot handlers]]).
- Images: where the limit settings live (size, pixels, count, the 24 hours) and a cap on a conversation's total; what becomes of images in a history that compaction summarises, and what to do past the provider's image count in one request; whether a viewer plugin can show an attachment; files other than images in the composer; Claude Code with images (MCP flags, `--max-budget-usd`, the stdin limit for `stream-json`, its own copy of each image). Not tried: Ctrl+V of a clipboard image in the desktop webview.
- Links in messages ([[Core slot handlers]]): Copy link and Add to the conversation on a chip; opening `conversation:` links from a message; places declared in the bundled plugins' tabs, so `papote.find_place` offers more than their settings (`show:` links are built, 0.1.10: [[Show links#Build order]]); Markdown in messages; Files applying the `base` of `file:` links; timeouts for the filler's `release` and `remove`.
- Learning from conversations ([[Learning from conversations]]): a field for `instructionsMaxBytes` in Settings › This workspace; a display name for `papote.teacher` in the agent chip; a warning when `.papote/instructions.md` is over the cap; a muted "Teach the agent this?" line after a correction; a token review of a conversation; moving the teacher to a plugin once one can be granted "read conversations"; personal agents as lesson targets.

**Core tools and backend** ([[Core tools and cards]], [[Token savings]], [[Backend design]])

- Core cards: `turn-failed` outcomes `retried-automatically` and `compacted`, and an expired turn that is resumed reporting an error to the call; `show_secret` of `secret:workspace/<id>`; a `logo` and a large-permission flag on the `add-plugin` card, with **See the manifest**; the command tool's `CARGO_HOME` and `RUSTUP_HOME` set outside the home are not passed; a later person message cancelling `papote.close` before the turn ends.
- Backend: cancelling a running JSON-RPC request (only a turn can be stopped); model tiers in `conversation.choices`; the person's confirmation of what `workspace.delete` does; pruning the in-memory Activity window by age after a lowered retention; a called agent's turn raising no `turn-finished` bell entry (not checked in the code).
- Token savings: a setting per workspace to turn command compaction off or exclude a command; the `_meta["papote/command"]` marker for plugin tools; a stable prompt-cache prefix; tool schemas on demand; a fresh-conversation hint; clearing old tool results from what the model is sent, replaced by a stub naming the output id; `unchanged since step <n>` for an unchanged file (Files' `force` is ignored today); tokens saved shown in usage as estimates. Not tried in the running app: the Docker image's `rtk`.
- Secrets ([[Secrets]]): a reset for a lost master password; the vault and its fallback outside Windows; a distinct error code for the runner's locked answer (it shares -32001); no plain copies of values left in memory; when a secret was set and how often it was used; "Empty the store".

**View protocol and widgets** ([[Remote rendering]], [[Widgets]])

- The `⋯` button of a `ui-list` row; keeping the top row in place when rows are inserted above it; stopping a view after 3 errors in 10 s; `api` current plus previous and conformance tests across implementations; `ui-slot` hosting every contributor of a *many* slot; a way for a view to open a folder in the system's file manager; in `ui-markdown`, a footnote section, `ring` highlights, syntax colours and `file:` links through `shell.link`.
- More widgets: charts, calendar; a view inspector; canvas accessibility.
- Diff ([[Diff widget]]): the size limit as a Files setting (2 MB is a constant) and a diff of a file over the editor's limit. Graph: `ui-graph` edge routing around boxes.
- Log widget ([[Log widget]]): context lines around filter matches; an optional `<source>.resolve` batch to confirm that a path link exists; the core's command step "Show output" drawn with `ui-log`; a custom selection layer if native selection fails a 100,000-line copy test; the frame rate of a flood not measured; an interactive `ui-terminal` as a separate widget.
- Code editor ([[Code editor widget]]): the backup of unsaved buffers written to the app's data folder and offered back at the next start; the editor's keys as `editor`-scope commands of the keymap; a keyboard path to the gutter's markers and lens buttons; the palette's match count; extension points in window mode and `windowLines` reaching the widget; a long failure message in the find bar squeezing the query field.

**File selector** ([[File selector]])

- **New folder** in the dialog (needs an `fs.mkdir` method and, in a plugin's picker, write access); Files › **Move to…** (needs a move in Files' backend).
- The dialog opening at the person's home when `value` and `start` are empty; a filter box for folders over the 2,000-entry cap.
- To decide: should a `writable` picker hide read-only roots; should glob characters in a picked name be escaped; a `path` setting outside the workspace folder (needs a grant root); remember the last folder per plugin; should the hosted deployment narrow the shell's whole-machine scope.

**Files plugin** ([[Files plugin]])

- Explorer: a filter box, Duplicate, Copy path, Copy link, a size on files over 1 MB, a breadcrumb with the folder's siblings, a status bar (language, encoding, line ending), Open with… and a viewer bar, tab items Split to the right and Reopen with….
- Search: Replace across files (preview, one Undo); find in selection; F3 / ⇧ F3; Ctrl F outside the editor; match counts on the Ctrl K Search rows; `@` symbols in quick open.
- Watching the folder with `papote:watch` instead of the 2 s look; a local history of replaced versions; offering Keep both when an Undo finds the place taken.
- Constants that should be settings: the 2 s look, the diff's 2,000-line limit, the 64 kept texts, the find slice, the window's page size, the undo copy's life and size, the backup interval of unsaved buffers.
- The huge-file strip; the person's choice and order of the save chain; `editor.formatter` and completion; a gutter marker's or lens item's `handler` and `popover`; quick fixes and inlay hints.
- A settled agent card for a proposal; images in tool results (the core drops them, so a PNG answers `binary: true`); a hover preview for `file:` links and a warning for a link whose lines moved; a link's `#anchor` into another Markdown file.
- A dialog line saying a deleted folder's unsaved buffers are lost; tabs kept across a reload of the plugin; whether Files may ask to widen its grant for a file outside the workspace.

**Git plugin** ([[Git plugin]]), in rough order

- Stage and unstage (a file, then a hunk), the commit box with a drafted message, Discard, history and branch panes, the per-person identity kept outside the workspace. Needs a per-hunk action slot on `ui-diff`; staging and commit held back while an agent works in the folder (needs turn events).
- Worktree per conversation (branch `papote/<slug>`, made before the first turn) filling `conversation.workingFolder`, and **Finish** (squash by default, or rebase, or a merge commit; a conflict is never left in the main checkout; the conversation gets a new worktree on its next turn). Needs `conversation.header` and `conversation.panel` slots and an option to carry uncommitted changes.
- `git.run` (any git command, through a confirmation card, with a per-call gate so read-only commands skip the card), with `git.commit`, `git.branch`, `git.stage`, `git.update_from_base`, `git.conflicts`, `git.finish_status`; the `git.engineer` agent; a commit route in the Git tab.
- Git over SSH. Credentials: how a raw HTTPS token becomes something git accepts (`http.extraHeader`, a `GIT_ASKPASS` program, or a runner feature); a repository's hooks never run (since 2026-12-05 every run points `core.hooksPath` at an empty folder, [[Git plugin]]).
- Conflict view (ours, theirs, result; Accept per hunk; an agent's proposal), review marks and comments, a diff card in the conversation, a branch against another.
- Blame popover and "Why is this here?", row badges in Files' tree, a file watcher and `badge.changed`, richer handler errors, a Git row in the Add Git dialog.
- Stash, pull-request review (a GitHub plugin), checkpoints. Edge cases: LFS pointers, submodules, signed commits, a workspace that is a subfolder of the repository, no commit yet.

**Wiki plugin** ([[Wiki plugin]])

- A **This page** right pane: the outline of the open page, later links out and backlinks.
- A `page` card for `create` and `update` (**Open the page**).
- Tools writing in the conversation's working folder, so a page written in a worktree shows after Finish.
- Reading page text only for `get`, `search` and a write, if `list` proves slow on a large wiki.
- In-page find (needs highlights in `ui-markdown`); folds and a sticky heading trail.
- Editor help: underline a `[[link]]` no page has, and a **Docs about this file** pane in the Files tab.
- Following a file source when Git reports a rename (needs an event no plugin has).

**Claude plugin** ([[Claude plugin]])

- **Sign-in from the plugin**: a link plus a pasted code, running `claude auth login --claudeai` under a `programs.detect` grant on `claude` and a `files.write` grant on `${home}/.claude`. Needs first: an optional or created file root under `${home}`; a large-permission mark for a file root on a folder that holds a login; the grant able to take `claude`'s path from the provider's detection; a check with the real CLI on Windows, macOS and Linux.
- **Usage endpoint**, an opt-in setting off by default: read-only grant on `${home}/.claude`, the token read per request and never kept or returned, 60 s sharing and a 429 back-off. A better end state is a core-held reference, so the component never sees the token.
- Panel and tab gaps: "Found by", the conversation name under the quota, a how-to-install link, the service card menu, a warning tint, a faster refresh during an incident, an "Open the conversations" button in the empty state, a Ctrl K command to read the status again, a Dashboard "Open <plugin>" link for a lent panel. Not seen live: meters with data, degraded, not signed in, a failed status page, the model's-week rows.
- Whether a view opens an external link, and a view event for a finished turn, to re-read the quota at once.

**Rust and TypeScript plugins** ([[Rust plugin]], [[TypeScript plugin]])

- Two Files slots: `files.editor.references` (Shift+F12, a References pane grouped by file) and `files.editor.tokens` (semantic colouring over the Lezer colouring, asked on open, after a save and live). Live unsaved buffers sent to the server; `for: [<language>]` once Files' offers have `by: language`.
- More tools: `rename` (confirmed, `hard-to-undo`), `call_hierarchy`, `expand_macro`, organize imports, a lens `▶ Run test`; for TypeScript, `status` naming the TypeScript version and project-wide diagnostics through `tsc --noEmit`.
- rust-analyzer from a path the person types (a `format: "program"` setting) or downloaded by the core (`programs.download`: a URL template per OS plus SHA-256s, confirmed on a card).
- **One server for all workspaces**: `backend.shared: true`, one runner per plugin with one pre-open per workspace and one rust-analyzer per distinct Cargo root. Needs a review of [[Plugin sandbox]] and [[Threat model]]; it saves only the base (50–150 MB) unless two workspaces open the same project.
- To decide: `cargo check` on save by default; an indexing status item; opening files outside the workspace (the standard library) read-only; Vue, Svelte and Astro as separate plugins; a warning on Deno projects. To check: a rustup proxy started through the runner end to end; starting the real `typescript-language-server.cmd` end to end on Windows (the spawn path of a `.cmd` granted to a plugin is covered by `a_batch_file_program_gets_its_arguments_as_text` in `crates/papote-plugin-runner/src/programs_spawn_tests.rs`); the store page's program list and the settings page's process line do not name tool homes.

**Browser plugin** ([[Browser plugin]])

- Page tabs in the Browser tab (at most 8, only the visible one streaming). To decide: is a page slot a number or an id, who opens and closes pages, what `page.agents` lists.
- Lending: `ui-browser` has no `url`, `chrome` or `embed` yet; does a lending view's `url` open the person's page or a separate one. The Runner's later preview needs it ([[Roadmap#2. The Runner]]).
- Delete a conversation's screenshots with it; guard WebSocket connections and service workers of an agent's page.
- Run the backend's `pnpm test` where MSVC exists; run the engine on Chrome, macOS and Linux; check `Uint8Array.fromBase64` in WebKit webviews; check whether the shell draws the images of a tool result.
- Later: Firefox through WebDriver BiDi once it has a screencast; binary frames for a remote backend.

**Docker plugin** ([[Docker plugin]])

- Wire vitest into `package.json` and `pnpm install`; draw the mockup; try it against a real engine and in a running shell.
- No idle stop while a child process lives (a long compose up or scan); show the tab only in a workspace with a Dockerfile or compose file once `when.workspaceHas` takes globs; maybe read-only `docker.containers` and `docker.logs` tools.

**Security plugin** ([[Security plugin]])

- The leak watch (a notification when the findings gain a leak) needs a way to raise a bell entry without a conversation; the tab's open-leaks badge (`badge.changed`).
- Keep the plugin running while a job's child lives (the runner may idle-stop it and the job becomes `interrupted`); a per-call confirmation for `scan` with `start` and for `run_all`.
- A scanner's settings dialog in the tab; **Investigate…** on a finding, as a prepared conversation with `security.investigator`.
- Run the scanners against the real programs (Gitleaks, Trivy and the rest were run for real once); split `backend/src/tests.rs`, `jobs.rs` and `parsers.rs`, which pass the 500-line rule, or accept; review the `pnpm-lock.yaml` change from the vitest entry.

**Mockups, Screenshot, Diagrams and Dashboard**

- Mockups ([[Mockups plugin]]): a `shell.viewer` for `.papote/mockups/**`; thumbnails in the listing's cards; embedding by reference if stale copies prove a problem.
- Screenshot ([[Screenshot plugin]]): an area drag checked in the browser; a clipboard fallback for WebKitGTK; a `"menu"` source for the `capture` view event; a setting for the 64-megapixel cap; `ui-sketch` extracted from `ui-capture` when a second use exists; drawing by keyboard; the store page's host lines; the `ERR_ABORTED` request each capture logs.
- Diagrams ([[Diagrams plugin]]): a "Copy SVG" / "Save as SVG" item in the viewer; the gestures and the maximised dialog not seen by hand; Mermaid's `sankey-beta` fails under the frame's no-eval CSP.
- Dashboard ([[Dashboard plugin]]): the add card's **Add** disabled, with a warning, in a workspace with no folder; following outside changes live with `papote:watch`; the `?add=1` hint and a `dashboard:<id>` link through `shell.link`; the settings page listing the plugins that fill its slot; core parts (Activity, Usage) as lendable panels; starting a panel only when scrolled into view; not tried: a pointer or touch drag of a panel, the Dashboard's tools through a conversation, the `changed` event between two windows, a `refused` or `timeout` config save live.

## 10. Open questions

Nobody has settled these yet.

**Agents and tools**

- **Refused permissions.** Should a turn wait after a `permission-refused` card, and may the person edit a `call_agent` that is under review? ([[Core tools and cards]])
- **Nested runs.** **Switch model** on a `turn-failed` card inside a nested `call_agent` run changes the conversation's model, not the run's. Should it? ([[Core tools and cards]])
- **Showing a secret.** No method gives the shell the value for **Show** and **Copy** on a `show_secret` card. Should there be one, and how is the outcome recorded? ([[Core tools and cards]], [[Secrets]])
- **Command tool filters.** The core picks an `rtk` filter from a fixed table, so `cargo build` or `pnpm install` show raw. Extend the table, or ask `rtk` to choose? ([[Token savings]])
- **Command tool gate.** `ask-large` asks only for shells and interpreters. Should `docker`, `ssh` and `sudo` ask too? ([[Core tools and cards]])
- **Command tool network.** A refused host on a port other than 80 and 443 is recorded as `https://host:port`, a guess for plain HTTP. ([[Core tools and cards]])
- **Settings card.** Always allow on a card changes the core's grant with no live update, so Settings › This workspace must be reloaded. Add a topic? ([[Core tools and cards]])
- **Plugin notes.** How large can the plugin notes in the agent's instructions grow with many plugins? ([[Agent protocol]])
- **Virtualizing a long conversation.** `content-visibility` is the stopgap; a windowed list must keep scroll-to-bottom, `#m_…` anchors and find-in-page ([[Frontend performance principles]]).

**Commands, menus and slots**

- **Handler submenus.** Sub-items stay on `plugin.call`, so they cannot answer a route. Should they go through the core, and should `plugin.call` stop accepting command, menu and search handlers? ([[Core slot handlers]])
- **Last path of a tab.** Should a route to a tab's root reopen the last file? ([[URL format]])
- **Same tab id.** Two plugins lending one tab id: the second is dropped without a message. Tell the person? ([[Plugin runtime]])
- **`when`.** The core passes it through and never evaluates it. ([[Plugin runtime]])
- **Backend WebSocket.** Which operations beyond `set` and `append`? ([[Backend design]])
- **Dashboard.** Should `slot.list` tell a slot's owner about every plugin the core knows, or only those that lend to its slots? ([[Dashboard plugin]])

**Plugins, sandbox and secrets**

- **Program missing.** What shape does the `program-missing` result take inside the component? ([[Plugin sandbox]])
- **Limits.** What does a call that waits on the host do, and how many are queued? ([[Plugin sandbox]])
- **Allow once for a file.** A dynamic grant takes effect when the plugin next starts. Should **Allow once** also restart the plugin, or not be offered for files? ([[Core tools and cards]])
- **Plugin services.** Naming them, and showing `keepAlive` to the person. ([[Plugin runtime]])
- **Grant records.** Should a grant record the backend kind explicitly (`none`, `wasm` with its hash, `native`) rather than `wasm` with no hash for a plugin added without a backend? ([[Plugin sandbox]])
- **Where plugins are listed.** The per-workspace list lives in SQLite; the spec's `installed.json` field is not built. Which holds? ([[Plugin runtime]])
- **Refused manifest.** An agent's proposal of a plugin whose manifest is refused answers `unknown plugin`. Should it say why? ([[Core tools and cards]])
- **Marketplace.** Should its category, source and sort be in the address? Should its pages read every workspace instead of one? ([[URL format]], [[Updates and distribution]])
- **Secrets.** A per-workspace override, rotation, OAuth refresh, deletion on workspace removal, exports and snapshots, customisation secrets, the `secret:` syntax. ([[Secrets]])
- **Plugin SDK.** The `dist` layout and the versioning of `api`; a generated `Manifest` type. ([[Plugin SDK]])
- **Plugin manifest.** General plugin-to-plugin calls beyond the slot owner's `slot.call`; the `http://host` grant meaning port 80. ([[Plugin manifest]])
- **Customisations.** How a customisation links to the conversation that changed it, how they depend on each other, and what happens when a plugin they read is updated or removed. ([[Customisation]])

**Conversations and Home**

- **Provider before the first message.** The shell does not know the default provider and model before a conversation exists, so the chip reads "Assistant · default model". ([[App shell and workspace]])
- **Moving a conversation.** Should the person move one between two workspaces, and should the Assistant offer a move? ([[Conversations and agents]])
- **Images.** Should **Send** block when the provider chosen mid-draft cannot read images? Should the new-conversation form and Home's prompt take images? ([[Conversations and agents]], [[Screenshot plugin]])
- **Files plugin.** The approval screen for `sensitive` settings from a cloned repository; where the personal keymap is stored; how Files tells the person of a command's write when no conversation is known. ([[Files plugin]], [[Code editor widget]])

**To verify**

- External links on the plugin store page, checked by unit tests only, not in the running desktop app. ([[Updates and distribution]])
- Paste in the Tauri WebView2: the shell calls `navigator.clipboard.readText`, which may need a Tauri clipboard command. ([[UI component guidelines]])
- The `rtk` layout of a real NSIS install, reasoned about and not checked. ([[Token savings]])

**Deployment** ([[Deployment]])

- Who creates, routes and stops the remote boxes, and what is in them. Can the desktop app switch between local and remote backends, or move a workspace? Who operates the host and backs it up? A phone app: native or a wrapped web app, push, and addresses for panels.

**Updates and distribution** ([[Updates and distribution]])

- Version schemes of Papote and of its data.
- The artifact server's operator, publishers, review, privacy and paid or private plugins.
- The version scope of a plugin: instance, workspace or pinned.
- How a client and a server of different API versions behave, how downgrades and offline use work, and how a running server announces maintenance.
- Should clients learn of a server release the operator has not deployed? Are auto-updaters such as Watchtower supported or discouraged?
- Where the release repository is hosted, and its domain.
- Should the update toast exist, and should **Later** persist per version?
- Installing from a folder or a zip: where the id and version come from, how a plugin also in a local folder source behaves, which checks run. Should a local folder be watched for changes?
- Which core parts update with Papote, and should the backbone update by itself?
- Should the snapshots kept before a migration also be bounded by size or age? ([[Threat model]])

**Agents, plugins and UI**

- Core tools after the MVP ([[Agent protocol]]); whether Claude Code's contract generalises to other outside agents ([[Claude Code provider]]).
- Shared breakpoints for `compact`, `regular` and `wide`, and who measures a view's slot; budget numbers for first paint, long tasks and bundle size; whether the component library becomes part of the plugin contract, which needs versioning ([[UI component guidelines]], [[Frontend performance principles]]).
