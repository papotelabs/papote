# Backend design

The backend is a Rust binary started by the Tauri shell as a sidecar ([[Deployment]]). It runs from beside the app's executable and is replaced with the whole install by the updater, not from a versioned copy ([[Updates and distribution]]). It serves the shell over one WebSocket and holds the rules, the stores and the plugin host.

## Storage
| Store | Holds | In git? |
|---|---|---|
| **Files**, in the workspace folder | Workspace definition, customisations, agent `.md` files, starters, non-secret plugin settings | Can be |
| **SQLite** | Conversation history (also conversations outside any workspace), usage and costs, run state, **per-turn cap settings** ([[Providers]]: the person's own, never in workspace files), **the plugins added to each workspace and what each was granted** (table `workspace_plugins`: so a cloned repository cannot add a plugin or grant it anything), **the plugins' Activity log** (tables `activity` and `activity_numbers`, kept within each workspace's retention), **the MCP links** (migration 24, `crates/papote-store-sqlite/src/links.rs`: `mcp_links`, the link's record without its tools or any secret; `mcp_link_tools`, one row per tool; `workspace_mcp_links`, the links on in each workspace with the tools allowed to run without asking; app-wide definitions, so a cloned repository cannot add or turn on a link, [[External MCP servers]]), notifications, attachments, search indexes, caches | No |
| **Secret store** | Keys and tokens ([[Secrets]]) | No |

**A damaged row.** A row of SQLite that no longer decodes does not fail a listing (workspaces, conversations, messages, cards, turns, added plugins, notifications, Activity, deleted conversations): it is left out and the store logs it on stderr (`papote-store-sqlite: a row that no longer decodes was skipped`). A read of one record by its key, and the settings tables (levels, agent defaults, presets, key bindings), still fail, because a skipped row there would silently stand for another setting.

## Transport
One **WebSocket** carrying **JSON-RPC 2.0**: requests, field-addressed patches, streamed text ([[Frontend performance principles]]).

### Version handshake
First message `hello { api }`; the backend answers with its `api`, its server version and its `host`, the server machine's host name (see the `hello` row). On mismatch the shell reloads or updates first. A server also refuses to open data written by a newer Papote (the data version, not `api`; [[Updates and distribution]]). The shell gives `hello` 10 seconds (`HELLO_TIMEOUT_MS`, `shell/src/api/connection.ts`): a server that took the socket and never answers has the socket closed, and the shell reconnects as it does after any lost socket. Any other request may be given a `timeoutMs`; it is rejected with the client-only code `-2` when no answer comes in that time, and the request is forgotten (a late answer is ignored).

### Subscribe per view
A view subscribes to a **topic** (e.g. `conversation/<id>`) and gets a snapshot, then patches.

```mermaid
sequenceDiagram
    box rgba(100,150,240,0.15) App shell
        participant V as View
    end
    box rgba(90,190,120,0.15) Core backend
        participant B as Server
    end
    V->>B: hello { api }
    B-->>V: { api, server version }
    V->>B: sub conversation/<id>
    B-->>V: snapshot, seq 7
    B-->>V: patch seq 8 (append to a message's text)
    B-->>V: patch seq 9 (set state)
    Note over V,B: a gap in seq means a fresh snapshot is requested
    V->>B: unsub conversation/<id>
```

Ops: `set` replaces a value, `append` adds streamed text. Why per view: pushing everything sends streamed text to screens that do not show it ([[Frontend performance principles]]); `seq` makes a lost patch visible.

- **A patch that does not apply** to the server's own copy of the topic is still sent, after a skipped `seq` (the next one is `seq + 2`), so every subscriber sees a gap and subscribes again rather than keep a copy as wrong as the server's.
- **A snapshot being loaded** (a first `sub`) keeps the patches published meanwhile, at most 4096 (`MAX_BUFFERED`, `hub.rs`). Past that the load is stale: its snapshot is not kept and the `sub` loads again, at most 3 times before it answers `-32603`.

**Conventions:**
- **Topics are entity paths**: `workspace/<slug>`, `conversation/<id>`, … ids as in [[URL format]].
- **Actions are namespaced JSON-RPC methods**: `conversation.send`, `card.answer`, `settings.set`, … one namespace per entity.
- **Types are generated from the Rust types** (by the **ts-rs** crate, into `bindings/`), so the frontend never hand-writes a message shape.
- **Ops are `set` and `append`.**

### Requests run concurrently
After `hello`, each request runs in its own task (`crates/papote-server/src/connection.rs`), so a slow one never holds up the next: a `plugin.call` (up to 15 s), a `plugin.restart` (20 s) or a `sub` that loads from the store must not delay a `conversation.stop` queued behind it.
- **Replies may come in any order.** JSON-RPC ids pair them.
- **`sub` keeps its guarantee:** its reply precedes the topic's next patch (the hub orders that under its lock). `sub` and `unsub` run in order among themselves, in one task per connection, so an `unsub` never overtakes the `sub` it follows.
- **`hello` stays first:** any other method before it fails with `-32004`.
- **Limits work by backpressure, not by refusing.** A connection queues at most 1024 requests in each lane (`MAX_QUEUED`) and runs at most 1024 tasks at once (`MAX_IN_FLIGHT`). Past either, the server stops reading the socket until one finishes, so memory stays bounded and every request is still answered (a flood of requests is served once each, never answered with an error). The terminal streams' lanes are the exception: they answer `-32003` once full ([[Terminal widget]]).
- When the connection closes, the requests in flight finish before its subscriptions are removed.

### The methods
Code: `crates/papote-server/src/{connection,rpc,methods,core_methods,plugin_rpc,plugin_methods}.rs`, `crates/papote-core/src/view.rs`, `crates/papote-core/src/plugin/{gateway,event}.rs`; the TypeScript twins are in `bindings/` and `shell/src/api/rpc.ts`.

| Method | Params | Result |
|---|---|---|
| `hello` | `{ api }` | `{ api, server, host }`, `host: string \| null`: the server machine's host name from the OS (the `gethostname` crate; on Windows the computer's DNS host name), `null` if it cannot be read, never the user name or an IP. `-32004` if `api` differs, its `data` carrying the same answer. **Built 2026-12-04** (`API_VERSION` stays 1) |
| `sub` / `unsub` | `{ topic }` | `sub`: `{ topic, seq, snapshot }`; the next `patch` has `seq + 1` |
| `workspace.list` | none | `{ workspaces }` (once; to follow changes, subscribe to the topic `workspaces`) |
| `workspace.create` | `{ name, folder? }`: `name` trimmed, not empty; `folder` an absolute path to an existing folder | `{ workspace }`. The slug comes from the name ([[URL format]]): lowercase, accented Latin letters without their accent (`Café` → `cafe`, `œ` → `oe`, `ß` → `ss`), every other run of characters that are not letters or digits one `-`, cut to 64; a name that leaves nothing gets `workspace`; when taken, `-2`, `-3`, …. No plugin is added; default settings. `-32602` an empty name or a bad folder. Code: `workspace_methods.rs`, `engine/workspaces.rs`, `slug.rs` |
| `workspace.rename` | `{ workspace, name }` | `{ workspace }`. Only the display name changes; the slug, and every link, stays. `-32602` an empty name; `-32001` unknown |
| `general.get` | `{}` | `GeneralSettingsView { newWorkspacesFolder, defaultNewWorkspacesFolder, autoTitle, autoTitleModel }`: the saved folder (`null` when the default applies) and the default it falls back on; whether the auto title is on and the `AgentModel` that writes it, both as in force ([[Conversations and agents#Auto title]]) |
| `general.set` | `GeneralSetParams { newWorkspacesFolder?: string | null, autoTitle?: boolean | null, autoTitleModel?: AgentModel | null }`, a patch | the `GeneralSettingsView` after the change. A field absent is left as it is; `null` puts its default back (the home folder's `Papote`; on; the `fast` tier). A relative path, a UNC path or a file is `-32602`, as is an exact `autoTitleModel` (`{ kind: "exact", provider, model }`) no offered provider has, unless it is the one already saved; a tier (`{ kind: "tier", tier }`) always passes. A failed write is `-32603` and nothing changes. Stored in `general.json` in the server's data folder, as `experimental.json` is. Code: `crates/papote-server/src/{general,general_methods}.rs`, `crates/papote-core/src/general.rs` |
| `workspace.delete` | `{ workspace, deleteFolder? }` (`deleteFolder` boolean, default false) | `{}`. Its conversations move to no workspace, kept whole (those pending deletion too); its added plugins and their grants, the core's grant, its agents' defaults, its setting approvals and its Activity go; its notifications follow the same rule (an entry about a conversation follows it out of the workspace, a plugin's notice goes); its plugin processes stop. The Activity writer's lock is held while the workspace is deleted, so a batch being flushed cannot put its rows back. Its folder on disk is not touched unless `deleteFolder` is true and the workspace has one: then the folder, working folders and worktrees inside it included, is **moved to the system trash** (Recycle Bin on Windows), never deleted for good; a folder already gone is not an error (decided 2026-12-04, **being built**). Order: refusals checked, plugin processes stopped, folder trashed, workspace removed. `-32002` `WorkspaceDeleteRefusalData` `{ reason: "running", conversations }` while a conversation in it is `working` or `needs-you`, or `{ reason: "folder", message }` when the trash refuses (the workspace is then not deleted). With `deleteFolder`, a folder that is, or holds, another workspace's folder (a parent folder, the home folder) is refused first, before the running check and before any card: `-32002` with a message naming those workspaces and **no data**, nothing changed (compared lexically, ignoring letter case on Windows; `engine/workspaces.rs` `refuse_others_inside`, message `delete_workspace.rs` `holds_other_workspaces`); `-32003` while a change of its plugins is under way; `-32001` unknown |
| `conversation.create` | `{ workspace?, choice?: ChoicePatch }` (`workspace` optional: [[Backend design#Conversations outside a workspace]]) | `{ conversation }` |
| `conversation.choices` | `{}` | `{ agents: [{name, label}], providers: [{id, label, defaultModel, models: [{id, label, takesEffort}]}] }`; the default provider comes first |
| `conversation.choose` | `{ conversation, choice }`, `ChoicePatch` `{ agent?, provider?, model?, effort?: Effort \| null }` | `{ conversation, effortIgnored }`. A missing field keeps its value; `effort: null` returns to the provider's default; changing only the provider keeps the model if that provider offers it, else uses its default. `-32602` for an unknown agent, provider or model; `-32003` while a send is saving. Applies from the next turn |
| `settings.agents` | `{ workspace }` | `{ agents: [{name, label, default, resolved: {provider, model, effort}, defaultUnavailable}] }` |
| `settings.setAgentDefault` | `{ workspace, agent, default: AgentDefault \| null }`, `AgentDefault` `{ provider?, model?, effort?, approvalMode? }` | that agent's view. `null` or `{}` clears it; leaving `default` out is `-32602`; `model` without `provider` is `-32602` |
| `settings.generalAgentDefault` | `{ workspace }` | `{ provider?, model?, effort?, approvalMode?, unavailable }`: the workspace's general agent default, which every agent of it takes where nothing more specific sets it ([[Agent protocol#Which model runs an agent]]); `unavailable`: it names a provider or model no longer available, so new conversations skip it |
| `settings.setGeneralAgentDefault` | `{ workspace, provider?, model?, effort?, approvalMode? }` | the same view. A field left out or `null` is cleared, all of them cleared removes the default; `model` without `provider`, an unknown provider or a model it does not offer is `-32602`. Published at `["generalAgentDefault"]` on `workspace/<slug>` (the whole default, `null` when cleared), also in `WorkspaceSnapshot.generalAgentDefault`; the rows of `settings.agents` change with it, so list them again |
| `settings.levels`, `settings.level`, `settings.saveLevel`, `settings.newLevel`, `settings.resetLevel` | `{}` · `{ level, workspace? }` · `{ level: ApprovalLevel }` · `{ copy, name }` · `{ level }` | `{ levels: LevelEntry[] }` (Papote's four first, as the person has them) · `LevelView { level: LevelEntry, neverUsed }` (the level as the workspace sees it, its changes applied) · `{ level: LevelEntry }` for each of the last three. A `LevelEntry` is an `ApprovalLevel` (`id`, `name`, `description`, `rules`, `everythingElse`) with `builtIn: boolean` (one of Papote's four: edited and reset, never deleted) and `locked: LevelRule[]` (the locked rows that come before the rules, in the order a level answers from them; a locked row's `size` is absent for "any"). The shell reads both from the server and keeps no copy of them; it may send an entry back to `saveLevel`, which ignores `builtIn` and `locked`. The other level methods and the Risk sizes table are in `crates/papote-server/src/levels_methods.rs`; the rules, in [[Permissions and approval levels]] |
| `conversation.send` | `{ conversation, text, attachments?: AttachmentId[] }`: `text` may be empty with attachments; at most 8, each an unsent image of this conversation, else `-32602` ([[Conversations and agents]]) | `{ turn }` (a run id); returns once saved, progress arrives as patches. `-32002` with `data.reason: "ended"` when the conversation is ended (reopen it first); another `-32002` while a turn runs or a card waits |
| `attachment.add`, `.remove`, `.get` | `{ conversation, mime, data, name? }` (one base64 image; the type is sniffed from the bytes, `name` is not kept) · `{ attachment }` · `{ conversation, attachment }` | `{ attachment: { id, mime, width, height, size } }` · `{}` · `{ mime, data }`. `-32602` an image refused (type, over 5 MiB, over 8000 px a side, corrupt, bad base64); `-32001` `unknown-conversation` or `unknown-attachment`; `-32002` an ended conversation (`add`, with `data.reason: "ended"`) or an image already sent (`remove`). Table `attachments`; unsent images are purged at server start after 24 h. Code: `attachment_methods.rs` |
| `conversation.stop` | `{ conversation }` | `{ stopped: RunId \| null }` (`null`: nothing was running) |
| `card.answer` | `{ card, answer }` | `{ resumed: RunId \| null }` (`null`: the answer ended the turn, **Stop**). Answers: `{ kind: "permission-refused", choice: "allow-once" \| "always-allow" \| "keep-refused" \| "reload" }`, `{ kind: "confirmation", choice: "confirm" \| "decline", reason?, typed? }`, `{ kind: "notification" }`; these three always give `{ resumed: null }`, since the turn does not wait ([[Core tools and cards]]). `typed` *(built 2026-12-10)*: on a card with `typeToConfirm` (a plugin's `confirm.ask`), a **Confirm** whose `typed` is not exactly that text is `-32602` and the card stays pending; ignored otherwise ([[Core tools and cards#`confirmation`]]) |
| `settings.set` | `{ workspace, settings: { maxStepsPerTurn?, maxCostPerTurn?, activityKeepDays?, activityMaxEntries?, pluginIdleMinutes?, folder?, avatar? } }` | the workspace's settings (the folder and the avatar arrive as topic patches). Limits: `activityKeepDays` 1 to 3650, `activityMaxEntries` 1000 to 1,000,000, `pluginIdleMinutes` 0 (never) to 1440, default 10, else `-32602`; a change prunes the workspace's Activity at once. `folder` is an absolute path to an existing directory, `null` clears it, absent keeps it ([[Plugin sandbox]]). `avatar` is a `WorkspaceAvatar` (below), `null` goes back to the face derived from the slug, absent keeps it; a bad folder or avatar is `-32602` and nothing is saved |
| `plugin.call` | `{ workspace, plugin, handler, args? }` | `{ value }` ([[Plugin runtime]]) |
| `conversation.propose` | `{ workspace, plugin, agent, task, title?, workingFolder? }`, sent by the shell for a view, only on the person's press, one per press | `{ conversation }`: a new conversation with the task unsent, marked `proposedBy`; the shell opens it. `-32602` bad params or an agent the workspace lacks; `-32001` a folder outside the workspace or missing, a plugin not added, past 10 a minute. Logged in Activity. *(Built 2026-12-10, `plugin_asks_methods.rs`; rules in [[Plugin runtime#Proposed conversations and notifications]].)* |
| `plugin.notify` | `{ workspace, plugin, title, body?, action?: { label, link } }`, for a view, no press needed | `{}`: a bell entry of kind `notify` titled "<Plugin>: <title>"; `link` a Papote route or `show:` link of the plugin's own workspace; 5 a minute. `-32602` / `-32001` as `conversation.propose`. Logged in Activity. *(Built 2026-12-10.)* |
| `plugin.state.get` | `{ workspace, plugin, keys? }` (`keys` at most 200) | `{ values }`: each kept key to its JSON value; a key asked for with none is absent. *(Built 2026-12-10, `view_state_methods.rs`, `crates/papote-core/src/plugin/view_state.rs`.)* |
| `plugin.state.set` | `{ workspace, plugin, key, value }`: `key` 1 to 64 characters of `[A-Za-z0-9._-]`, `value` any JSON of at most 16 KiB written compactly, `null` removes the key | `{}`. A view's small store per plugin and workspace, in Papote's own store (table `plugin_view_state`, migration 26), never in the workspace folder; **views only** (the shell fills `workspace` and `plugin` from the view's identity; a backend has no way to it); at most 200 keys and 256 KiB per plugin and workspace; cleared when the plugin is removed from the workspace and with the workspace. `-32602` a bad key or a limit, `-32001` unknown workspace or plugin not added. *(Built 2026-12-10.)* |
| `plugin.runCommand` | `{ workspace, plugin, command, context? }` | `{ value, route? }`; the handler gets `{ workspace, command, context }` |
| `plugin.runMenuItem` | `{ workspace, plugin, item, place, context? }` | `{ value, route? }`; the handler gets `{ workspace, place, context, item }` |
| `plugin.search` | `{ workspace, plugin, provider, query, seq, limit, context?, locale? }` (`seq` a u32, `limit` 1 to 50) | `{ value }`; the handler gets `{ workspace, query, seq, limit, context, locale? }` |
| `plugin.refreshStatus` | `{ workspace, plugin, id }` | `{ value }`, also patched on the topic |
| `plugin.view` | `{ workspace, plugin, path }` | `{ path, source }`: a view module the manifest names, at most 2 MiB |
| `plugin.restart` | `{ workspace, plugin }` | `{}` |
| `plugin.reload` | `{ plugin }` (an id or a `folder:<name>` key; instance-wide) | `{ plugin, version, ungranted }`: the manifest read again and put in force in every workspace it is added to, running processes restarted from a new dev copy, then `plugin.reloaded` to every connection. `-32602` for a manifest that no longer reads or names another id (the plugin stays as it was); `-32001` unknown ([[Plugin runtime]]) |
| `plugin.grantNew` | `{ workspace, plugin, permissions }` | `{}`: grants exactly what `plugin.reload` listed as new for that workspace, once the person confirmed; `-32002` `changed`, `-32003` busy |
| `plugin.addPlan` | `{ workspace, plugin }` | `{ plan: AddPlan }` (`{ plugins: PlannedPlugin[] }`): what one **Add** would add and grant, missing requirements first, the plugin asked for last; changes nothing. Each `PlannedPlugin` carries `unusableHere` (the `files.*` roots it could not start with here, [[Plugin sandbox]]), `programFlags`, `backend` and `programChecks`; these are computed by the core and not compared when the plan comes back |
| `plugin.add` | `{ workspace, plugin, plan }`: `plan` (required) is the `AddPlan` the person confirmed | `{ added: string[] }`, requirements first |
| `plugin.remove` | `{ workspace, plugin }` | `{}`; stops its process in that workspace |
| `plugin.revoke` | `{ workspace, plugin, permissions }`: only the entries to take back, in the grant's own shape, matched exactly (a program by its whole entry, a secret by `id`, a `host` capability by value); every part of the grant is revocable; all entries are taken or none | `{ restarted }`. `-32002` `changed` (an entry is no longer in the grant), `-32003` busy, `-32001` (`unknown-workspace`, `not-added`), `-32602` (no entry named). The grant is saved and the topic republished; a running plugin loses network, programs and secrets at once through `grant.update`; a revoked file root restarts a starting or running plugin (`restarted: true`), since its folders are fixed at instantiation. An **Allow once** loan lasts until its turn ends (a nested run's own loans go when that run completes; a purge of a deleted conversation drops the loans of turns it left open); programs already started keep their proxy network until the next start. Each entry taken is one `grant` entry in Activity. Code: `plugin_life_rpc.rs`, `plugin/revoke.rs`, `plugin/gateway_grant.rs` |
| `plugin.list` | `{ workspace }` | `PluginsSnapshot`, once, without subscribing; starts nothing |
| `plugin.detectPrograms` | `{ workspace, plugin }` | `ProgramCheck[]` `{ name, requires?, path?, version?, state }`, `state` one of `found`, `missing`, `too-old`, `too-new`, `unknown-version` |
| `plugin.details` | `{ plugin, workspace? }` | the store page's details; with `workspace` it fills `programChecks` |
| `plugin.viewOpened`, `plugin.viewClosed` | `{ workspace, plugin }` | `{}`; held per connection, an open view keeps its plugin from the idle stop; released when the WebSocket closes and after in-flight requests finish. `PluginView.keepAlive` carries the manifest's `backend.keepAlive` |
| `plugin.installed` | `{}` | `{ plugins: InstalledEntry[] }`, each `{ id, active, previous, versions, shadowed }`, read again from `<app data>/plugins/installed.json` |
| `plugin.installPlan` | `{ path, mode: "copy" \| "develop" }` | `{ planId, expiresAt, plan, details, logo, origin }`: the folder or zip read into a temporary candidate and planned, nothing installed; kept 10 minutes under `planId` (at most 8 plans). `-32002` with `InstallRefusalData` (`not-found`, `not-a-package`, `bad-zip`, `no-manifest`, `unsafe-entry`, `too-large`, `too-many-entries`, `manifest`, `unreadable`, `not-built` for `develop`) |
| `plugin.install` | `{ planId }` | `{ plugin, version, kind, ungranted, warnings }`: the plan applied as shown and put in force at once, then `plugin.installedChanged` (and `plugin.reloaded` when what runs changed) to every connection. `-32002` `plan-expired`, `changed`, `problems` |
| `plugin.undoInstall` | `{ plugin }` | as `plugin.install` with `kind: null`: back to the version kept; `-32002` `not-installed`, `no-previous`, `undo-breaks` |
| `plugin.uninstall` | `{ plugin }` | `{ warnings }`: every version removed from disk, the catalogue entry dropped, `plugin.installedChanged` sent. `-32002` `in-use` `{ workspaces }` while added somewhere, `not-installed`; `-32003` while a change of some workspace's plugins is under way |
| `plugin.sources`, `plugin.sourceCheck`, `plugin.sourceUpdate`, `plugin.sourceMove`, `plugin.sourceRemove`, `plugin.sourceProbe`, `plugin.sourceAdd`, `plugin.updateSettings` | the plugin sources and the update settings | the sources in priority order (`state` is `ok`, `unreachable`, `expired`, `untrusted`, `not-configured`, `off` or `checking`), and what each change returns; every change sends `plugin.sourcesChanged`. `-32002` carries the reason (`unknown-source`, `built-in`, `name-reserved`, `bad-name`, `bad-address`, `duplicate`, `root-changed`, `not-a-repository`, `source-unreachable`, `badge-needs-confirmation`, `badge-not-allowed`). `plugin.sourceCheck` answers once the check is started, not finished. Types in `bindings/`; behaviour in [[Updates and distribution]] |
| `plugin.remoteList`, `plugin.remoteLogo`, `plugin.sourcePlan` | the remote listing, a remote plugin's logo, a plan to install from a source | `RemotePlugin[]` sorted by id; a logo or `null`; `plugin.sourcePlan` answers like `plugin.installPlan` with `origin { kind: "source", … }`, confirmed with `plugin.install { planId }`. `-32002` reasons include `source-off`, `source-untrusted`, `not-offered`, `yanked`, `package-mismatch`, `too-large` ([[Updates and distribution]]) |
| `plugin.updates` | `{}` | `{ offers: UpdateOffer[], withdrawn: WithdrawnVersion[], checkedAt }`; the shell updates through `plugin.sourcePlan { source, plugin, version }`. Notification `plugin.updatesChanged { count }` when the set of offers changes |
| `mcp.list` | none | `McpLinksSnapshot` `{ links }`: every MCP link with its status, tools, workspaces it is on in and which secrets hold a value, never a value |
| `mcp.test`, `mcp.check` | `{ draft }`; `{ link }` | `DraftTest`; `{ link }`: connects with a draft (nothing stored), or reads a saved link again |
| `mcp.add`, `mcp.update`, `mcp.remove` | `{ draft, tools, workspace? }`; `{ draft }`; `{ link }` | `{ link }`, `{ link }`, `{}`: the one `create_link` that a `link-mcp` card also uses; the secret goes in `draft.secret` |
| `mcp.enable`, `mcp.setTool` | `{ workspace, link, on }`; `{ link, tool, on?, size?, approve? }` | `{ link }`: on or off in a workspace; one tool's switch, size or approval |
| `mcp.signIn`, `mcp.cancelSignIn` | `{ link }` | `{ address }`, the address the shell opens in the browser; `{}`. The whole set: `crates/papote-server/src/mcp_methods.rs`; params, outcomes and errors in [[External MCP servers#Methods]] |
| `activity.list` | `{ workspace, plugin?, outcome?, before?, limit? }` (`outcome` `allowed` \| `refused` \| `failed`; `before` an entry `number`, for the next page; `limit` at most 1000, the default) | `{ entries: ActivityEntry[] }`, **newest first**, read from SQLite: the whole stored log, so `before` pages past the topic's window as far back as retention keeps; what is still queued is written first. `-32001` unknown workspace, `-32602` bad params |
| `activity.usage` | `{ workspace, plugin?, window: "24h" \| "7d" \| "all" }` (`plugin` a plain id, or `papote` for the core's command tool) | `{ window, plugins: PluginUsage[] }`; a `PluginUsage` has `network`, `proxy`, `programs`, `secrets`, `files`, `refusals` and `failures`, each `{ count, bytes }`, summed in SQLite with `json_extract` ([[Plugin sandbox]]) |
| `secrets.status`, `.unlock`, `.lock`, `.setPassword`, `.useVault`, `.list`, `.set`, `.clear`, `.reveal` | see [[Secrets]] | `SecretStoreStatus`, `PluginSecrets`, or for `.reveal` the value, once |
| `notifications.list`, `.markRead`, `.markAllRead` | see [[Backend design#The bell]] | |

Methods specified on the page of their feature (types in `shell/src/api/rpc.ts`):
- `conversation.output` (a saved command output, 5,000 lines a page) and `settings.coreGrant` / `settings.changeCoreGrant` (the core's grant): [[Core tools and cards]].
- `providers.list`, `providers.detect`, `providers.setDefault`: [[Providers]].
- `keys.list`, `keys.set`, `keys.reset` and `plugin.settings`, `.set`, `.reset`, `.approve`: [[Plugin manifest]].
- `link.resolve` and the notification `link.changed`: [[Core slot handlers]].
- `fs.list` and `fs.stat`: [[File selector]].
- `plugin.asset` (the Marketplace's images as base64, `plugin_methods.rs`).

**The three slot methods** (`plugin.runCommand`, `plugin.runMenuItem`, `plugin.search`; code: `papote-core` `plugin/slot_route.rs` and `plugin/gateway_slots.rs`, server `plugin_rpc.rs` and `plugin_methods.rs`) run a `shell.command`, a `shell.menu` item or a `shell.search` provider of a plugin, so the core can check the answer; `plugin.call` is unchanged. A missing `context` is sent as `{}`. Before any call: `-32001` (`unknown-workspace`, `unknown-plugin`, `not-added`, `undeclared`) and `-32005` `unavailable`; `-32602` for a command that has a `link`, a menu item that has a `command` or a `submenu`, a `limit` outside 1–50, or a malformed `locale` (a 2–8 letter language, then `-` subtags of 1–8 letters or digits, at most 35 characters). A handler's `route` answer and its rules: [[Core slot handlers]].

**`WorkspaceAvatar`** (`crates/papote-core/src/workspace_avatar.rs`), the workspace's own face, saved in the workspace's row:
- `{ kind: "figure", figure, colouring }`: `figure` one of `cat` `duck` `arrow` `fish` `heart` `swan` `house` `fox` `square`; `colouring` one of `fig` `lagoon` `sage` `iris` `honey` `papote`. `square` and `papote` may be chosen but are never derived from a slug.
- `{ kind: "custom", colouring, places }`: a figure the person arranged. `places` is exactly 7 `AvatarPlace` `{ x, y, angle, mirrored }`, in the shell's piece order L1, L2, M, S1, S2, Q, P, placed as `translate(x y) rotate(angle)` in units where the square is 8×8. `x` and `y` from -1 to 14; `angle` in degrees, a multiple of 45, above -180 and at most 180 (refused, not normalised); `mirrored` true only on the parallelogram, `places[6]`. Coordinates read back bit for bit (`serde_json`'s `float_roundtrip`).
- `{ kind: "image", mime, data }`: `mime` `image/png`, `image/jpeg` or `image/webp` (no SVG or GIF); `data` plain base64, its magic bytes matching `mime`, at most 256 KiB decoded.
- A bad avatar is `-32602` with a message naming the fault (`avatar.data is not valid base64`, `avatar image is larger than 256 KiB`, `avatar.places must hold exactly 7 places …`, `avatar.places[3].angle must be a multiple of 45`, and so on). An unknown figure, colouring, kind or mime, a place missing `mirrored` or with another field, fails reading the params.

#### Notifications from the server
None of these is a patch for a topic's `seq`: they are events, not state. Nothing is stored or replayed except the bell's entries.

| Notification | Params | Sent to |
|---|---|---|
| `patch` | `{ topic, seq, ops }`. A `seq` other than the last + 1 means a patch was lost: send `sub` again | the topic's subscribers |
| `plugin.event` | `{ workspace, plugin, name, data }`, when a plugin backend sends `view.event` ([[Plugin runtime]]); a view that starts later asks with `call`. The shell hands it to the plugin's own views ([[Remote rendering]]). Type `PluginEvent` in `plugin/event.rs`; the hub sends it without touching `seq` | connections watching that plugin's workspace |
| `turn.ended` | `{ workspace, conversation, turn, outcome }`, `outcome` `completed` \| `closed` (the agent ended the conversation) \| `stopped`: once per turn of the person's message (never a nested run), after its end is saved; a turn waiting on a card has not ended. The shell hands it to the views that watch (`onTurnEnd`, [[Remote rendering#Asks of the person, turn ends, view state]]). Type `TurnEndedParams`, `crates/papote-core/src/turn_ended.rs`. *(Built 2026-12-10.)* | connections watching `workspace/<slug>` |
| `notice` | `{ workspace, title, body?, refused?: Refusal, secretStoreLocked?: true, programMissing?: { plugin, program, reason } }`: something for the person that belongs to no conversation, shown as a toast. Sent for a plugin refused outside any turn (once per workspace, plugin, resource and target for the server's life), for a locked secret store (at most once a minute per workspace) and for a recorded program that is gone (once per workspace, plugin, program and reason). Code: `EventSink::notice` in `view.rs`, `hub.rs` | connections watching `workspace/<slug>` |
| `plugin.reloaded` | `{ plugin }`, after `plugin.reload`: the shell forgets the plugin's cached view sources and reloads its open views | every connection |
| `plugin.sourcesChanged` | `{}`, after any change of the saved sources or the update settings: the shell reads `plugin.sources` again | every connection |
| `plugin.installedChanged` | `{ plugin, change: "installed" \| "undone" \| "uninstalled", version }`, after `plugin.install`, `plugin.undoInstall` and `plugin.uninstall`: the shell reads `plugin.installed` again | every connection |
| `general.changed` | the whole `GeneralSettingsView`, after a `general.set` that changed something | every connection |
| `plugin.updatesChanged` | `{ count }` (offers + withdrawn), only when the set of offers changes | every connection |
| `plugin.autoUpdated` | `{ plugin, name, from, to, source, change, security }`, when the auto-update policy applied an update; then `plugin.reloaded` if what runs changed, then `plugin.installedChanged`, then a bell entry of kind `plugin-updated`. Undo is `plugin.undoInstall { plugin }` | every connection |
| `notification` | the bell's entry, below | every connection that said `hello` |
| `notifications.read`, `notifications.settled` | below | every connection |

#### The bell
`NotificationParams` `{ id, workspace?, conversation?, card?, kind, title, body?, action?, refused?, secretStoreLocked?, programMissing?, at, read, settled? }`. It reaches every connection that said `hello`, whatever it watches; outside any workspace `workspace` is absent. `id` is `n_<ulid>` (sorts by time). `kind` lets the shell choose per event what to do (toast, sound, desktop notice):

| `kind` | Raised when |
|---|---|
| `notify` | a `papote.notify` call: its title, body, `action` `{ label, link }` or `{ label, command }`, and `card` its `notification` card. Also a plugin's `notify` (backend) or `plugin.notify` (view) *(built 2026-12-10)*: no conversation nor card, title "<Plugin name>: <title>", `action` `{ label, link }` only, a link of the plugin's workspace ([[Plugin runtime#Proposed conversations and notifications]]) |
| `needs-you` | a turn suspended on a card that waits (a question, a confirmation, an add-plugin, `budget-paused`, `turn-failed`). `card` is that card, `body` its fallback text, at most 300 characters on one line. Start-up recovery raises none: the `interrupted` card it makes stays in its conversation |
| `turn-finished` | a turn completed on *Your turn*: `body` the start of its last answer, 300 characters on one line. Not when the person stopped it, not when the agent closed the conversation |
| `plugin-updated` | an update the auto-update policy applied; `pluginUpdated` carries `PluginAutoUpdatedParams` for Undo; no workspace |
| `notice` | every `notice` above, still sent as before; `refused`, `secretStoreLocked` and `programMissing` are carried, so the shell opens the unlock prompt or **Detect again** from the entry |

A turn's `title` is the conversation's title (`Untitled conversation` while it has none). Each entry is **saved before it is sent** (table `notifications`), unread. The newest **500** within **30 days** are kept, and a conversation purged for good takes its entries with it. A deleted workspace keeps its entries.

| Method | Params | Result |
|---|---|---|
| `notifications.list` | `{ before?: NotificationId, limit? }` (50 by default, at most 200) | `{ notifications, unread, needsYou, more }`: newest first, older than `before`; `unread` counts every unread entry, `needsYou` those of them that are `needs-you` with no `settled`; `more` says whether to ask again with the last id |
| `notifications.markRead` | `{ ids }` (an id no longer kept, or already read, is passed over) | `{ ids, unread, needsYou }`: those that became read, oldest first, and how many are left |
| `notifications.markAllRead` | `{ workspace?, conversation? }` (with both, an entry must match both; with neither, every entry; a wrong id kind is `-32602`) | as `notifications.markRead` |

A change of read state reaches **every** connection, the caller's too, as `notifications.read` `{ ids, unread, needsYou }`, so the bell is the same in every window; nothing is sent when no entry changed.

| Method | Params | Result |
|---|---|---|
| `windowConsole.report` | `{ window, entries }`: `window` 1 to 64 of `[A-Za-z0-9_-]`, made by the shell once per page load; 1 to 50 `entries` of `{ time (ms since the epoch), level: "error"｜"warn", source: "console"｜"error"｜"unhandledrejection", text, stack? }`; unknown fields and malformed batches are `-32602` | `{}` |

The server keeps what the window reports in memory only (never on disk or in the log): 200 entries per page load, 3 page loads (the least recently reported goes first), text cut to 4000 characters and stack to 8 lines and 2000 characters, and secrets redacted again server-side. The core tool `papote.window_console` (read-only, offered in release builds and outside any workspace too) shows it to an agent between the untrusted-content markers.

**A `needs-you`'s card settles.** When the card a `needs-you` entry waits on leaves `pending` (`card.answer`: answered or declined; a **Stop** of the card or the turn: expired), the entry takes `settled` `{ status: "answered" | "declined" | "expired", at, summary? }`. `summary` is the person's own words on one line, at most 300 characters (a question's answers joined with `, `, questions with `; `; a decline reason; absent for a button or a stop). It is saved, then sent to every connection as `notifications.settled` `{ ids, settled, needsYou }` (nothing is sent when no entry changed). Read state is untouched: an answered card is no longer counted in `needsYou` but its entry stays unread. `settled` is set once; only `needs-you` entries take it. It is stored in the row's JSON `body` and `needsYou` is counted with `json_extract`. Like a raise, it is a courtesy: if saving fails the answer still stands.

Code: `crates/papote-core/src/notification/` (the types, the `NotificationStore` port, the `Notifications` service that saves then sends, an in-memory fake), `engine/bell.rs` (what turns and `notify` raise; called from `drive.rs`, `tools.rs`, `answer.rs` and `stop.rs`, not from `recover.rs`), `EventSink::notification` and `notifications_read` in `view.rs`, `crates/papote-store-sqlite/src/notifications.rs`, `crates/papote-server/src/notifications.rs` (the methods, and `NoticeBell`, the refusal desk's sink that also keeps each notice), `hub.rs`. The shell's side is in [[App shell and workspace]].

#### Topics
| Topic | Snapshot | Patch paths |
|---|---|---|
| `conversations` | `{ conversations: { [id]: Conversation } }`: the header of **every** conversation, of every workspace and outside any. Home's panel, the full list and the workspace dialogs read it | `set ["conversations", id]` (the whole header, also for a move into a workspace and for the choice fields on `conversation.choose`); `null` when the conversation is deleted. Published with `conversation/<id>` and, when it has a workspace, `workspace/<slug>` |
| `workspaces` | `{ workspaces: { [slug]: WorkspaceEntry \| null } }`: every workspace. A `WorkspaceEntry` is the `Workspace` fields plus `plugins: WorkspacePlugin[]` (`{ id, name, logo? }`, in the order added; the name is the id when the plugin is no longer found; `crates/papote-core/src/workspace_entry.rs`). The summary is built for the topic only, never stored; `workspace.list` and `workspace.create` return a plain `Workspace` | `set ["workspaces", slug]` with the whole entry on `workspace.create`, `workspace.rename`, every `settings.set`, and when a plugin is added to or removed from the workspace; `null` on `workspace.delete` (a client treats `null` as absent) |
| `workspace/<slug>` | `{ workspace, conversations, agentDefaults }`, `agentDefaults` being `{ [agent]: AgentDefault \| null }` | `["workspace","settings"]`, `["workspace","folder"]`, `["workspace","avatar"]`, `["workspace","name"]` (all four on `workspace.create`, so a copy the server still holds of a deleted workspace's topic follows a new one of the same slug), `["conversations", id]` (`null` when deleted or moved out by `workspace.delete`), `set ["agentDefaults", agent]` (`null` when cleared). After `workspace.delete`, a new `sub` is `-32001` |
| `conversation/<id>` | `{ conversation, messages, cards, turns }`, keyed by id; `turns` is `{ [runId]: Turn }` | `["conversation", field]`, `["messages", id]`, `["messages", id, "blocks", i]`, `append` at `[… "blocks", i, "text"]`, `["cards", id]`, `set ["turns", id]` (the whole `Turn`, each time it is saved: on send, each step, a wait, the end) |
| `workspace/<slug>/plugins` | `{ plugins: { [key]: PluginView \| null } }` (`null`: the key left) | `["plugins", id]` (the whole view, on add or remove; `null` when the key leaves), `["plugins", id, "state"]`, `["plugins", id, "error"]`, `["plugins", id, "status", i, "value"]` |
| `secrets` (instance-wide) | `{ status, set }`: the store's `SecretStoreStatus`, and `set`, the ids of the secrets that hold a value per plugin (empty while locked; never values) | `set ["status"]` and `set ["set"]` after every change of the store ([[Secrets]]) |
| `mcpLinks` (instance-wide) | `{ links: McpLinkView[] }`: every link with its status, tools, `on` and which secrets are set | `set ["links"]` with the whole list after every change, whoever made it (the person's method, a turn's refresh, a card's **Link**, a secret set or cleared). The shell holds it only while a settings page or a sign-in needs it ([[External MCP servers#Methods]]) |
| `workspace/<slug>/activity` | `{ entries: ActivityEntry[], capacity }` (`capacity` 1000): the **live window**, the newest 1000, seeded from SQLite at start, **in slot order, not time order** (each new entry takes the next slot; once full, the oldest entry's). The shell must not compute slots from `number` | `set ["entries", slot]` with one `ActivityEntry` per patch: while the array is shorter than `capacity` the slot is its length (the `set` appends), after that it replaces the oldest entry. The shell sorts by `number`. `-32001` for an unknown workspace |

**Activity** (`crates/papote-core/src/plugin/activity_log.rs`, `crates/papote-server/src/activity_rpc.rs`). An `ActivityEntry` is `{ number, at, workspace, plugin, interface, target, outcome, bytes, reason?, access?, count }`:
- `number` counts from 1 per workspace and is never reused, across restarts too; `at` is a `Timestamp` (ms) set by the core.
- `interface` is `http`, `sockets`, `process`, `secrets`, `proxy`, `filesystem` or `grant`. A `grant` entry records a grant change: outcome `allowed` for an Always allow, `revoked` for `plugin.revoke`; `target` the entry, `reason` the grant field, `access` for a file root; one entry per entry changed, not counted in usage.
- **An MCP link's tool call** (**built 2026-12-08**, `engine/link_call.rs`) writes one entry, the link as `plugin` (owner), the tool as `target`, the outcome and the time taken in `reason`, with the interface `http` for now; a dedicated interface waits for the shell's label. A sign-in and a connection refresh write none, and arguments and results are never written ([[External MCP servers#Calls and results]]).
- `target` is a URL without its query, `host:port`, a program's name, a secret's id or a file's **host** path. `access` (`read` or `write`) only for `filesystem`. `count` is the uses the entry stands for (more than 1 for file uses the runner folded; then `target` is the granted folder).
- Two optional flags, omitted when false: `notGranted` (a grant would cure the refusal) and `inToolCall` (it happened while the runner served a `tools/call`).
- **Storage:** the core's `ActivityStore` port (`plugin/activity_store.rs`), implemented by `SqliteStore` (`crates/papote-store-sqlite/src/activity.rs`): table `activity` keyed by `(workspace, number)` with `at`, `plugin`, `outcome` and the entry's JSON `body`, indexed by time, plugin and outcome; table `activity_numbers` holds each workspace's last number, so numbering resumes after it even when every entry was pruned.
- `ActivityLog::record` never touches the disk: it numbers the entry, puts it in the in-memory window and queues it. The server's `ActivityWriter` (`activity_writer.rs`) writes the queue in one transaction every 500 ms (and before `activity.list`, and when stdin closes), then prunes the workspaces it touched; it prunes every workspace at start and hourly. A failed write stays queued; the queue holds at most 10,000 (the oldest are dropped past that, with a log line).
- **Retention** is two workspace settings, `activityKeepDays` (default 30) and `activityMaxEntries` (default 10,000), set with `settings.set` and applied at once; pruning only takes the oldest. The in-memory window is not pruned by age.
- The plugin host's sink (`ActivitySink`) and the `permission-refused` card's `RefusalDesk` feed it.

**Plugins topic details:**
- `<id>` in the paths is the plugin's id, or `folder:<name>` for a refused manifest, which can never equal an id ([[Plugin runtime]]).
- The topic lists **every plugin found**, added or not. `PluginView.added` is the `PluginGrant` `{ plugin, version, permissions, programPaths, backend, componentSha256, addedAt }` (`backend` `"wasm"` or `"native"`; `componentSha256` `null` unless added with a wasm backend; [[Plugin sandbox]]), or `null` when not added; a plugin not added has empty `tabs`, `status` and `cards` and never starts.
- `PluginView.unusableHere` (`{ root, reason: "os" | "appData" | "noFolder" | "noHome" }[]`, also on `PluginDetails`) lists the `files.*` roots the plugin would fail to start with on this machine. `PluginDetails.unusableHere` is never `noFolder`, since `plugin.details` takes no workspace; the store page takes the verdict of the workspace's `PluginView` when there is one. When a workspace gains or loses a folder, the host sets `["plugins", <id>]` again for the wasm plugins that name `${workspace}`.
- `PluginView.requiredBy` (`PluginRef[]`) lists the plugins added to this workspace whose `requires` names this one, in the order added: the list `plugin.remove` refuses with (`required-by`). On an add or a remove, each plugin the changed ones require is set again too. An added plugin no longer found is listed as `failed`, with its grant, and can be removed.
- `plugin` in the params of `plugin.add`, `addPlan` and `remove` is a plain string, not a `PluginId`, so a `folder:<name>` key and an added plugin no longer found can be named. Params are `deny_unknown_fields`.
- **`plugin.add` takes the plan the person confirmed:** missing, `null` or malformed is `-32602`. The server works the plan out again from the manifests and compares it as the `add-plugin` card does (the plugins, their order, id, name, version, description, permissions); any difference, an empty plan or another plugin's plan is `-32002` with reason `changed`, and nothing is written. The rules' refusals are checked first, then `changed`. What is granted is always the manifests', never the plan's. In the core, `PluginGateway::add(ws, plugin, shown: &AddPlan)` is the only way to add; the card's **Add** calls it with `data.shown_plan()`.
- **Errors of `plugin.add`, `addPlan` and `remove`:** `-32002` a rule refused it (`ChangeRefusalData`); `-32001` unknown workspace or plugin, or (remove) not added; `-32005` `{ reason: "unavailable" }` for a refused manifest; `-32003` another change of that workspace's plugins is under way (`add` and `remove`); `-32602` bad params ([[Plugin runtime]]).

**Typed error data** (generated in `bindings/`; `crates/papote-server/src/error_data.rs`, `ChangeRefusalData` in `crates/papote-core/src/plugin/refusal.rs`):

| Code | `data` type | Shape |
|---|---|---|
| `-32001`, every method | `NotFoundData` | `{ reason: NotFoundReason }`: `unknown-workspace`, `unknown-conversation`, `unknown-turn`, `unknown-card`, `unknown-plugin`, `not-added` (found but not added to the workspace), `undeclared` (a tool, status item, view or image the manifest does not declare) |
| `-32002` of `plugin.add`, `addPlan`, `remove` | `ChangeRefusalData` | tagged by `reason`; every variant has `plugin: PluginRef` and `plugins: string[]`. `already-added`; `requirement` adds `requires: PluginRef`, `range` (as written) and `cause: RequirementFault`; `conflict` adds `with: PluginRef`; `changed`; `required-by` adds `by: PluginRef[]`, in the order added |
| | `PluginRef` | `{ id, name? }`: `name` only when a valid manifest of it is found |
| | `RequirementFault` | `{ kind: "missing" }`, `{ kind: "wrong-version", found, wanted }` or `{ kind: "unreadable-range" }` |
| `-32002` of `workspace.delete` | `WorkspaceDeleteRefusalData` | `{ reason: "running", conversations: ConversationId[] }`, the workspace's conversations with a turn running or waiting for a card, oldest first; or `{ reason: "folder", message: string }`, the trash refused the folder (decided 2026-12-04, **being built**). The refusal of a folder that is or holds another workspace's folder is a `-32002` with a message and no data |
| `-32002` of `conversation.send`, `conversation.move`, `attachment.add` | `ConflictData` | `{ reason: ConflictReason }`; `ended` (the conversation is ended, so it takes no message, image or move until reopened). Only the conflicts the shell acts on carry a reason (`crates/papote-core/src/conflict.rs`); the shell reads it with `conflictReason()` (`shell/src/api/errorData.ts`) and not from the message |
| `-32005` | `PluginUnavailableData` | `{ reason: "unavailable" \| "timeout" \| "protocol" }` |
| `-32006` | `PluginErrorData` | `{ code, message, data? }`, as the plugin's handler answered; show `message` as text. `data` is the handler's error object, kept only if it is an object of at most 4096 bytes serialised (`MAX_PLUGIN_DATA_BYTES`), else dropped and the error still goes through. Views read it as `CallError.data` ([[Remote rendering]]) |
| `-32008` | `FeatureDisabledData` | `{ flag: "remoteMarketplace" \| "updates" }`: the method belongs to an experimental feature that is off (Settings › Experimental). With `remoteMarketplace` off, the source methods, `plugin.sourcePlan` and `plugin.remoteLogo` for a network source are refused (local folders and offline exports stay usable); `plugin.updates` answers empty; `plugin.remoteList` lists only the offline-export sources' plugins |

In `requirement`, `plugin` is the plugin with the `requires`, which may be a requirement of the one asked for rather than that one; in `conflict`, it is the plugin whose contribution declares the conflict. Without `data`: every other `-32002` not named above, `card.answer`'s among them (already answered, turn not waiting), every `-32003`, every `-32602`.

**The shell's connection status** (`shell/src/api/connection.ts`): `connecting`, `ready`, `reconnecting`, `failed`, and `stopped`. `stop()` sets `stopped` and nothing reconnects until `start()`, which resets the status to `connecting`.

### Conversations outside a workspace
For a conversation started from Home with no workspace ([[App shell and workspace]]). Code: `crates/papote-core/src/engine/home.rs`, `crates/papote-server/src/methods.rs`, `rpc.rs`.

| Part | What it is |
|---|---|
| Type | `Conversation.workspace: Option<WorkspaceSlug>` (`string \| null` in the generated TypeScript). `None` = outside any workspace |
| Schema | The `workspace` column of `conversations` is nullable (`crates/papote-store-sqlite/src/schema.rs`). A sentinel such as `''` was rejected: every reader would have to know it is not a slug |
| `conversation.create` | `{ workspace? }`: absent or `null` creates one outside any workspace; unknown slug `-32001`; bad params `-32602` |
| `conversation.move` | `{ conversation, workspace }` → `{ conversation }`. `-32001` unknown conversation or workspace; `-32002` already in a workspace, not `your-turn`, or ended (`data.reason: "ended"`: reopen it first); `-32003` busy. One commit changes only `workspace` and `updatedAt`; no working folder is made. The only way back to `null` is `workspace.delete` of its workspace, which moves every conversation of it out the same way |
| `conversation.setState` | `{ conversation, state }`, `state` being `your-turn`, `done` or `ended` → `{ conversation }`. `working` and `needs-you` are refused `-32602` (the engine's own); refused while a turn runs or a card waits; an `ended` conversation goes back to `your-turn` only (reopen), not to `done`. Publishes `conversation/<id>`, `conversations` and `workspace/<slug>` |
| `conversation.delete` | `{ conversation }` → `{ undoMs }`. Hidden at once, purged when the undo window (`undoMs`) has passed; refused while a turn runs (a conversation waiting on a card may be deleted, its turn goes with it) |
| `conversation.restore` | `{ conversation }` → `{ conversation }`. Undoes a delete within its window, published again as it was; not found when it was never deleted or is purged, conflict when the window has passed |
| Engine | Settings are the defaults (100 steps, $5). The plugin host is not asked, and a plugin tool call gets an error result. Only the nine of `core_tools_for(false)` are offered: `ask`, `confirm`, `notify`, `window_console`, `tag`, `rename`, `close`, `create_workspace` and `delete_workspace`; `WORKSPACE_ONLY_TOOLS` (`crates/papote-core/src/tools.rs`) is the set left out ([[Core tools and cards]]). The Assistant runs on its Home file, `crates/papote-core/src/agents/home.md`, as layer 4 ([[Agent protocol#The Assistant on Home]]) |

Why one `conversations` topic and not a `home` topic: the Home panel lists all conversations grouped by workspace, and so does the full list page ([[URL format]]). Cost: every header change reaches every subscriber; headers only, no messages.

### `conversation.export`
Gives the person one conversation as a JSON document to save and share. **Built 2026-12-03** (the shell's menu item is being built, [[Conversations and agents#Export]]). Code: `crates/papote-core/src/export/mod.rs` (types and the pure shaping), `export/redact.rs`, `engine/export.rs` (`Engine::export_conversation`); server `core_methods.rs` and `rpc_conversation.rs` (`ConversationExportResult`).

| Part | What it is |
|---|---|
| Params | `{ conversation: ConversationId }` |
| Result | `{ document: ConversationExport, suggestedFileName: string }` |
| Errors | `-32602` bad params; `-32001` unknown conversation |
| Effect | Read-only. A turn that is running is exported as last saved |
| `suggestedFileName` | The title lowercased, each run of characters that are not letters or digits one `-` (Unicode letters kept), at most 60 characters, then `.papote-conversation.json`. No letter or digit: `conversation.papote-conversation.json` |

#### Format v1 (`ConversationExport`)
Times are milliseconds since the Unix epoch, UTC. The format follows the stored types, so changing a stored type changes v1.

| Field | What it holds |
|---|---|
| `format`, `version` | `"papote-conversation"`, `1` |
| `papoteVersion`, `exportedAt` | The Papote that wrote it, and when |
| `conversation` | The stored `Conversation` header: `id`, workspace slug, `title`, `tags`, `state`, `agent`, `provider`, `model`, `effort`, `approvalMode`, `modelChosen`, `effortChosen`, `costMicros`, `messageCount`, `contextTokens?`, `contextWindow?`, `compactions?` (`upTo`, `by`, `summary`, `model`, `tokensBefore`, `costMicros`, `at`), `ownWorkingFolder?`, `workingFolder?` (relative), `learningFrom?`, `createdAt`, `updatedAt`. Without `outsideSession` and `nextMessage` |
| `agents` | The conversation's agent first, then each agent a nested `call_agent` ran, in order of first call |
| `turns` | `ExportedTurn[]` in start order (below) |
| `unattached?` | `{ messages, cards }` for records that belong to no turn; normally absent |

An `ExportedTurn` is the stored `Turn` flattened (`id`, `conversationId`, `status`, `steps`, `stepAllowance`, `costMicros`, `costAllowanceMicros`, `interrupted`, `startedAt`, `endedAt?`) plus:
- `parent?` `{ turn, toolCall, agent }`: set on a turn that a nested `call_agent` ran. The list stays flat and is linked by `parent`, not nested.
- `handedFrom?`: the names of the agents the turn was handed over from (`papote.call_agent` with `mode: "handoff"`), first first; absent when it never was. The agent running the turn has only the tools each of them has too ([[Core tools and cards#`papote.call_agent`]]).
- `messages`: the stored `Message` (`id`, `role` `user`/`assistant`/`tool`, `status`, `createdAt`, `turnId`, `blocks`). Blocks: `text`; `thinking` without its signature; `toolCall` (`id`, dotted tool name, `input`, `startedAt?`); `toolResult` (`toolCallId`, `content`, `isError`, `command?` `{ argv, exitCode, output }`, `failure?`, `images?`); an image is a reference only, never the bytes.
- `cards`: `ExportedCard` (`id`, `owner`, `toolCallId`, `createdAt`, `settledAt`, `kind`, `data`, `fallback`, `status`, `outcome`). An agent-call card's `data.run` is the nested turn's id.

#### Redaction
Best effort: **the person reads the file before publishing it.**

| Rule | What happens |
|---|---|
| Always removed | Provider session ids, thinking signatures, encrypted reasoning blocks, `nextMessage` |
| By key name, at any depth in tool inputs and in card `data` and `outcome` (case and `_`/`-` ignored) | Names ending in `token`, `apikey`, `password`, `secret`, `accesskey` or `privatekey`, and exactly `authorization`, `cookie`, `setcookie`, `credentials`, `passphrase`, `passwd`, `sessionid`, become `"[redacted]"`. A `secret:<plugin>/<id>` reference is kept, and so is `maxTokens` |
| `env`, `environment`, `envVars` | Names kept, values redacted |
| Key-shaped text, everywhere (text, thinking, inputs, results, argv, fallbacks, title, compaction summaries) | Redacted: the prefixes `sk-ant-`, `sk-proj-`, `sk-`, `github_pat_`, `ghp_` `gho_` `ghu_` `ghs_` `ghr_`, `glpat-`, `xoxb-` `xoxp-` `xoxa-` `xoxr-`, `AKIA`, `AIza`, `hf_`, `npm_` followed by 16 or more token characters including a digit; `Bearer ` plus 16 or more; JWT-shaped text; the rest of an `authorization:` line (`Basic …` included); the value after `token=`, `password=`, `secret=`, `api_key=` or `apikey=` (and names ending so, `access_token=`). Hex runs are kept: commit hashes and digests stay readable in a shared transcript. One redactor, `secret_text.rs`, which the window console also uses ([[Core tools and cards#`papote.window_console`]]) |
| Cut | A tool result over 10,000 characters keeps its first 8,000 and last 2,000 around `[… N characters cut by the export …]`. Inputs are not cut |
| Kept | Absolute paths and `out_<n>` output ids |

**Limit:** there is no per-turn model, since a turn does not record one.

### Topic subscriptions
In the shell (`shell/src/api/topics.ts`): while a topic's `sub` is waiting for its snapshot, the `patch` notifications that arrive for it are held in a per-topic buffer (`entry.buffer`) of at most **100**; past that the **oldest is dropped**. When the snapshot arrives, the buffered patches are applied in order. A dropped patch is harmless: it is either already in the snapshot, or it leaves a gap in the `seq` numbers, which triggers a fresh `sub`. **Views do not queue**: the view runtime drops `view-event` messages while a view is loading ([[Remote rendering]]).
- **Ids** are prefixed ULIDs: `c_` conversation, `m_` message, `r_` run (`RunId`: the id of a turn, the record `Turn`; "run" and "turn" are one thing), `k_` card ([[URL format]]).
- **Message status:** `streaming`, `complete`, `interrupted`, `stopped`. **Turn status:** `running`, `waiting`, `completed`, `stopped`. **Conversation state:** `your-turn`, `working`, `needs-you`, `done` and `ended` (`crates/papote-core/src/conversation.rs`). `ended` is set by `papote.close` when the turn completes or by the person; `done` by the person only; `conversation.setState` is in `engine/lifecycle.rs` ([[Conversations and agents]]).
- **Timing and length a view reads without its own clock.** All times are `Timestamp`, milliseconds since the Unix epoch (UTC), set by the core's clock.
  - **A turn's end:** `Turn.startedAt` (the person's message saved) and `Turn.endedAt` (absent while it runs or waits on a card; set when it completes or is stopped), from the snapshot's `turns` and the `set ["turns", id]` patches. The duration is `endedAt - startedAt`, waits on cards included.
  - **A conversation's length:** `Conversation.messageCount`, the entries `messages` of its snapshot will hold, every role and status, on every header. The store sets it from its rows on every commit that touches the conversation; the engine keeps its copy in step, so a published header may lag by the answer of a step under way until the step ends (`count_messages` in `crates/papote-store-sqlite/src/lib.rs`).
  - **When a tool call began to run:** `startedAt?` on a `toolCall` block, set once by the engine when it first runs the call, saved with its answer and published as `set ["messages", id, "blocks", i]` before the call runs (`engine/call_start.rs`); for a call an outside agent (Claude Code) runs itself, on arrival. Absent while the model still writes the call; never sent to a provider.
- **Errors:** `-32001` not found (`NotFoundData`), `-32002` conflict (state does not allow it), `-32003` busy (another action on the conversation, retry), `-32004` hello, `-32005` plugin unavailable (`PluginUnavailableData`), `-32006` the plugin's handler answered an error (`PluginErrorData`), `-32007` the file system refused a path (`FsErrorData`, [[File selector]]), `-32008` an experimental feature is off (`FeatureDisabledData`, [[Updates and distribution]]), `-32602` invalid params; JSON-RPC's own `-32700`, `-32600`, `-32601`, `-32603`. The `data` types are in the table above. Two codes are the shell's own and never come from the server: `-1` (the socket closed, or the request could not be sent, before an answer) and `-2` (no answer in the time given: `hello`'s 10 seconds or a request's `timeoutMs`).
- A turn runs in its own task: it goes on if the connection that started it closes.
- **Plugin methods go through the core:** `plugin.call`, `plugin.refreshStatus`, `plugin.view`, `plugin.restart`, `plugin.add`, `plugin.addPlan`, `plugin.remove`, `plugin.list` and the `workspace/<slug>/plugins` snapshot are served by the core's plugin gateway (`PluginGateway`, `crates/papote-core/src/plugin/gateway.rs`), not by the server calling the host directly ([[Backend design#Plugin API call]]). `App.plugins` is that gateway; it holds the same `Arc<dyn PluginHost>` the engine calls tools through.

### Stopping a turn
`conversation.stop` ends the turn. The shell shows a **■ Stop** button in the conversation header while the turn runs or waits on a card. The core:
1. cancels the provider request in flight;
2. marks the streaming assistant message `stopped` and **drops its partial text** (the message stays, with no blocks, and is never sent to the model);
3. gives a tool call that has no result an error result, "stopped by the person";
4. sets pending cards of the turn to `expired`;
5. sets the turn `stopped` and the conversation back to `your-turn`.

All of it is saved in one transaction, then published; the patches precede the response. With nothing running it answers `{ stopped: null }`, not an error. A turn waiting on a card is ended the same way.

**Stop reaches a running tool call.** The engine races a plugin tool call (`call_plugin` in `crates/papote-core/src/engine/tools.rs`) and the step's tool list against Stop with `signal::race` and drops the losing future. The port's contract is that **dropping a `call_tool` future cancels it** (documented on `PluginHost::call_tool`); the host's client then sends the plugin MCP's `notifications/cancelled` `{ requestId, reason: "stopped by the person" }`. That is best effort: the plugin may ignore it, and **the process is not killed** ([[Plugin runtime]]). The call's result is recorded as `stopped by the person` (the `STOPPED` text in `history.rs`) and the turn ends as `end_stopped` does.

## Local API security
Loopback is no protection: any program on the machine can reach it.
- **Per-launch random token**, given to the shell through Tauri, never in a URL.
- **Required at WebSocket open**, in `Sec-WebSocket-Protocol`; wrong or missing: **401**.
- **`Host` = `127.0.0.1:<port>` and `Origin` = the Tauri origin**, else **403** and a log line. A dev-server origin is allowed by `--allow-origin` in debug builds only.
- How it is launched: [[Backend design#Starting the sidecar]].
- **Plugins never get the token.** A plugin has no route to the API but the stdio channel the core opened. The runner holds no token either; a plugin's component reaches the network only through the runner's checked host, and the programs it runs reach the core proxy only with a per-start credential, never the API ([[Plugin runtime]], [[Plugin sandbox]]).
- Threats and mitigations in one page: [[Threat model]].

## Starting the sidecar
Code: `crates/papote-app/src/`, `crates/papote-server/src/{config,main,auth,boot_out}.rs`, `crates/papote-core/src/boot.rs`. What the person sees while this runs: [[Boot screen]].

```mermaid
sequenceDiagram
    box rgba(100,150,240,0.15) App shell
        participant S as Shell
    end
    box rgba(90,190,120,0.15) Tauri app and sidecar
        participant A as papote-app
        participant B as papote-server
    end
    A->>B: start (args, no token), token on stdin, one line
    B-->>A: stdout start-up lines (boot, step, progress, log, waiting)
    B-->>A: stdout {"event":"ready","port":N,"api":1}
    S->>A: window.__PAPOTE_LAUNCH__()
    A-->>S: { port, token }
    S->>B: ws://127.0.0.1:N, subprotocols papote.v1 + token.<hex>
    B-->>S: accepted, subprotocol papote.v1 only
    Note over A,B: sidecar dies: new token, new port, S asks again on reconnect
```

- **One app per flavour per user session:** the desktop app is single-instance (`tauri-plugin-single-instance`) within its flavour, the installed release or a development build ([[Backend design#Two flavours side by side]]). A second launch of the same flavour exits at once and brings that flavour's main window forward, so the server's data-folder lock (`<data>/papote.lock`) is never the error a desktop user sees. The hold is released when the process exits, so the updater's installer can start the new Papote.
- **Token:** 32 bytes from the OS random generator, as **64 lowercase hex characters**, new at every start of the sidecar. Written to the sidecar's **stdin** (never an argument, a file or a log). The server accepts 32 to 128 hex characters.
- **Start-up lines:** before the ready line the server prints JSON lines on stdout, one object each with an `event` tag: `boot` (first, with the `api`), `step` (`server`, `plugins`, `workspace`), `progress` (`done` of `total`), `log`, `waiting` and, when it cannot start, `failed` with a `kind` and a `reason`. The strict reader is in `papote-core/src/boot.rs` (a line up to 4096 bytes, at most 4096 lines, a text up to 400 characters; anything else is `bad-output`); the writer is `papote-server/src/boot_out.rs`; plugin progress comes from `Catalog::load_reporting` in `papote-plugin-host`. The server **binds its port first**, so a port in use fails at once. Logs stay on stderr.
- **Ready line:** the last line, `{"event":"ready","port":N,"api":1}`. The app waits at most **90 s** (`READY_TIMEOUT` in `sidecar.rs`) and refuses a different `api` (on the `boot` line or the ready line). Port 0 by default (the OS chooses).
- **Failures:** each has a kind. `port-in-use`, `data-folder`, `database`, `missing-server`, `api-mismatch` and `bad-output` are permanent: the app gives up at once and waits for **Retry**. `could-not-start`, `timed-out`, `crashed` and `other` go through the restart policy below. All kinds, reasons and the screen: [[Boot screen]].
- **Status and logs:** the app keeps a `BootStatus` (`boot_status.rs`), sends it to the shell as the `boot-status` event and answers the commands `boot_status`, `boot_retry` and `boot_open_logs` (`boot_commands.rs`, main window only). Its log file is `papote.log` in the app's log folder (`%LOCALAPPDATA%\app.papote\logs\`, `logs\dev\` in a debug build), rotated to `papote.old.log` at 4 MiB (when the old file cannot be replaced, the big file is appended to and its first new line says why), at most 16 MiB per session; it holds the app's lines and the server's stderr (`log_file.rs`).
- **WebSocket:** subprotocols `papote.v1` and `token.<hex>`; the server **answers `papote.v1` only**, so the token is not echoed. `Host` must be `127.0.0.1:<port>` and `Origin` one of `http://tauri.localhost`, `tauri://localhost`, else **403**; a missing or wrong token is **401**.
- **`--allow-origin <origin>`** replaces those origins (the Vite dev server needs it). It is **accepted by debug builds only**; a release build refuses to start with it. The app passes it only in a debug build running the dev server.
- **Stop:** the app starts the sidecar with `--exit-on-stdin-close`: it exits when its stdin closes. That exit, and SIGTERM, SIGINT, Ctrl-C, Ctrl-Break and console close, go through one graceful stop: new connections are refused, new actions get `-32002` "Papote is stopping", running turns are interrupted and end as after a crash (resumable), plugin processes are stopped, all within 8 s ([[Updates and distribution]]). The app closes stdin on exit and gives the server 9 s (its 8 s stop plus 1 s) before it kills the tree; the exit waits up to 10 s for that (`STOP_GRACE` and `STOP_WAIT` in `supervisor.rs`); on Windows the process runs in a **Job object, kill-on-close**, so it dies even if the app crashes (`papote-process`).
- **Restart:** if the sidecar stops, the app starts it again with a new token and port, after 250 ms, 500 ms, 1 s, 2 s, 4 s. A run of 60 s forgives earlier failures; after **5 restarts in a row** it gives up and the boot screen shows the reason with **Retry** (which resets the policy) and **Open logs**. Once a start has reached ready the boot screen is gone, and a later give-up shows a native dialog instead (`gave_up` in `main.rs`).
- **`window.__PAPOTE_LAUNCH__()`:** defined by an initialization script in the main window only; answers `{ port, token }` (waits up to 15 s while the sidecar starts, `LAUNCH_WAIT`). The shell calls it **on every connect and reconnect**, and starts its client only once the boot phase is ready.
- **Data folder:** app identifier `app.papote`; a debug build keeps its data in a `dev` subfolder of the app data folder, so the two flavours never share a data folder or its lock.
- **Provider:** the key is read from the `ANTHROPIC_API_KEY` environment variable until the secret store has one ([[Secrets]]). `--provider demo` (or `PAPOTE_PROVIDER=demo`) runs a local stand-in with no key; with no key set the app picks the demo. `--provider claude-code` and `--claude-path <path>` select Claude Code, and a signed-in `claude` is picked before the demo ([[Claude Code provider]]).
- **Dev loop:** [[Backend design#The dev loop]].

## Two flavours side by side
**Decision 2026-12-06:** Papote is developed from Papote, so the installed Papote (release) and a development build (started from source, a debug build) run at the same time. Each flavour stays single-instance on its own; the two do not block each other.

| Resource | Rule | State |
|---|---|---|
| Single-instance | Per flavour: the dev build names its mutex and window after its own identifier, so a second launch of the installed Papote does not bring the dev window forward, and the reverse | Built (`crates/papote-app/src/flavour.rs`) |
| Data folder and lock | The release uses `<app data>/app.papote`, the dev build its `dev` subfolder: two folders, two `papote.lock` | Built (already so before this decision) |
| Logs | `%LOCALAPPDATA%\app.papote\logs\`, `logs\dev\` for the dev build | Built |
| WebView2 data | The dev build runs under the identifier `app.papote.dev`, so its WebView2 user-data folder (`%LOCALAPPDATA%\app.papote.dev`) is its own and the two webviews share no browser process or storage | Built (`flavour.rs`) |
| Ports | Each server binds its own port (port 0, the OS chooses); the dev shell's Vite server has its own port (`PAPOTE_VITE_PORT`) | Not re-verified for this decision |
| Global shortcuts | The release registers the system-wide keys; a dev build takes none: its `global_key_set` answers `taken`, as for a key another program holds, so the command works only while Papote is in front | Built 2026-12-08 (`Flavour::takes_system_keys`, `global_keys.rs`) |
| Anything that cannot be shared | The dev copy gives it up gracefully (no error, the release keeps it) | Rule only |

**How the dev build is told apart.**
- Window title **"Papote (dev)"** (the installed one stays "Papote"), shown by Alt-Tab and the taskbar tooltip. **Built.**
- Its own AppUserModelID (`app.papote.dev`), so the taskbar gives it a button of its own instead of grouping it under the installed Papote's, and its desktop notifications name the dev app. **Built**, on Windows.
- A distinct dev icon and an in-window dev marker, both **chosen 2026-12-06** from the mockup `dev-build-marker` and **being built, not built yet**:
  - **Icon** ([[mockup:dev-build-marker#icons]]): variant B, "Corner badge". It is the installed icon unchanged, plus a dark disc in the lower-right corner holding a yellow prompt chevron, ringed in cream. It is drawn as its own file, `crates/papote-app/icons/icon-dev.ico`, at each size, and is the taskbar and window icon of the dev build.
  - **In-window marker** ([[mockup:dev-build-marker#window]]): "Pill", a yellow "DEV" pill after the logo in the top bar ([[App shell and workspace#The top bar and its header tabs]]). Its tooltip says this is a development build and where it comes from. Release builds show nothing. The shell reads the flavour with the `app_flavour` command (`release` or `dev`).

## The dev loop
**Why.** Papote is developed with agents running inside Papote. A file watcher that relaunches the app on every Rust edit would let an agent's half-done change kill the app it works in, and a failed build would leave Papote unable to start. So there is no watcher: a restart happens only when an agent asks for it after a finished change, and a failed build never leaves the person without Papote. Code: `crates/papote-app/src/dev_loop.rs`.

**The dev loop has two configurations.**

| Configuration | Runs | Use |
|---|---|---|
| `papote-app` (default) | `tauri dev --no-watch` | always, including while agents work inside Papote |
| `papote-app-watch` | the watcher on | hand editing only, **never while agents work inside Papote** |

**The script** `shell/scripts/papote-app-dev.mjs` runs `tauri dev --no-watch` with `PAPOTE_DEV_LOOP_REQUEST=<repo>/../papote-target/papote-dev-loop/restart-request`.

```mermaid
flowchart TD
    A[tauri dev --no-watch] --> B{Papote exited:<br/>request file there?}
    B -- no --> Z[the person closed Papote:<br/>the script ends]
    B -- yes --> C[delete the file;<br/>pnpm build:plugins;<br/>cargo build -p papote-server<br/>-p papote-plugin-runner -p papote-app]
    C -- ok --> A
    C -- fails --> D[save output to<br/>../papote-target/papote-dev-loop/build-failed.log]
    D --> E[relaunch the last binaries that built:<br/>Vite + ../papote-target/debug/papote-app.exe,<br/>PAPOTE_DEV_LOOP_BUILD_FAILED=the log]
    E --> B
```

The script stops its children by PID, never by name, so that it never ends another Node process. The dev build runs beside the installed Papote ([[Backend design#Two flavours side by side]]): relaunching it never touches the installed one, and the installed Papote does not have to be closed to start it.

**papote-app, debug builds only**, reads both variables (a release build ignores them). Each must be a non-empty absolute path, or counts as unset. The loop is **active** when `PAPOTE_DEV_LOOP_REQUEST` is set; `PAPOTE_DEV_LOOP_BUILD_FAILED` is kept only while it is.
- A Tauri command `dev_restart` (no arguments; main window only) writes the request file (its content is the time in ms), then exits the app with code 0. The app's exit stops papote-server cleanly (the graceful stop above). Outside the loop it is refused with `Papote is not running in its dev loop, so it cannot restart itself.`, and the app keeps running, as it does when the file cannot be written (`The restart request <path> could not be written (<error>).`). From another window: `Only Papote's main window may restart Papote.`
- `dev_loop_status` (main window only) returns the ts-rs type `DevLoopStatus`, `{ active: boolean, buildFailedLog?: string, firstError?: string }`. `firstError` is the first line of the build log that starts with `error` (colour codes stripped, cut to 300 characters), read once at the first call and kept; absent when the log cannot be read or has no such line.
- `dev_open_build_log` (main window only) opens the failed rebuild's log with the system's default app, through the opener plugin from Rust. The shell passes no path and `opener:allow-open-path` is not granted. Outside the loop it is refused with `Papote is not running in its dev loop, so there is no build log.`; in the loop with no failed build, with `The last rebuild did not fail, so there is no build log to open.`
- papote-server is started with `--dev-loop` (debug builds only: a release server refuses the flag); that is what makes `papote.request_restart` appear in its tools ([[Core tools and cards]]). The server does not tell the shell.

**Shell.** The notification's button **Rebuild and restart** calls `dev_restart`. If turns are working in any workspace, a confirmation lists them first, reusing the updater's pre-flight ([[Updates and distribution]]): **Restart when they finish** (default) or **Restart now**. In a browser (no Tauri) the button is disabled. At boot with `buildFailedLog`, one toast: "The rebuild failed: Papote is running the previous build", with **Open log** ([[App shell and workspace]]).

## Crates
A **core with ports**. The types of each crate are on [[Backend class diagram]].

| Crate | Holds |
|---|---|
| `papote-core` | Rules, agent loop (the `Engine`), cards, and the `PluginGateway` the server calls plugins through ([[Backend design#Plugin API call]]). No IO; traits (`Store`, `Provider`, `Clock`, `PluginHost`, and the agent-run layer traits, [[Backend design#Agent run]]) *defined* here and faked in tests. Its `link/` module (**built 2026-12-08**) is the MCP links' domain: ids and names, the record, the tool list with its review hashes, the registry, the notices, the admin the `mcp.*` methods call, and the ports `LinkStore` (records, enabling, approvals), `McpClient` (connect, list, call), `LinkSecrets` (a link's secrets, served by `SecretService`), `OAuthSignIn` (with `SignInSession`, `SignInSpawn`) and `LinkPlugins` (what plugins a workspace has, for the id clash); `link/ports.rs`, `link/secrets.rs`, `link/create.rs` ([[External MCP servers#Where it sits]]) |
| `papote-store-sqlite` | The `Store` adapter |
| `papote-provider-anthropic` | The three layers over HTTP/SSE |
| `papote-provider-claude-code` | The `claude` CLI as a provider |
| `papote-secret-store` | The local secret store ([[Secrets]]) |
| `papote-process` | Every process spawn, built on `process-wrap` ([[Plugin runtime]]) |
| `papote-runs` | The Runner plugin's core: the table of a workspace's runs, each one process tree started through `papote-process` with its output in a bounded ring, read from a cursor ([[Runner plugin]]). The host answers `run.*` from it |
| `papote-plugin-host` | The `PluginHost` adapter: starts each plugin's runner with its recorded grant, compiles each `wasm` component at add time (`compile.rs`), answers `secret.read` and hands `activity` to the core's Activity log |
| `papote-plugin-runner` | A binary that embeds wasmtime and runs one plugin's component as the WASI host, spawns the programs a plugin runs through `papote-process`, and reports each call to the core ([[Plugin sandbox]]) |
| `papote-mcp-client` | The `McpClient` and `OAuthSignIn` adapters (**built 2026-12-08**): Streamable HTTP to an outside MCP server in both protocol eras, over `reqwest` (rustls) whose resolver judges each address and connects to the one judged (no redirects, no system proxy), and the OAuth 2.1 flow with its one-shot loopback listener. The only crate that talks to an outside MCP server; it does not use `papote-proxy`, whose `dial` judges by a plugin's grant ([[External MCP servers#Network rules]]) |
| `papote-proxy` | The loopback proxy for the programs a plugin runs and for native backends: one port speaking HTTP (`CONNECT` and plain requests) and SOCKS5 with a username and password, a credential per plugin start, the allowlist, and `dial.rs`, which resolves a name once, applies the private-address rule and connects to the address it checked |
| `papote-server` | WebSocket, JSON-RPC; wires adapters to the core. In `app()` it builds the plugin host and holds it as a shared `Arc<dyn PluginHost>` |
| `papote-app` | Tauri; starts the sidecar. It does **not** link `papote-server`: it starts the `papote-server` executable beside it as a separate process |
| `papote-artifacts` | The release repository: a TUF repository of static files holding Papote installers and plugin packages, Tauri's update feed, and `papote-publish`, the command line that edits it ([[Updates and distribution]]). A tool, not part of the running backend |
| `papote-guards` | No code, only the architecture checks as tests (`cargo test --workspace` enforces them): the core's IO and OS-crate bans, the spawn ban and the 500-line cap, over `crates/` and the plugins' backends |

The grant computation and its rules (roots to pre-opens, host matching, the large-permission list) are in `papote-core` and do no IO.

**The process-owners registry** (**built 2026-12-08**). `papote-core::process_owners` is plain data stamped by the `Clock`, with no IO: a `ProcessOwner` (`conversation { id, workspace, title }`, `compaction { conversation, workspace, title }`, `plugin { id, workspace }`, `terminal { session, conversation, workspace }`, `browser`, `server-child`), an `OwnedProcess { pid, owner, since }` and the registry that holds them. A registration is a guard: dropping it removes the row. A registry built `detached()` records nothing, which is what a writer the server did not hand one uses (tests, a tool built without a server). The types are exported to TypeScript (`ProcessOwner.ts`, `OwnedProcess.ts`, `ProcessOwnersAnswer.ts`).

| Part | Role |
|---|---|
| Writers | Each adapter that spawns keeps a registration guard with the thing that owns the process: the Claude Code provider for each segment's `claude` and the compaction's (`running.rs`, `compact_run.rs`), `papote-browser` for the Chromium (`launch.rs`, `BrowserService::with_owners`), `papote-terminal` for each session's shell (`Sessions::with_owners`), `papote-plugin-host` for each plugin's process per workspace (`start.rs`, `client.rs`) |
| Reader | `papote-server` builds the one registry (`Stores.owners`, `main.rs`), wires it into the provider factory, the browser, the terminals and the host (`lib.rs`), and describes each conversation's rows with its title and workspace from the store at every ask (`papote-server/src/process_owners.rs`). The host serves the native request `processes.owners` from it ([[Plugin sandbox#Power plugins]]) |

Not registered: the Runner's runs, the core command tool (`papote.run_trimmed`), `rtk`, git clone and the detection probes. They are direct children of the server with no row; a program a plugin's runner starts sits under that plugin's row in the process tree. A row means something only while its pid is a descendant of `papote-server`: between the child's death and the guard's drop the OS may give the pid to another process, so a reader joins the rows by pid against the live tree and ignores any not in it. [[Monitor plugin]] is the reader today.

**Dependencies** (the `papote-*` entries under `[dependencies]` of each `Cargo.toml`):

| Crate | Depends on |
|---|---|
| `papote-core`, `papote-process`, `papote-guards` | no other `papote-*` crate |
| `papote-store-sqlite`, `papote-provider-anthropic`, `papote-artifacts`, `papote-proxy`, `papote-secret-store`, `papote-mcp-client` | `papote-core` |
| `papote-provider-claude-code` | `papote-core`, `papote-process` |
| `papote-runs` | `papote-core`, `papote-process` |
| `papote-plugin-host`, `papote-plugin-runner` | `papote-core`, `papote-process`, `papote-proxy`; the host also `papote-runs` |
| `papote-server` | `papote-core`, `papote-secret-store`, `papote-store-sqlite`, `papote-provider-anthropic`, `papote-provider-claude-code`, `papote-plugin-host`, `papote-mcp-client`, `papote-proxy`, `papote-process` (the command tool, `commands.rs`) |
| `papote-app` | `papote-core`, `papote-process` |

Every spawn goes through `papote-process`; only `papote-plugin-host` spawns plugin processes. The rules are enforced by the tests of `papote-guards` (`cargo test --workspace`): `papote-core`'s dependency closure holds no IO crate and its manifest names no OS crate (`libc`, `windows-sys`, `winapi`, `nix`, `windows`…), it uses no IO of `std`, and no file outside `papote-process` names a raw process spawn (`std::process::Command`, `tokio::process::Command`, the OS's own calls); no source file has more than 500 lines. The spawn and length checks read the plugins' backends (`plugins/*/backend`) as well as `crates/`; a plugin's test code may start `git` for its fixtures, and the few long test files that were there when the plugins were first checked (2026-12-08) are listed as exceptions in `KNOWN_LONG`: a file leaves the list when it drops under the cap, and a new one never joins it. Why: a core that is a small part of the server cannot be tested alone.

## Responsibilities
- **Workspaces** and Home ([[App shell and workspace]]); **conversations and agents**, incl. cross-provider calls ([[Conversations and agents]]).
- **Provider layer**: one interface, model by conversation › agent › workspace › default ([[Providers]]); **usage and budget**; **notifications and Activity**.
- **Secret store**: gives a plugin only secrets it declared, at call time; never an agent ([[Secrets]]).
- **Plugin host**: catalogue, install, settings, slots, permissions, tools returning cards; the only path to and between plugins ([[Plugin runtime]], [[Plugin sandbox]]).
- **Links** ([[URL format]]); **customisations** ([[Customisation]]).

## Interfaces
- **Frontend**: lists and details; live updates of a running conversation; actions (send, answer, add a plugin, change a setting); resolve a link.
- **Plugins**: declare slots, commands, settings, tools, agents; return cards; own settings; write links.

The backend runs beside its frontend or in a remote box ([[Deployment]]).

## A turn
Four parts take part: the **app shell** (the frontend, [[Remote rendering]]), a **plugin slot** (here `conversation.card`, the plugin's view in a Web Worker, drawn by the shell), the **core backend** (this page) and the **plugin backend** (the plugin's own process, [[Plugin runtime]]).

```mermaid
sequenceDiagram
    actor P as Person
    box rgba(100,150,240,0.15) App shell
        participant UI as Conversation panel
    end
    box rgba(240,180,60,0.15) Plugin slot: conversation.card
        participant CV as Card view (worker)
    end
    box rgba(90,190,120,0.15) Core backend
        participant BB as Backbone
        participant AG as Agent run
        participant PR as Provider layer
        participant PL as Plugin host
    end
    box rgba(200,110,200,0.15) Plugin backend
        participant PB as Plugin process
    end
    P->>UI: writes a prompt
    UI->>BB: send message
    BB->>AG: start the turn (working)
    AG->>PR: request, model resolved
    PR-->>AG: answer, streamed
    AG-->>UI: reply as it arrives
    opt tool use
        AG->>PL: call a plugin tool
        PL->>PB: tools/call (MCP, JSON-RPC over stdio)
        PB-->>PL: result + _meta papote/card
        PL-->>AG: result
        AG-->>UI: card record (kind, data)
        UI->>CV: init (slot, data)
        CV-->>UI: mutations (draws the card)
    end
    opt question
        AG-->>UI: question (needs you)
        P->>UI: answers
    end
    AG-->>BB: turn over, cost
    BB-->>UI: your turn or done
```

## Calls between the parts
The same colours in every backend diagram: blue **app shell**, orange **plugin slot**, green **core backend**, purple **plugin backend**, grey **outside** Papote. Nothing calls across parts directly: every call between a plugin and anything else goes through the core ([[Plugin runtime]]).

### Plugin API call
A plugin's view calls a handler of its own backend ([[Remote rendering]]). A plugin backend can also tell its views something, with the notification `view.event` ([[Plugin runtime]]).

```mermaid
sequenceDiagram
    actor P as Person
    box rgba(100,150,240,0.15) App shell
        participant S as Shell
    end
    box rgba(240,180,60,0.15) Plugin slot
        participant V as View (worker)
    end
    box rgba(90,190,120,0.15) Core backend
        participant PH as Plugin host
    end
    box rgba(200,110,200,0.15) Plugin backend
        participant PB as Plugin process
    end
    P->>S: clicks in the view
    S->>V: event (node, name, payload, seq)
    V->>S: call (handler, args)
    S->>PH: call (handler, args)
    PH->>PH: permissions, dependencies, Activity log
    alt plugin on
        PH->>PB: handler (JSON-RPC over stdio, process started on demand)
        PB-->>PH: result
    else plugin missing or off
        PH->>PH: error
    end
    PH-->>S: result
    S-->>V: result
    V->>S: mutations (redraws)
```

Every plugin call goes through the core's port. The server holds only `Arc<dyn PluginHost>` and calls it through `PluginGateway` (`crates/papote-core/src/plugin/gateway.rs`), which wraps the store and the host. The port covers every call the server makes: handler call, view source, status refresh, restart, and the `workspace/<slug>/plugins` snapshot and warm-up. The gateway checks that the workspace exists (`-32001` otherwise), holds the add and remove rules and the one-change-at-a-time lock of each workspace; `add` takes the plan the person confirmed ([[Plugin runtime]]). `App.plugins` (`crates/papote-server/src/methods.rs`) is the gateway; `plugin_methods.rs` only reads params and maps errors.

### Core feature call
The app shell asks the core for one of its own features: send a message, answer a card, change a setting ([[Backend design#Interfaces]]). Each is a namespaced method (`conversation.send`, `card.answer`, `settings.set`); see [[Backend design#The methods]].

```mermaid
sequenceDiagram
    box rgba(100,150,240,0.15) App shell
        participant V as View
    end
    box rgba(90,190,120,0.15) Core backend
        participant SV as Server (papote-server)
        participant C as Core (papote-core)
        participant A as Adapters (SQLite, providers)
    end
    V->>SV: request (id), e.g. change a setting
    SV->>C: the core's rule for it
    C->>A: Store write (a trait, faked in tests)
    A-->>C: ok
    C-->>SV: result
    SV-->>V: response (id)
    SV-->>V: patch to each view subscribed to that topic
```

### A plugin backend reaching the core
A plugin's backend is a WebAssembly component inside a runner. It reaches the network only through the runner's `wasi:http` host, which checks the request against the recorded grant, resolves a `secret:` header itself, and reports the call to the core ([[Plugin sandbox]], [[Secrets]]). The runner starts with the effective grant; other requests from a plugin to the core are open ([[Plugin runtime]]).

```mermaid
sequenceDiagram
    box rgba(90,190,120,0.15) Core backend
        participant PH as Plugin host
        participant SS as Secret store
        participant AC as Activity
    end
    box rgba(90,190,120,0.15) Runner (trusted)
        participant RN as Runner (WASI host)
    end
    box rgba(200,110,200,0.15) Plugin backend
        participant PB as Component
    end
    box rgba(150,150,150,0.15) Outside
        participant H as Remote host
    end
    PH->>RN: start with the effective grant
    PH->>RN: tools/call (JSON-RPC over stdio)
    RN->>PB: rpc.handle(message)
    PB->>RN: wasi:http request, header "secret:plugin/id"
    RN->>RN: check host:port against permissions.network, resolve the address, refuse a private one
    alt allowed
        opt header holds a secret: reference
            RN->>PH: resolve the reference (a request to the core)
            PH->>SS: the value, if the plugin declared it, the read is logged
            SS-->>PH: value
            PH-->>RN: value (held in the runner only)
        end
        RN->>H: request, to the address it checked
        H-->>RN: response
        RN-->>PB: response, never the secret
        RN-)PH: activity: allowed, bytes
        PH->>AC: log, count for usage
    else not allowed
        RN-->>PB: refused (an error the plugin can read)
        RN-)PH: activity: refused
        PH->>AC: log
        PH-->>PH: raise the permission-refused card
    end
    PB-->>RN: tool result
    RN-->>PH: result
```
Programs a plugin runs reach the network through the core proxy instead, with a credential issued per plugin start ([[Plugin sandbox]]).

### Plugin slot reservation
A plugin claims slots in its manifest: core slots under `contribute`, other plugins' slots it fills, and the slots it `offer`s itself ([[Plugin manifest]]). The claims are checked when it is added or updated; the slot is filled when drawn ([[Plugin runtime]]).

```mermaid
sequenceDiagram
    actor P as Person
    box rgba(100,150,240,0.15) App shell
        participant S as Shell
    end
    box rgba(240,180,60,0.15) Plugin slot
        participant V as Contributor view (worker)
    end
    box rgba(90,190,120,0.15) Core backend
        participant PH as Plugin host
    end
    P->>S: adds or updates a plugin
    S->>PH: add plugin
    PH->>PH: read contribute and offer
    PH->>PH: check two claims on a one slot, declared conflicts, chain order
    alt conflict
        PH-->>S: card asks the person
        P->>S: picks
        S->>PH: choice
        PH->>PH: kept per workspace in the slot owner's settings
    end
    Note over PH: a claim on an absent or off plugin's slot stays inactive, without error
    S->>PH: active contributions for this slot
    PH-->>S: ordered by priority, before / after, then the person's order
    S->>V: init (slot, context), one worker per contributor
    V-->>S: mutations
```

One plugin extends another only through a slot the other offers; the two never call each other ([[Plugin runtime]], [[Plugin isolation]]).

## Agent run
Papote runs its own loop, outside agents being a kind of provider ([[Agent protocol]]). For a provider with a model API a run is **four layers, three of them separate traits**. An **outside agent** (Claude Code) runs its own loop and has no layers: the Engine hands it the whole turn and keeps the history, the tools, the cards and the caps ([[Claude Code provider]]). The four layers:

| Layer | What it does | Where |
|---|---|---|
| **Engine** | Entry, exit and the tool-call loop | The core (`Engine` in `papote-core`), not a trait |
| **Presentation** (trait) | Builds the provider's request from the history | Per provider |
| **Network** (trait) | Auth, streaming, retries | Per provider |
| **Parsing** (trait) | Text, tool calls, usage and errors into normalized events | Per provider |

The Parsing trait's `Parser` has `feed` and `finish`, and `salvage`, which says what the answer already holds when it fails before its end (a transport error, an error frame, a stream cut short). It does nothing by default. `LayeredStream` queues what `salvage` returns before the error that ends the stream, so a failed Anthropic stream still reports the usage it had read, once, and it counts toward the caps and the budget. The three traits are combined per provider. The **LLM history is stored by the core** (the Engine), not by a layer, so a conversation can change provider midway ([[Agent protocol]]).

```mermaid
flowchart LR
    subgraph Core["Core backend"]
        G[Engine: entry, exit, tool-call loop] --> P[Presentation: provider request]
        P --> N[Network: auth, streaming, retries]
        N --> R[Parsing: text, tool calls, usage, errors]
        R --> G
        G -.-> H[(LLM history)]
    end
    style Core fill:#5abe7826,stroke:#5abe78
```

Not to be confused with the **`PluginGateway`**, which is not part of the run: it is the core's route from the server to plugins ([[Backend design#Plugin API call]]).

**Crates:** the traits are *defined* in `papote-core`; implementations that do IO (Network at least) live in adapter crates. That keeps the rule "no IO in `papote-core`" ([[Backend design#Crates]]) and lets the loop be tested with faked layers.
