# Glossary

The words this wiki uses, as they mean in Papote, each with a link to the page that describes it. Terms are in alphabetical order; acronyms and abbreviations have their own list at the end. Start with [[Overview]] for the big picture.

## Terms

### A
**Add (a plugin)** — Making a plugin work in one workspace. One **Add** grants everything the manifest asks for. [[Plugin runtime]]

**add-plugin card** — Card raised by `papote.propose_plugin` that lists a plugin's permissions and offers **Add**. For a catalogue plugin not installed yet (core and the card's shell part built 2026-12-04) it says the plugin is installed from its source, then added. [[Core tools and cards]]

**Advanced (section)** — Collapsed section at the end of a Settings page for rarely changed settings; hidden when empty. [[App shell and workspace]]

**Agent** — A model working with Papote's tools, defined by a Markdown file (header plus instructions). The **Assistant** is the main one; plugins and workspaces lend others. See **PAME**. [[Agent protocol]], [[Conversations and agents]]

**Agent file** — A Markdown file with YAML front matter (`name`, `description`, `model`, `effort`, `tools`, `disallowedTools`) that defines an agent. [[Agent protocol]]

**Agent writer** — Papote's own agent (`papote.agent-writer`), listed in every workspace after the Assistant, that writes and improves the workspace's agent files. [[Agent protocol#The agent writer]]

**`agent-call` card** — Card showing a nested `call_agent` run, with its result and cost. [[Core tools and cards]]

**Allow-origin (`--allow-origin`)** — Flag of `papote-server` that replaces the allowed `Origin` values so the Vite dev server can connect; accepted in debug builds only. [[Backend design]]

**`api` (manifest key)** — Integer naming the contract version a plugin was written for; an unsupported value is refused. The same number is sent in the WebSocket `hello`. [[Plugin manifest]], [[Backend design]]

**App shell** — The frontend frame Papote draws around every workspace (header, toolbars, work area, conversations panel, status bar). Plugins fill its slots. [[App shell and workspace]]

**Artifact server** — The distribution side of Papote: a TUF repository of static files for installers and plugin packages, with no server to run. [[Updates and distribution]]

**Assistant** — The main agent of a conversation. Outside a workspace it is the only agent, and runs on its Home file (`agents/home.md`). [[Overview]], [[App shell and workspace]], [[Agent protocol#The Assistant on Home]]

### B
**Backbone** — What Papote provides identically in every workspace: shell, conversations, agents, providers, notifications and slots. [[Overview]]

**Backend (core backend)** — The Rust program that holds the rules, the agent loop and storage, started by the Tauri app as a sidecar. Not to be confused with a **plugin backend**. [[Backend design]]

**Bell (notifications bell)** — Button in the top bar, before the Settings gear, that keeps notifications after the toast is gone. [[App shell and workspace]], [[Agent–user interaction]]

**Broker** — The part of the **Runner** that acts as the **WASI** host: it serves a component's files, network, programs and secrets from the plugin's recorded grant. [[Plugin sandbox]]

**Budget** — Monthly spend limit per workspace and provider, with threshold notifications. When reached the turn pauses on a `budget-paused` card. Distinct from the **per-turn cap**. [[Providers]]

**`budget-paused` card** — Core card raised when the budget or a per-turn cap is reached; **Continue once** or **Stop**. [[Core tools and cards]]

**Built in** — Label of a core part that ships as a bundled plugin inside the installed app: always present, not removable, updated with Papote. [[Updates and distribution]]

### C
**Card** — A block in a conversation that shows a tool's result or asks the person something. The core draws ten kinds and plugins draw theirs through `conversation.card`. Saved with the conversation. [[Core tools and cards]]

**Card record** — The saved form of a card, with `status` (`pending`, `answered`, `declined`, `expired`) and `outcome`. [[Core tools and cards]]

**Catalogue** — The list of plugins a source offers, with the origin badge, source and signature a plugin cannot claim itself. **The Papote catalogue** is the default source. [[Plugin anatomy]], [[Updates and distribution]]

**Chain (slot kind)** — A slot where each contribution runs on the previous output. See also **Many** and **One**. [[Plugin runtime]]

**Channel (update)** — `stable` or `beta` track of releases and plugin packages. [[Updates and distribution]]

**Claude Code provider** — The `claude` command run as Papote's provider, on the person's Claude subscription with no API key. [[Claude Code provider]]

**Compaction** — The core replaces the earlier part of the model's view with a summary when the context nears its window. Also the name for shrinking command output (see **RTK**). [[Agent protocol]], [[Token savings]]

**Component (`ui-*`)** — One of the library elements a view may send to the shell (`ui-stack`, `ui-row`, `ui-text`, `ui-button`, …). [[Remote rendering]]

**`confirm` / confirmation card** — The `papote.confirm` tool and its card: a go-ahead before a hard-to-undo, outside-workspace or reach-granting action. [[Core tools and cards]], [[Agent–user interaction]]

**Confirmation gate** — The core shows a `confirmation` card before running a command or tool that needs the person's approval, so a prompt-injected agent cannot skip it. [[Core tools and cards]]

**Contribute (`contribute`)** — The manifest map, keyed `<owner>.<name>`, by which a plugin declares what it lends to each slot. [[Plugin manifest]]

**Conversation** — A thread between the person and agents, with its messages, cards, cost and state. It may live in a workspace or outside any workspace. Stored in SQLite. [[Conversations and agents]], [[Backend design]]

**Conversation state** — `your-turn`, `working`, `needs-you`, `done` and `ended`: the five values of the backend enum, drawn with symbols so it is readable without colour. [[Conversations and agents]]

**Core** — Two meanings: the **core backend** (the Rust program), and the `papote-core` crate inside it. Context says which. [[Backend design]]

**Core tools** — The tools Papote serves itself, among them: `ask`, `confirm`, `notify`, `show_secret`, `call_agent`, `guide`, `search_plugins`, `propose_plugin`, `add_plugin_source`, `reload_plugin_source` and `restart_plugin` (workspace only), `tag`, `rename`, `close`, `create_workspace` (outside a workspace only), and, being built, `delete_workspace`. [[Agent protocol]], [[Core tools and cards]]

**Crate** — A Rust package. Papote's are in `crates/`. [[Backend design]], [[Backend class diagram]]

**Customisation** — A change to a workspace asked for in a conversation and made of plugins. [[Customisation]]

### D
**Dashboard** — The plugin that gives a workspace a page of **Dashboard panels** on a grid, including panels lent by other plugins through the `dashboard.panel` slot. [[Dashboard plugin]]

**Data folder** — The app's own folder for SQLite, settings and plugins; a debug build uses a `dev` subfolder. [[Backend design]]

**Demo plugin** — The sample plugin in `plugins/demo`, used to exercise tools, cards, status items, a tab view and the sandbox. [[Plugin SDK]]

**Dev loop** — How Papote is run while it is developed with agents inside it: it rebuilds and relaunches only after a `papote.request_restart`. The dev build runs beside the installed Papote ([[Backend design#Two flavours side by side]]). [[Backend design]], [[Core tools and cards]]

**Design tokens** — Named values for spacing, radius, type and palette shared by shell and plugins. [[Design principles]]

### E
**Effort** — Agent-file and header-chip setting (`low`, `medium`, `high`, `max`) mapped per provider. See **PAME**. [[Agent protocol]]

**Engine** — The core's agent loop: entry, exit and the tool-call loop. A struct in `papote-core`, not a trait. [[Backend design]]

### F
**Fallback** — Plain text a card carries so the shell can show something when no plugin draws its kind. [[Agent protocol]]

**Files** — The plugin with a tab holding the file tree and the editor, quick open and search, agent tools, and the slots other plugins fill to extend its editor. [[Files plugin]]

**Finish (first)** — A working-folder filler's action that wraps up work before the folder is deleted; one of three choices when a delete is refused. [[Conversations and agents]], [[Core slot handlers]]

### G
**Gateway** — Only the **PluginGateway**. The agent loop is the **Engine**, never "the Gateway". [[Backend design]], [[Backend class diagram]]

**Gear (Settings gear)** — Button at the right of the top bar that opens Settings; carries a dot when a Papote update is available. [[App shell and workspace]]

**Grant** — What a plugin was allowed when added: the version, the `permissions` block, the paths of its granted programs, the backend kind and, for a `wasm` plugin, its component's SHA-256. The runner's start configuration comes from it, never from the manifest on disk. Stored in SQLite. [[Plugin runtime]]

**Guide (`guide` tool)** — Core tool that returns a plugin's full guide on demand, so guides are not sent every turn. [[Core tools and cards]]

### H
**`host` permissions** — The `permissions.host` list of a manifest: a closed set of what a plugin's views may ask the shell or the desktop app to do. Enforced by the shell and the app, not the runner. [[Plugin manifest]], [[Screenshot plugin]]

**Handler** — A method of a plugin's backend named by a slot contribution. Called by the core as JSON-RPC over stdio. [[Plugin runtime]], [[Core slot handlers]]

**Hello (`hello`)** — First WebSocket message, `hello { api }`; the server answers with its `api`, its version and its `host` (the server machine's host name, or null). [[Backend design]]

**Held back** — Of an MCP link's tool: new, or changed in description or schema since the person approved it, so it is not offered to the model until the person reviews it (*Needs review* in Settings › MCP servers); a call to it answers with an error saying so. *Built 2026-12-08.* [[External MCP servers#The tool list]]

**Home** — Opening page: one prompt and the person's workspace cards. [[App shell and workspace]]

**Housekeeping tools** — `tag`, `rename` and `close`. [[Agent protocol]]

### I
**Icon / logo** — `icon` is a one-colour image; `logo` is a full-colour image shown where the plugin is presented. `mark` is a tangram tile drawn in the theme's colours. [[Plugin manifest]]

**Id (prefixed)** — Time-sortable id with a type prefix: `c_` conversation, `m_` message, `r_` run (a turn), `k_` card. [[URL format]], [[Backend design]]

**Interrupted** — Status of a turn cut off by a crash or restart; the core raises a `turn-failed` card with **Resume** and **Stop**. [[Agent protocol]]

### J
**Job object** — Windows mechanism that sets limits and kills child processes; the programs a plugin runs run in one, so stopping kills the tree. [[Plugin sandbox]], [[Backend design]]

### K
**`keepAlive`** — Manifest key (`backend.keepAlive`) that stops the idle stop of a plugin process. [[Plugin manifest]], [[Plugin runtime]]

### L
**Large permission** — A permission the core flags from a known list because it gives wide reach: a program such as `docker`, a shell or interpreter, `ssh`, `sudo`, or a **Native backend**. [[Plugin sandbox]], [[Plugin manifest]]

**`link-mcp` card** — Card raised by `papote.link_mcp` that proposes an MCP link: its host, how it signs in and what the agent says of its tools; nothing is linked until the person clicks **Link**. *Built 2026-12-08.* [[External MCP servers]], [[Core tools and cards]]

**Lent view** — A view another plugin draws inside its own: a slot's owner puts a `ui-slot` in its tab, and the contributor's view runs in its own worker. [[Remote rendering]], [[Dashboard plugin]]

**Lesson** — One proposed edit, found by the **teacher** in a past conversation, to what an agent reads at the start of its next run. Written only when the person presses **Apply**. [[Learning from conversations]]

**Local folder (source)** — A source kind that reads plugins in place from a folder, unsigned, with a "local" badge. [[Updates and distribution]]

**Log widget (`ui-log`)** — The widget that shows a stream of lines with ANSI colours, follows the newest line, and has find, filter, links and wrap. [[Log widget]]

### M
**Manifest (`plugin.json`)** — Strict JSON file declaring a plugin's identity, `api`, backend, contributions, offered slots, permissions and settings. Unknown keys are refused. [[Plugin manifest]]

**Many (slot kind)** — A slot where all contributions show, merged and ordered by priority. See **One**, **Chain**. [[Plugin runtime]]

**Marketplace** — Settings › Marketplace: the place to browse plugins and add them to a workspace. [[Plugin anatomy]], [[Updates and distribution]]

**MCP link (external MCP server)** — A saved definition of an MCP server run by someone else, reached by Papote over Streamable HTTP and defined once for the app, turned on per workspace. Its tools are served as `<link>.<tool>` behind the same approval levels as a plugin's, with every provider; Claude Code is never given the server. Not a `[[link]]` of the shell. *Built 2026-12-08.* [[External MCP servers]]

**MCP link notice** — A status-less `notification` card in a conversation, raised by the core when an MCP link did not answer, needs signing in again or has tools held back; it carries the link's id and offers one button (**Sign in**, **Set token…** or **Review**) chosen from the link's state. *Built 2026-12-08.* [[Core tools and cards#`notification`]], [[External MCP servers#The tool list]]

**Message status / turn status** — Message: `streaming`, `complete`, `interrupted`, `stopped`. Turn: `running`, `waiting`, `completed`, `stopped`. [[Backend design]]

**Mockup** — A proposed screen kept as a file by the Mockups plugin and drawn in Markdown. [[Mockups plugin]]

**Model** — The LLM that answers; chosen by conversation › agent › workspace › default. See **PAME**. [[Providers]]

### N
**Native backend** — A native program run as the person without a sandbox, started from `backend.run` (`backend.kind: "native"`). Allowed only in a **Power plugin**. [[Plugin sandbox]]

**Notice** — The server notification `notice` that the shell shows as a toast. [[Backend design]]

**Notification** — A toast, desktop notice and bell entry raised by the `notify` tool. [[Core tools and cards]]

### O
**Offer (`offer`)** — Manifest block by which a plugin declares a slot others may fill, with its kind, what it accepts and its context. [[Plugin manifest]]

**One (slot kind)** — A slot where one contribution is active and the person picks. See **Many**, **Chain**. [[Plugin runtime]]

**Open question** — An undecided point, collected in section 10 of the roadmap. [[Roadmap]]

**Origin badge** — Mark of where a plugin comes from (Papote, community, local), granted by the key that signed it. [[Plugin manifest]]

**Outside a workspace** — A conversation started from Home with no workspace: no plugins, no working folder; the person can move it into a workspace later. [[Backend design]]

**Outside agent** — An external tool used as a provider of a different kind: it runs the whole loop, so the Engine hands it a turn instead of a model call. Claude Code is the one. [[Agent protocol]], [[Claude Code provider]]

### P
**PAME (agent selection)** — **P**rovider, **A**gent, **M**odel, **E**ffort: the four choices that say what runs a conversation. The conversation header changes all four through one chip; the order of precedence is conversation › agent › workspace › default. [[Agent protocol]], [[Providers]]

**Panel (conversations panel)** — The part of the app shell that lists conversations or shows one. Not the **Dashboard panel**. [[App shell and workspace]]

**Panel (Dashboard panel)** — A tile on a dashboard's grid: a Note, a Todos list, or a view lent by another plugin. Not the **conversations panel**. [[Dashboard plugin]]

**Patch** — Server notification `patch { topic, seq, ops }` with ops `set` (replace) and `append` (add streamed text). [[Backend design]]

**Per-turn cap** — Two per-workspace settings, max steps per turn and max cost per turn, so a runaway loop pauses early. [[Providers]]

**Permissions** — Manifest block (`files`, `programs`, `network`, `embed`, `secrets`, `host`) granted when a plugin is added. The **Runner** enforces it for a `wasm` plugin. [[Plugin manifest]], [[Plugin sandbox]]

**`permission-refused` card** — Core card raised when a plugin's access is refused. [[Core tools and cards]]

**Plugin** — A unit that lends tabs, panes, status items, cards, agent tools and agents to a workspace. It declares and never draws its own window. [[Plugin anatomy]]

**Plugin backend** — The code behind a plugin's tools and handlers, speaking JSON-RPC over stdio with MCP for tools. One process per plugin per workspace, started on demand. [[Plugin runtime]], [[Plugin sandbox]]

**Plugin host** — The adapter (`papote-plugin-host`) that starts plugin processes, speaks MCP to them and caches their tool lists. [[Plugin runtime]]

**PluginGateway** — The core's route from the server to plugins; it holds the add and remove rules. [[Backend design]]

**PluginHost** — The trait (port) in `papote-core` that the plugin host adapter implements. [[Backend design]]

**Port / adapter** — The hexagonal design: `papote-core` defines traits (ports) and outer crates implement them (adapters), so the core does no IO. [[Backend class diagram]]

**Power plugin** — A plugin that asks for extended rights: no sandbox and any language. The manifest flag is `power`. [[Plugin sandbox]]

**Prepared conversation** — A new conversation started from a place in the app with a preset setup and a prompt template, opened with the prompt in the composer and never sent for the person. [[Prepared conversations]]

**Preset (prepared)** — One entry of the **wand**: a title, place, setup and prompt template, shipped by a plugin or written by the person. [[Prepared conversations]]

**Preview** — Outline of a customisation on the page, kept or discarded (on the [[Roadmap]]).

**Programs (`permissions.programs`)** — Executables a plugin may run, each a granted name resolved to the path recorded at add time. They run as the person in a clean environment. [[Plugin runtime]], [[Plugin sandbox]]

**Prompt injection** — Hostile instructions hidden in content an agent reads. [[Threat model]]

**Provider** — A source of models: Anthropic, Claude Code or the demo provider. See **PAME**. [[Providers]]

**Proxy (core proxy)** — HTTP and SOCKS5 proxy inside the core that checks an allowlist, logs and counts. It serves the programs a plugin runs. [[Plugin runtime]], [[Plugin sandbox]]

### Q
**`question` card** — Card of the `papote.ask` tool; the turn stops until the person answers. [[Core tools and cards]]

### R
**Runner (`papote-plugin-runner`)** — The small Papote binary, one process per plugin per workspace, that embeds wasmtime and runs a plugin's **WebAssembly component**, giving it only what the plugin's recorded grant allows. Not the **Runner plugin**. [[Plugin sandbox]]

**Runner plugin** — The Dev starter's plugin (id `runner`, **built 2026-12-06**) that runs the project's own programs from a list of **scripts** kept in `.papote/runner/runner.json`, each started only once the person has allowed it, keeps each run's log and history, and lends a Runner tab, a Dashboard panel and agent tools. Its **runs** (ids `x_<ULID>`, such as `x_01JD3X9A2K0000000000000000`) are not **Runs** (`r_`, turns of an agent) and the plugin is not the **Runner** binary above; pages that say "the Runner plugin" mean this one. [[Runner plugin]]

**Remote DOM** — Shopify's library, the model for the worker-to-shell format. Papote's contract is its own protocol. [[Remote rendering]]

**Remote rendering** — A view in a Web Worker sends a tree of library components as messages; the app shell draws it. [[Remote rendering]]

**Reserved names** — `papote`, `shell`, `conversation` cannot be plugin ids. [[Agent protocol]]

**Resume note** — For the Claude Code provider: the text at the start of a new segment's prompt that lists the tool calls of the previous segment with their results. [[Claude Code provider]]

**Run (`r_`)** — The same thing as a **Turn**: `RunId` is the id of a `Turn`. Not a run of the **Runner plugin**. [[URL format]], [[Backend design]]

### S
**Sandbox** — How a plugin's code is isolated: a **WebAssembly component** run by the **Runner**, which gives it only what was granted. The programs it runs are not inside it. [[Plugin sandbox]], [[Plugin isolation]]

**`saveConfig`** — View function of `@papote/plugin/view`: in a lent view, asks the host to save a `config` as the view's settings. [[Plugin SDK]]

**Screenshot** — The capture plugin: a camera item in the top bar, window or area capture, and the `host` permissions it needs. [[Screenshot plugin]]

**Segment (outside agent)** — One run of the `claude` process in a turn. A turn can take several. [[Claude Code provider]]

**Seq** — Sequence number on patches and on text input events, used to detect a lost patch or drop a stale answer. [[Backend design]], [[Remote rendering]]

**Server image** — The Docker image of `papote-server` that a release publishes for a hosted backend. [[Updates and distribution]]

**Settings** — Pages of the app: This workspace, Providers & models, Agents, Marketplace, Usage & budget, General, Keyboard shortcuts and others, one list on every page. [[App shell and workspace]]

**Sidecar** — The `papote-server` executable, started by the Tauri app beside it as a separate process. [[Backend design]]

**Skills / memory / todo** — Core tools for agents (on the [[Roadmap]]).

**Slot** — A named place the app shell offers (`shell.tab`, `shell.pane`, `shell.status`, `conversation.card`, and others) where a plugin's contribution is placed. Plugins can offer slots too, named `<plugin id>.<name>`. [[Plugin anatomy]], [[Plugin manifest]]

**`slot.list`** — Core request by which the owner of a **view** slot learns which plugins fill it and in what state. [[Dashboard plugin]], [[Plugin SDK]]

**Snapshot** — A topic's whole state, sent by `sub` before patches. [[Backend design]]

**Source (marketplace)** — Where plugins come from: Papote's catalogue or a local folder, among others. A saved source has one trusted key and the origin badge it grants. [[Updates and distribution]]

**Status item** — Small live item in the status bar, or in the top bar; filled by a `handler` or a `view`. Its `link` must be an in-app route. [[Plugin runtime]], [[URL format]]

**Step** — One model call; counted by the per-turn cap. [[Providers]]

**Stop** — The ■ button and `conversation.stop`: cancels the provider request, expires cards, ends the turn `stopped`. [[Backend design]]

**`sub` / `unsub` / topic** — Subscribe to or leave a **topic**, an entity path such as `workspace/<slug>` or `conversation/<id>`. [[Backend design]]

### T
**Tab** — A page in the work area lent by a plugin through `shell.tab`; address `/w/<workspace>/<tab>`. [[Plugin anatomy]], [[URL format]]

**Tag** — Label on a conversation, edited with the `tag` tool. [[Core tools and cards]]

**Teacher** — The core agent (`papote.teacher`) that reads only the past conversations the person selected and proposes **lessons**. It has no write tool of its own. [[Learning from conversations]]

**Tier** — `fast`, `balanced` or `best`, an agent-file model name mapped to a model per provider. [[Providers]]

**Token (API token)** — Random per-launch value that lets the shell open the WebSocket; never given to plugins. Not to be confused with LLM tokens. [[Backend design]]

**Token savings** — Measures that spend fewer LLM tokens: command-output compaction, trimmed runs, caps. [[Token savings]]

**Tool** — A function an agent may call, described in MCP. Written `<plugin>.<tool>` in files and `<plugin>__<tool>` on the wire. [[Agent protocol]]

**Trimmed run (`run_trimmed`, `trim_log`, `read_output`)** — Tools that run a command or read a log and return a shortened result. [[Token savings]], [[Core tools and cards]]

**Turn** — One round from a person's message to the end of the agent's work, made of steps; may pause on a card. [[Backend design]]

**`turn-failed` card** — Core card for a failed turn (reasons include `interrupted`, `rate-limit`, `context-full`). [[Core tools and cards]]

### U
**Undo** — Reverting one customisation step (on the [[Roadmap]]).

**Update key** — Papote's minisign key that signs installers; the app installs only builds signed with it. [[Updates and distribution]]

**Usage** — Cost and token counts per workspace and provider; the Usage pane in the right toolbar. [[Providers]]

### V
**View** — A plugin's UI code, run in a Web Worker and drawn by the app shell. [[Plugin runtime]]

**`view.event`** — Notification a plugin backend sends to tell its views something; the server relays it as `plugin.event`. [[Plugin runtime]]

### W
**Wand** — The button and right-click items that offer **presets** for a **prepared conversation**. [[Prepared conversations]]

**WebAssembly component / WASI** — A WebAssembly program in the component model, whose only way to the outside is the **WASI** interfaces its host chooses to give. A plugin's backend is one. [[Plugin sandbox]]

**Watchdog** — The shell pings a view and stops it when it does not reply, or when a message is too large or too frequent. [[Remote rendering]]

**Web Worker** — Browser thread with no page access where a view's code runs; one worker per view. [[Plugin runtime]]

**`when`** — A small structured object deciding whether a contribution shows. [[Plugin manifest]]

**Work box** — A user's isolated Docker container on a remote backend (on the [[Roadmap]]). [[Deployment]]

**Workflow** — A named chain of steps (`agent`, `command`, `pause`, `notify`, `http`) kept in `.papote/workflows/<id>.json`, started by hand, on a schedule or on an event, run by the core. **Designed 2026-12-08, not built.** Not a **Run** (`r_`) or a Runner run (`x_`). [[Workflows plugin]]

**Working folder** — Folder a conversation works in, filled through the `conversation.workingFolder` slot; with no filler, the workspace folder. [[Conversations and agents]], [[Core slot handlers]]

**`working-folder-failed` card** — Offers **Retry** or **Work in the workspace folder** when creation fails. [[Core tools and cards]]

**Workspace** — A person's plugins plus what they added to them, sharing one app shell. Addressed by a lowercase slug, with an optional folder. [[Overview]], [[URL format]], [[Plugin sandbox]]

**Worktree** — A Git working copy filled into the working-folder slot; owned by the Git plugin, not the core. [[Conversations and agents]], [[Git plugin]]

## Acronyms and abbreviations

| Abbreviation | Expansion | In Papote |
|---|---|---|
| **AI** | Artificial intelligence | As in AI chat. [[Overview]] |
| **ANSI** | American National Standards Institute | "ANSI colours" in the log view. [[Log widget]] |
| **API** | Application Programming Interface | The WebSocket contract, versioned by `api`; also the manifest key. [[Backend design]] |
| **ASCII** | American Standard Code for Information Interchange | Required for the host of a manifest URL. [[Plugin manifest]] |
| **CI** | Continuous integration | Bans IO crates in the core and raw process spawns. [[Backend design]] |
| **CLI** | Command-line interface | E.g. `papote-publish`. [[Updates and distribution]] |
| **CPU** | Central processing unit | A sandbox limit. [[Plugin runtime]] |
| **CSP** | Content Security Policy | The shell's policy for what a page may load. [[Threat model]] |
| **CSRF** | Cross-site request forgery | Threat against the local port. [[Threat model]] |
| **CSS** | Cascading Style Sheets | Not used by views: styling is by design props. [[Remote rendering]] |
| **DER** | Distinguished Encoding Rules | Format of the Ed25519 keys `papote-publish` reads. [[Updates and distribution]] |
| **DNS** | Domain Name System | DNS rebinding is a threat answered by the `Host` check. [[Threat model]] |
| **DOM** | Document Object Model | See **Remote DOM**. |
| **GC** | Garbage collection | Why per-worker memory cannot be measured. [[Remote rendering]] |
| **GPU** | Graphics processing unit | Remote boxes may carry Ollama/GPU. [[Roadmap]] |
| **HTML** | HyperText Markup Language | Raw HTML is never drawn by the shell. [[Threat model]] |
| **HTTP / HTTPS** | HyperText Transfer Protocol (Secure) | Provider traffic, the proxy, `https:`-only links. [[Plugin runtime]] |
| **IDE** | Integrated development environment | The Dev workspace is an AI IDE. [[Overview]] |
| **IO** | Input/output | `papote-core` does no IO. [[Backend design]] |
| **ISC / MIT / SPDX** | Licence names; Software Package Data Exchange | `license` is checked as an SPDX expression. [[Plugin manifest]] |
| **JPEG / PNG / SVG** | Image formats | Image types of a plugin's logo and screenshots. [[Plugin manifest]] |
| **JS / TS** | JavaScript / TypeScript | Plugin views and SDK are TypeScript. [[Plugin SDK]] |
| **JSON** | JavaScript Object Notation | `plugin.json` is strict JSON. [[Plugin manifest]] |
| **JSON-RPC (RPC)** | JSON Remote Procedure Call | Request/response protocol on the WebSocket and on plugin stdio. [[Backend design]], [[Plugin runtime]] |
| **KB / MB / KiB / MiB** | Kilobyte, megabyte; kibibyte, mebibyte | Size limits. [[Remote rendering]] |
| **LF / CR** | Line feed / carriage return | Why control characters are refused in links. [[URL format]] |
| **LLM** | Large language model | The model behind an agent. [[Backend design]] |
| **MCP** | Model Context Protocol | How every tool, core and plugin, is described and called. [[Agent protocol]] |
| **MSI / NSIS** | Windows Installer package / Nullsoft Scriptable Install System | Installer formats. [[Updates and distribution]] |
| **MVP** | Minimum viable product | The first version. [[MVP scope]] |
| **NTLM** | NT LAN Manager | Credential leak through UNC paths, answered by rejecting them. [[Threat model]] |
| **OS** | Operating system | The OS vault holds the secret file's key. [[Secrets]] |
| **PAME** | Provider, Agent, Model, Effort | See the term **PAME**. [[Agent protocol]] |
| **PID** | Process identifier | Dev rule: stop a process only by the PID you got or its port. [[Deployment]] |
| **RPC** | Remote Procedure Call | See **JSON-RPC**. |
| **RTK** | Not expanded in the wiki | The bundled `rtk` binary that compacts command output. [[Token savings]] |
| **SDK** | Software development kit | `@papote/plugin`. [[Plugin SDK]] |
| **SOCKS5** | Socket Secure, version 5 | Proxy protocol for non-HTTP plugin traffic. [[Plugin runtime]] |
| **SQLite** | Embedded SQL database | Holds conversations, usage, per-turn caps and plugin grants. [[Backend design]] |
| **SSE** | Server-sent events | How the Anthropic provider streams. [[Backend class diagram]] |
| **SSH** | Secure Shell | Non-HTTP traffic a `tcp://` grant covers. [[Plugin runtime]] |
| **TUF** | The Update Framework | Signed-metadata format of the artifact server. [[Updates and distribution]] |
| **UI** | User interface | The screens of the app shell and plugin views. [[Design principles]] |
| **ULID** | Universally Unique Lexicographically Sortable Identifier | Style of Papote's ids. [[URL format]] |
| **UNC** | Universal Naming Convention (`\\host\share`) | Paths starting `\\` are rejected. [[Threat model]] |
| **URL** | Uniform Resource Locator | Papote's routes. [[URL format]] |
| **UTF-8** | Unicode transformation format, 8-bit | Unit of the view message limit. [[Remote rendering]] |
| **WASI / WIT** | WebAssembly System Interface / WebAssembly Interface Types | The host interfaces a component may call, and the language that describes them. [[Plugin sandbox]] |
| **YAML** | YAML Ain't Markup Language | Format of the agent file's front matter. [[Agent protocol]] |

Letters such as PH, AG, PB, SV and LR in the wiki's diagrams are participant or node labels, not acronyms.
