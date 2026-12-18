# Glossary

The words the wiki and the code use, as they mean in Papote. Where a page details a term, it is linked. Start with [[Overview]].

**Checked against the code on 2026-12-18.**

| Term | Meaning |
|---|---|
| **Add (a plugin)** | Making a plugin work in one workspace. Adding grants the items its manifest asks for ([[Plugin grants]]). |
| **add-plugin card** | The card of `papote.propose_plugin`: lists what a plugin asks for and offers **Add** (kind `add-plugin`, [card.rs](file:crates/papote-core/src/card.rs)). |
| **Agent** | A model working with Papote's tools, defined by an agent file. |
| **Agent file** | A Markdown file with YAML front matter (`name`, `description`, `model`, `effort`, `tools`…) that defines an agent ([mod.rs](file:crates/papote-core/src/agent_file/mod.rs)). |
| **Agent writer** | Papote's own agent `papote.agent-writer`, which writes and improves a workspace's agent files. |
| **Allow once / Always allow** | Answers on a `permission-refused` card: lend an item for the rest of one turn (never stored), or add it to Granted ([[Plugin grants]]). |
| **`api`** | The contract version a client or plugin speaks; the first WebSocket message is `hello { api }` and a different value is refused ([[Backend › Transport]]). |
| **App shell / shell** | The SolidJS frontend in `shell/`: header, tabs, panes, conversations panel, status bar. Plugins fill its slots ([[UI component guidelines]]). |
| **Always deny** | A per-workspace list of items refused with no card, above every approval level ([[Agent calls a plugin]]). |
| **Approval level** | A per-workspace rule set that answers an agent's act with Allow (no card), Ask (a card the turn waits on) or Deny. Shipped presets: Ask every, Ask for shells, Only most important (the default), Never ask ([level.rs](file:crates/papote-core/src/permission_items/level.rs)). |
| **Assistant** | The main agent of a conversation. Outside a workspace it runs on its Home file. |
| **Backend** | Two things: the **core backend** (`papote-server`, [[Backend design]]) and a **plugin backend** (the code behind a plugin's tools and handlers). Context says which. |
| **Bell** | The saved notification entries behind the top-bar button, kept after the toast is gone ([[Backend › Topics and notifications]]). |
| **Blocked** | A plugin's list of items refused at once, with no card, whatever a level says. It wins a tie with Granted ([[Plugin grants#Blocked]]). |
| **Broker** | The part of the plugin runner that serves a plugin's files, network, programs and secrets from its grant ([broker.rs](file:crates/papote-plugin-runner/src/broker.rs)). |
| **Budget** | A spend limit with a per-turn cap on steps and cost; when reached, the turn pauses on a `budget-paused` card. |
| **Built-in plugin** | A plugin that ships inside the installed app. It is an ordinary plugin and can be removed ([[Overview]]). |
| **Capability** | A grant item kind (`capability:`) for a host feature such as `terminal`, `run` or `browser`. Large, except `clipboard.write` and `capture.window` ([[Plugin grants]]). |
| **Card** | A block in a conversation that shows a result or asks the person something. The core draws `question`, `confirmation`, `notification`, `secret`, `add-plugin`, `link-mcp`, `agent-call`, `budget-paused`, `turn-failed`, `working-folder-failed`, `permission-refused` and `lessons`; plugins draw theirs with `conversation.card` ([card.rs](file:crates/papote-core/src/card.rs)). |
| **Card status** | `pending`, `answered`, `declined` or `expired`. |
| **Claude Code provider** | The `claude` command run as a provider, on the person's Claude subscription; an *outside agent*. |
| **Compaction** | The core replaces the earlier part of the model's view with a summary when the context nears its window ([compact.rs](file:crates/papote-core/src/engine/compact.rs)). |
| **Confirmation card** | The card of `papote.confirm`: a go-ahead before an act outside the workspace, hard to undo, or granting reach. |
| **Conversation** | A thread between the person and agents, with messages, cards, cost and state. It may live in a workspace or outside any. |
| **Conversation state** | `your-turn`, `working`, `needs-you`, `done` or `ended` ([conversation.rs](file:crates/papote-core/src/conversation.rs)). |
| **Core** | The core backend, or the `papote-core` crate inside it: the rules, with no IO, and traits implemented by adapter crates ([[Backend › Crates and responsibilities]]). |
| **Core tools** | Tools Papote serves itself under `papote.`: `ask`, `confirm`, `notify`, `show_secret`, `call_agent`, `guide`, `tag`, `rename`, `close`, `request_tool`, `propose_plugin` and others. |
| **Crate** | A Rust package; Papote's are in `crates/`. |
| **Dashboard** | The plugin that gives a workspace a page of panels, some lent by other plugins. |
| **Effort** | `low`, `medium`, `high` or `max`: how many tokens an agent may spend, mapped per provider ([choice.rs](file:crates/papote-core/src/choice.rs)). |
| **Engine** | The core's agent loop, a struct in `papote-core` ([[Backend › A turn and an agent run]]). |
| **Fallback** | Plain text a plugin card carries, shown when the plugin that draws its kind is gone. |
| **Grant** | What the person agreed one plugin may reach in one workspace: the Granted and Blocked lists plus the backend kind and component hash. The runner starts from it, never from the manifest on disk ([[Plugin grants]]). |
| **Granted** | A plugin's list of allowed items (`kind:target`, a value or a glob). |
| **Guide** | The `papote.guide` tool: returns a plugin's full guide on demand. |
| **Handler** | A method of a plugin's backend named by a contribution; the core calls it over JSON-RPC. |
| **Hello** | The first WebSocket message, `hello { api }` ([[Backend › Transport]]). |
| **Home** | The opening page; also the Home file, the Assistant's agent file outside a workspace. |
| **Id prefix** | Ids are `<prefix>_<26 characters>`: `c_` conversation, `m_` message, `r_` run (a turn), `k_` card ([ids.rs](file:crates/papote-core/src/ids.rs)). |
| **Item** | One entry of Granted, Blocked or Always deny: `kind:target` with a risk size ([[Plugin grants#Items]]). |
| **Lent agent** | An agent file a plugin ships. It is listed for the person and for agents to call; the plugin does not start it ([[Plugin calls an agent]]). |
| **Lent view** | A view one plugin draws inside another's, through a slot the owner offers. |
| **Lesson** | A proposed edit, found by the Teacher in past conversations, to what an agent reads at its next start; written only when the person applies it ([mod.rs](file:crates/papote-core/src/learn/mod.rs)). |
| **Manifest** | A plugin's `plugin.json`: identity, `api`, backend, contributions, offered slots, permissions and settings ([manifest.rs](file:crates/papote-core/src/plugin/manifest.rs)). |
| **MCP link** | A saved outside MCP server, reached over HTTP and defined once for the app. Its tools are served as `<link>.<tool>` behind the same approval levels as a plugin's. |
| **Model** | The LLM that answers; the most specific choice wins: conversation, agent, workspace, default. |
| **Native backend** | A plugin backend run as the person, with no sandbox. Allowed only in a power plugin ([[Plugin isolation]]). |
| **Notice** | The server notification the shell shows as a toast ([[Backend › Topics and notifications]]). |
| **Offer** | The manifest block by which a plugin declares a slot others may fill. |
| **Outside a workspace** | A conversation started from Home with no workspace: no plugins and no working folder. |
| **Outside agent** | An external tool used as a provider that runs the whole loop; Claude Code is the one. |
| **Patch** | A server notification `patch { topic, seq, ops }` with `set` and `append` operations ([[Backend › Transport]]). |
| **Plugin** | A unit that lends tabs, panes, status items, cards, tools and agents to a workspace. It declares and never draws its own window. |
| **Plugin host** | The adapter crate `papote-plugin-host` that starts plugin processes and speaks MCP to them. |
| **PluginGateway** | The core's route from the server to plugins ([gateway.rs](file:crates/papote-core/src/plugin/gateway.rs)). |
| **PluginHost** | The trait (port) in `papote-core` that the plugin host adapter implements ([host_port.rs](file:crates/papote-core/src/plugin/host_port.rs)). |
| **Port / adapter** | `papote-core` defines traits (ports); outer crates implement them (adapters), so the core does no IO. |
| **Power plugin** | A plugin with `"power": true`: it may have a native backend and change Papote's own interface. Only the person turns it on ([[Plugin isolation]]). |
| **Prepared conversation** | A new conversation started from a place in the app with a preset setup and prompt, opened with the prompt in the composer and never sent for the person. |
| **Preset (prepared)** | One entry of the **wand**: a title, place, setup and prompt template ([mod.rs](file:crates/papote-core/src/presets/mod.rs)). |
| **Program** | An executable a plugin may run: a `program:` item resolved to a path recorded at add time, run as the person ([[Plugin isolation]]). |
| **Provider** | A source of models: Anthropic, Claude Code, or the demo provider that echoes. |
| **Proxy** | The `papote-proxy` crate: the checked route for the network traffic of the programs a plugin runs. |
| **Question card** | The card of `papote.ask`; the turn waits until the person answers. |
| **Risk size** | Small, medium or large: how far an item reaches. The Risk sizes table ships with Papote and the person may edit it ([size.rs](file:crates/papote-core/src/permission_items/size.rs)). A large item always needs the person's card. |
| **Runner (plugin runner)** | `papote-plugin-runner`: one process per plugin per workspace, which embeds wasmtime and gives a WebAssembly plugin only what its grant allows ([[Plugin isolation]]). |
| **Runner plugin** | The plugin (`runner`) that runs a project's own scripts and keeps their runs and logs. Not the plugin runner. |
| **Secret** | A named value in the secret store, read only by the plugin that declared it, never by an agent ([[Secrets]]). |
| **Seq** | The sequence number of a patch; a gap means the view subscribes again. |
| **Sidecar** | `papote-server`, started by the Tauri app as a separate process ([[Desktop app (Tauri)]]). |
| **Slot** | A named place a component offers where plugins add contributions. Core slots are `shell.*` and `conversation.*`; a plugin's is `<owner id>.<name>` ([[UI guidelines › Slots]]). |
| **Slot kind** | How a slot combines contributions: `many` (all, by priority), `one` (one active), `chain` (each takes the previous output) or `menu` (an item menu). |
| **Snapshot** | A topic's whole state, sent on subscribing before patches. |
| **Status item** | A small live item in the status bar or top bar (`shell.status`). |
| **Step** | One model call; counted by the per-turn cap. |
| **Tab** | A page in the work area lent through `shell.tab`; its address is `/w/<workspace>/<id>`. |
| **Tag** | A label on a conversation, set by the `papote.tag` tool or by a plugin in its own namespace. |
| **Teacher** | The core agent `papote.teacher`, which reads past conversations the person selected and proposes lessons. |
| **Tier** | `fast`, `balanced` or `best`: an agent-file model name mapped to a model per provider ([tiers.rs](file:crates/papote-core/src/tiers.rs)). |
| **Token (API token)** | A random per-launch value that lets the shell open the WebSocket; never given to plugins ([[Backend › Local API security]]). |
| **Tool** | A function an agent may call, described in MCP. Written `<plugin>.<tool>`. |
| **Topic** | A state a view subscribes to: `workspaces`, `conversations`, `workspace/<slug>` (and its `plugins`, `activity`, `agents`), `conversation/<id>`, `secrets`, `mcpLinks` ([view.rs](file:crates/papote-core/src/view.rs), [[Backend › Topics and notifications]]). |
| **Trimmed run** | `papote.run_trimmed` and `papote.read_output`: run a command and return a compacted result, with the full output kept by id. |
| **Turn** | One round from a person's message to the end of the agent's work, made of steps; may pause on a card. Status: `running`, `waiting`, `completed`, `stopped`. |
| **turn-failed card** | The card of a failed or interrupted turn, with **Resume** and **Stop**. |
| **View** | A plugin's UI code, run in a Web Worker and drawn by the shell. |
| **Wand** | The button and right-click items that offer presets for a prepared conversation. |
| **Watchdog** | The shell pings a view and stops it when it does not reply or sends too much ([watchdog.ts](file:shell/src/plugins/watchdog.ts)). |
| **Working folder** | The folder a conversation works in, filled through the `conversation.workingFolder` slot; with no filler, the workspace folder. |
| **Workspace** | A person's plugins plus what they added to them, sharing one shell. Addressed by a slug, with an optional folder. |
| **Worktree** | A Git working copy that the Git plugin fills into the working-folder slot, in `.papote/work/<slug>` on the branch `papote/<slug>` ([[Git plugin › Worktrees]]). |
