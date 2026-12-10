# Plugin runtime

How a plugin's code runs: the host, the processes, the protocol, the timeouts, the views, the idle stop, dev copies, Reload and the plugins added per workspace. What a plugin is made of: [[Plugin manifest]] and [[Plugin anatomy]]. The isolation layers: [[Plugin isolation]]. The runner's sandbox in full: [[Plugin sandbox]].

A plugin's backend is a WebAssembly component run by the Papote runner (`backend.kind: "wasm"`, the default), or, in a power plugin only, a native program run as the person (`backend.kind: "native"`). The host starts a `wasm` plugin through the runner (`crates/papote-plugin-host/src/start.rs`); the runner enforces the grant: pre-opens, limits, the check of the component's answers, the network allowlist, programs and secrets. A native backend is its own program, with no broker and only advisory proxy variables.

```mermaid
flowchart LR
    V["View<br/>(Web Worker)"] -->|messages| S[App shell]
    S -->|handler calls| C[Core]
    C -->|"start with the grant;<br/>JSON-RPC over stdio"| R["Runner<br/>(WASI host)"]
    R <-->|"only what the host gives"| B["Plugin backend<br/>(WebAssembly component)"]
    R -->|granted programs| G[Programs]
    R -->|"checked network"| N[Network]
    G -->|"HTTPS_PROXY + credential"| P[Core proxy]
    P --> N
    classDef shell fill:#6496f026,stroke:#6496f0
    classDef slot fill:#f0b43c26,stroke:#f0b43c
    classDef core fill:#5abe7826,stroke:#5abe78
    classDef plugin fill:#c86ec826,stroke:#c86ec8
    class V slot
    class S shell
    class C,P,R core
    class B,G plugin
```

The runner is trusted Papote code (green). Code: `crates/papote-plugin-host/`, `crates/papote-core/src/plugin/`, `crates/papote-plugin-runner/`.

## Everything goes through the core backend
No direct calls, shared state or messages between the frontend and a plugin, or between plugins. The core checks permissions and dependencies, logs calls for Activity, and handles a missing or disabled plugin.

```mermaid
flowchart LR
    V[Plugin A view] --> C[Core backend]
    C --> A[Plugin A backend]
    C --> B[Plugin B backend]
    classDef slot fill:#f0b43c26,stroke:#f0b43c
    classDef core fill:#5abe7826,stroke:#5abe78
    classDef plugin fill:#c86ec826,stroke:#c86ec8
    class V slot
    class C core
    class A,B plugin
```
A plugin works the moment it is added (no restart). The person's side of it: [[Plugin anatomy]], [[Updates and distribution#Plugin updates]].

## Backend half: one process per plugin
- Tools, agents, commands, link handlers, services and migrations run in the plugin's backend, talking only to the core.
- One runner per plugin per workspace. It gives the component the files, hosts, programs and secrets granted and nothing else ([[Plugin sandbox#Host interfaces]]). A native backend is a power plugin only ([[Plugin sandbox#Power plugins]]).
- Any language with a WebAssembly component target ([[Plugin SDK]]). No threads. The runner has no default runtime: a native plugin is any program that speaks the protocol.
- A crash or loop stays in the plugin: the core marks it failed and the rest runs on. A loop inside a component ends the call and the runner stays up (epoch interruption, [[Plugin sandbox#Limits]]).
- Permissions are enforced by the core (every call), the runner (every file, host, program and secret, each use reported), and the work box as outer wall when hosted ([[Deployment]]).
- Declared secrets reach the plugin as `secret:` references the host resolves, or by `papote:secrets.read`; a native backend reads them itself with the host's `secret.read`, each read logged to Activity, and is sent `secret.changed` when the person sets or clears one (built 2026-12-10, [[Secrets#How a plugin uses one]]).

## Protocol
JSON-RPC 2.0, one message per line on stdio; agent tools use MCP (`initialize`, `notifications/initialized`, `tools/list` paged, `tools/call`) on the same channel ([[Agent protocol#Tools in MCP]]). Tools reach the model as `<plugin>__<tool>`. Handlers a view or a status item names are plain methods on the same channel (`initialize` and `ping` are refused as handler names).

With the runner the channel between core and runner is the same one. Inside, the component exports one function that takes and returns a JSON-RPC message and imports one that sends a notification; the runner relays both and checks each answer ([[Plugin sandbox#The protocol inside the component]]).

| Direction | Message | Kind | What |
|---|---|---|---|
| core → plugin | `_meta["papote/settings"]` on `initialize` | params | the resolved settings ([[Plugin manifest#8. Settings]]) |
| core → plugin | `_meta["papote/workspace"]` on `initialize` | params | *(built 2026-12-10)* `{ slug, name, folder? }`: `folder` the workspace folder's absolute path, left out when it has none; `name` from the store, or the slug when unknown, read at the process's start, so a rename reaches `initialize` only after a restart (every `tools/call` carries `{ slug, name }` read at the call, [[Agent protocol#Context on every tool call]]). Code: `crates/papote-plugin-host/src/workspace_meta.rs`, called from `start.rs` |
| core → plugin | `_meta["papote/folders"]` on `initialize` | params | *(built 2026-12-10)* the plugin's own folders in this workspace. Native backend: `{ data, cache }`, absolute `<app data>/plugin-data/<ws>/<id>` and `<app data>/plugin-cache/<ws>/<id>`, the paths its grant's `${data}` and `${cache}` stand for; the host does not create them, the backend does when it writes. Wasm: `{ data: "/data" }` as the component sees it, plus `cache: "/cache"` only when the grant names the bare `${cache}` root. Left out when the host has no app data folder (tests, tools) |
| core → plugin | `papote/settings.changed` | notification | changed keys and all settings |
| core → plugin | `slot.changed` `{ slot }` | notification | the list of a view slot it owns may have changed |
| core → plugin | `secret.changed` `{ id, set }` | notification | **built 2026-12-10**: the person set (`set: true`) or cleared (`false`) one of its secrets through `secrets.set` / `secrets.clear`; sent after the store took the change, to each running process of a plugin whose grant in its workspace declares `id`, never the value (`SecretChangedParams`, `crates/papote-core/src/plugin/secrets.rs`; `crates/papote-plugin-host/src/secret_changed.rs`). A plugin not running gets nothing and reads the secret at its next call. A wasm plugin's runner hands it to the component as it does every core message but `grant.update` ([[Secrets#How a plugin uses one]]) |
| core → plugin | `notifications/cancelled` `{ requestId, reason }` | notification | the person stopped a turn during a tool call. Best effort: the plugin may ignore it, the process is not killed ([[Backend design#Stopping a turn]]) |
| runner → component | `papote/timer` `{ id }` | notification | a timer tick (below) |
| plugin → core | `status.changed` `{ id, value }` | notification | a status item's new value; rate-limited (below the table) |
| plugin → core | `view.event` `{ name, data }` | notification | tells running views something changed; rate-limited (below the table) |
| plugin → core | `linksChanged` | notification | links to resolve again (`papote-core/src/plugin/links_changed.rs`); rate-limited (below the table) |
| runner → core | `activity` | notification | each network or program use and refusal; the host fills in plugin and workspace |
| plugin → core | `settings.get` | request | the settings again, for a restarted component |
| plugin → core | `slot.call` | request | call the contributors of a slot the plugin owns |
| plugin → core | `slot.list` | request | list the contributions to a view slot the plugin owns |
| plugin → core | `processes.owners` | request | native (power) plugin's backend only; no params, answers who owns each process Papote started ([[Plugin sandbox#Power plugins]]). A runner is answered `-32601` |
| plugin → core | `secret.read` `{ id }` → `{ value }` | request | a wasm plugin's runner, or a native (power) plugin's backend itself (**built 2026-12-10**), by one set of rules (`crates/papote-plugin-host/src/requests_secret.rs`): only an id its grant in that workspace declares; refusals `-32001` (undeclared, no value, locked store) and `-32602` without `id`. The runner logs its reads to Activity; the host logs a native backend's ([[Secrets#How a plugin uses one]], [[Plugin sandbox#Host interfaces]]) |
| plugin → core | `claude.status` | request | wasm plugin's runner only, ungated ([[Claude plugin]]) |
| plugin → core | `browser.*` (`status`, `open`, `read`, `logs`, `wait_for`, `resize`, `click`, `type`, `press`, `wheel`, `screenshot`, `audit`, `history`, `navigate`, `pages`) | request | wasm plugin's runner only, through the `browser` import; refused unless the grant holds `permissions.host: ["browser"]`, checked by the host at each request; the page acted on is the caller's ([[Browser plugin]]). The runner adds the id of the message it serves, so the host knows the caller: an agent's tool call, or the person's view (`actsForPerson`, with `browser.person`) |
| plugin → core | `terminal.*` (`list_profiles`, `list_sessions`, `create`, `close`, `write`, `read`, `resize`, `share`, `hold`, `release`) | request | the same way, through the `terminal` import: refused unless the grant holds `permissions.host: ["terminal"]`, checked per request; a person-acting view also needs `terminal.person` (**built 2026-12-04**). `share`, `hold` and `release` are the person's only ([[Terminal plugin#Built: the terminal requests]]) |
| plugin → core | `run.*` (`start`, `stop`, `list`, `read`, `forget`) | request | wasm plugin's runner only, through the `run` import: refused unless the grant holds `permissions.host: ["run"]`, checked per request; a person-acting view also needs `run.person`. The runs live in the core. A refusal carries a reason code in `error.data.reason` ([[Plugin runtime#Calls that act for the person]]) |
| plugin → core | `conversation.tags.set` `{ add?, remove?, serving }` → `{ tags }` | request | *(built 2026-12-10)* a native backend or a wasm plugin's runner (the `conversation` import), no permission needed: adds and removes the plugin's own tags (`<plugin id>:<tag>`) on the conversation whose `tools/call` it is serving, which the host decides from `serving`; `-32001` outside such a call or past 12 tags, `-32602` for bad params; logged in Activity ([[Plugin runtime#Conversation tags]]) |
| plugin → core | `conversation.find` `{ tag }` → `{ conversations: [{ id, title }] }` | request | *(built 2026-12-10)* the same senders, from any message: this workspace's conversations carrying the plugin's tag, newest first, at most 200; not logged ([[Plugin runtime#Conversation tags]]) |
| plugin → core | `confirm.ask` `{ action, target?, details, warnings?, typeToConfirm?, serving }` → `{ decision, reason? }` | request | *(built 2026-12-10)* a native backend or a wasm plugin's runner (the `confirm` import), no permission needed: asks the person for a go-ahead on a `confirmation` card in the conversation whose `tools/call` it serves, always shown whatever the approval level, and waits for the answer; the call's 120 s clock is paused meanwhile. `-32001` outside such a call or while another ask of the same call waits, `-32602` for bad params; logged in Activity ([[Plugin runtime#Asking the person]]) |
| plugin → core | `conversation.propose` `{ agent, task, title?, workingFolder? }` → `{ conversation }` | request | *(built 2026-12-10)* the same senders as `conversation.tags.set`, from any message, no permission needed: a new conversation of the workspace with the task unsent in its composer; refusals and limits in [[Plugin runtime#Proposed conversations and notifications]]; logged in Activity |
| plugin → core | `notify` `{ title, body?, action?: { label, link } }` | notification | *(built 2026-12-10)* any plugin process (SDK `Outbox::notify_person`): a bell entry of kind `notify`; no answer, so what became of it is in Activity; the host drops a backend's excess past five a minute ([[Plugin runtime#Proposed conversations and notifications]]) |
| runner → core | `grant.ask` | request | wasm plugin's runner only: an access the grant does not list, asked of the turn's approval level while the call waits ([[Plugin sandbox#Refusals and the card]]) |

The core answers any other request `-32601`, a wasm plugin's runner included: it answers `secret.read`, `settings.get`, `slot.call`, `slot.list`, `claude.status`, `browser.*`, `terminal.*`, `run.*`, `conversation.*` and `confirm.ask` (since 2026-12-10) and `grant.ask`, and a method of those families it does not know (`run.nothing`, `conversation.nothing`, `confirm.other`) is `-32601` too. A native backend is answered only `settings.get`, `slot.call`, `slot.list`, `secret.read` (since 2026-12-10), `conversation.tags.set`, `conversation.find`, `conversation.propose` and `confirm.ask` (since 2026-12-10) and `processes.owners` (`native()` in `crates/papote-plugin-host/src/requests.rs`).

**At most 64 requests of one plugin process are being answered at once.** A request past that is answered `-32001` at once, so a plugin cannot make the host start tasks without bound (`MAX_REQUESTS_IN_FLIGHT` in `client_read.rs`). A wasm component is served one message at a time by its runner, so only a native plugin or a runner fault comes near it. The tasks end with the process's reader, which the host aborts when it kills the process.

The three notifications that reach every watcher of the workspace, `status.changed`, `view.event` and `linksChanged`, are rate-limited per kind, plugin and workspace: **60 a second** sustained, bursts of **120**; the excess is dropped and logged once per burst (`crates/papote-plugin-host/src/push_rate.rs`, checked in `status.rs`). A streaming view batches its output well under it (the SDK's `logAppender` sends at most 20 a second); the limit only keeps a looping plugin from flooding the workspace.

- **`view.event`**: `name` is a bare identifier and `data` any JSON, at most **64 KiB**; a bad one is dropped and logged, and so is one over the rate limit above (60 a second, bursts of 120). The core relays it as the server notification `plugin.event` to the connections watching the workspace ([[Backend design#The methods]]); the shell delivers it to every running view of that plugin in that workspace and to no other plugin's ([[Remote rendering#Message kinds]]). Nothing is stored: a view that starts later asks with `call`. Code: `crates/papote-plugin-host/src/status.rs`, `crates/papote-core/src/plugin/event.rs`.
- **Other notifications:** `notifications/message` is echoed to the server's stderr; others are ignored.
- **One message at a time.** The runner hands the component one message at a time, in order (`crates/papote-plugin-runner/src/main.rs`), and a component is single-threaded. A tool call, a handler call, a watcher event and a `slot.call` answer queue behind each other, and the 15 s handler timeout counts from the request. Plugin authors slice long work (a cursor, a few hundred milliseconds a call, [[Code editor widget#Huge files: a window]]).
- **A native backend is multiplexed.** The host sends each message to a native process as soon as it is made, each with its own JSON-RPC id, and waits for each answer apart (`crates/papote-plugin-host/src/client.rs`): a view's handler call reaches the process while a tool call to it is still open, so a tool may wait on what the person does in the plugin's tab. Test: `native_progress::a_views_call_reaches_the_process_while_its_tool_call_waits_on_it`. Only the runner serialises, for a wasm component (above).

### Long handler calls
*(Built 2026-12-10.)* MCP's progress pattern, for a view's `plugin.call` that asks for it with `progress: true` ([[Backend design#The methods]]). Only then: a plugin that reads its params strictly (a `deny_unknown_fields` struct) would refuse a `_meta` it never expected, so a call without `progress` is sent and timed as before. Code: `crates/papote-core/src/plugin/handler_progress.rs`, `crates/papote-plugin-host/src/client_progress.rs`, `crates/papote-server/src/plugin_call_progress.rs`.

- **The token.** The host puts `params._meta.progressToken` in the call: the message's JSON-RPC id, a number, replacing any `progressToken` the view wrote. Tool calls, status items, slot contributors, links and searches never get one: their timeouts are fixed (tool calls have 120 s and the provider's heartbeat).
- **Reports.** The plugin sends `notifications/progress` `{ progressToken, progress, total?, message? }`: `progress` and `total` finite numbers at least 0, `message` a string (cut to 200 characters, control characters made spaces). One with an unknown or finished token, or badly made, is ignored.
- **Time.** Each valid report gives the call a full handler timeout (15 s) from then; a call silent that long since the request or its last report is `-32005` `timeout` ("no answer nor progress within 15 s"). However much it reports, a call ends at **10 minutes** (`HANDLER_PROGRESS_CAP`), `-32005` `timeout` too. Holds for the person (a `grant.ask`) stop both clocks, as for any call.
- **To the view.** Reports reach the connection that sent the `plugin.call` as the server notification `plugin.callProgress` `{ requestId, progress, total?, message? }` (`PluginCallProgressParams`; `requestId` the JSON-RPC id of that `plugin.call`), at most 4 a second per call (`PROGRESS_FORWARD_GAP`, 250 ms; the newest waiting one goes out when the gap ends), all before the answer: a report that arrives with the answer is dropped.
- **Wasm.** The runner reads the token of the handler call it serves; each report the component sends for it through `host.notify` moves both its clocks (the epoch deadline and the host-wait limit) to a handler limit from then, within the same 10 minutes (`crates/papote-plugin-runner/src/progress_window.rs`). The runner still serves one message at a time: a long handler holds up every other message to that plugin, tool calls included, for as long as it runs. Tested in the runner with unit tests only: an end-to-end test needs a new handler in the committed `test-plugin.wasm`.
- **The view's side** *(built 2026-12-10)*. A view asks with `call(handler, args?, { onProgress })` (`CallOptions`, `packages/plugin/src/view/viewTypes.ts`; [[Plugin SDK#Calls]]). With `onProgress`, the worker posts `{ t: "call", id, handler, args, progress: true }`; the shell sends `plugin.call` with `progress: true` (`shell/src/state/plugins.ts`), the connection routes each `plugin.callProgress` to that request by its id (`shell/src/api/connection.ts`; `callProgressOf` in `incomingWire.ts` drops a malformed one), and `ViewRuntime` posts it to the worker as `{ t: "call-progress", id, progress, total?, message? }` before the `result` (`shell/src/plugins/runtime.ts`). The toolkit runs `onProgress` with a `CallProgress` `{ progress, total?, message? }`, in order, before the promise settles; a report whose `progress` or `total` is not a finite number ≥ 0 is dropped (a bad `total` alone is left out). The route is forgotten when the call is answered, fails, times out, the socket is lost, or the view is disposed; a throw in `onProgress` fails the view. Without `onProgress` the worker's message and the `plugin.call` params are unchanged. `VIEW_API` was not bumped: a new view on an older shell gets no reports and has the plain 15 s. Only a worker view's `call` has it: `callPlugin` (menus, badges) and a page view's `ctx.call` take no progress. Tests: `shell/test/callProgress.test.ts`, `packages/plugin/test/callProgress.test.ts`.
- **Rust SDK.** `ProgressToken::of(params)` reads the token of a handler's params; `Outbox::progress(&token, progress, total, message)` sends the report, at once on `wasm32` (through `host.notify`, while the handler still runs), queued natively for a test ([[Plugin SDK#The Rust crate: papote-plugin-sdk]]).

### Calls that act for the person
A plugin's code never says whose request it is making; the host knows it from the message the plugin is serving.
- **A handler call from a view marked `actsForPerson`** ([[Plugin manifest#Views that act for the person]]) carries `params._meta["papote/actsForPerson"]: true`, put there by the host only. Every `papote/…` key a view wrote into the `_meta` of its `args` is removed first, so a view cannot forge it; a call from another view carries none ([[Agent protocol#Context on every tool call]]).
- **A `run.*` refusal carries `error.data.reason`**, a stable code a plugin branches on instead of the English message (`Refusal` in `requests.rs`, the codes in `requests_run_reason.rs`):

| Reason | The request was refused because |
|---|---|
| `not-granted` | the grant lacks `run` |
| `no-runs` | this Papote holds no tables of runs |
| `no-caller` | no agent's tool call or person's view is being served (a timer's start or stop, a slot call) |
| `not-for-person` | the view served is not marked `actsForPerson`, or the call names no view |
| `not-granted-person` | the view acts for the person but the grant lacks `run.person` |
| `held` | the approval mode holds an agent's start until the person answers |
| `no-call` | an agent's request came outside its tool call, where nobody can be asked |
| `no-folder` | `run.start` in a workspace with no folder |
| `agents-off` | an agent's `run.start` while the person turned `agentsMayStart` off |
| `removed` | the plugin was removed from the workspace while the run started |

  What `papote-runs` could not do keeps its own codes: `limit`, `already-running`, `starting`, `unknown-run`, `live`, else `failed`. A timer's tick is answered for `run.list`, `run.read` and `run.forget` only, which act for no one.
- **Open point: the plugin does not receive the code yet.** The host writes `data.reason` on the error, but the runner reduces the core's error to its `message` (`settle` in `core.rs`) and the WIT `run.request` returns `result<string, string>`, so a plugin gets the sentence only. Passing the code needs a change to the WIT, the runner and the SDK; options are an added import function that returns the message and an optional reason (a component built against 0.1.0 still links), a changed error type (it breaks built components), or the runner encoding the error as JSON (it changes the string for every plugin). Until then `plugins/runner/backend/src/pump.rs` recognises the `no-caller` refusal by its words.

### Conversation tags
*(built 2026-12-10)* A plugin can label the conversation whose tool call it is serving, in a namespace of its own, and later find the conversations of its workspace that carry one of its labels: a GitHub plugin linking conversations to issues, for example. Every plugin may ask, native or wasm, with no permission item. Code: `crates/papote-core/src/plugin/conversation_tags.rs` (rules), `crates/papote-core/src/engine/plugin_tags.rs` (saving), `crates/papote-plugin-host/src/requests_conversation.rs` (who calls, Activity), `crates/papote-server/src/plugin_conversations.rs` (binding the engine to the host).

| Request | Params | Answer | From |
|---|---|---|---|
| `conversation.tags.set` | `{ add?: string[], remove?: string[] }`, plus `serving` (below) | `{ tags }`: every tag of the conversation after the change, the person's and agents' included | only while serving a conversation's `tools/call` |
| `conversation.find` | `{ tag }` | `{ conversations: [{ id, title }] }`: the conversations of the plugin's workspace carrying its tag `tag`, newest first by creation, at most 200; `title` `""` when none | any message: a tool call, a view's handler call, a timer's tick |

**Which conversation.** The host decides it, never the plugin's params or `_meta`. A native backend serves several messages at once, so it names one: `serving`, the JSON-RPC id of the `tools/call` it is answering, beside the params (`{ "serving": 7, "add": ["issue-12"] }`). A wasm plugin's runner sends `{ serving, params }` and fills `serving` itself, as for `browser.*`. The host accepts only an id in its own table of messages in flight to that process that belongs to a conversation's tool call (`Caller::Tool`), and a conversation in the plugin's workspace. Any other case is refused: no `serving`, a view's handler call, a timer, an id unknown or forged.

**The namespace.** The plugin names a bare tag (`issue-12`); it is stored on the conversation as `<plugin id>:<tag>` (`github-links:issue-12`). The bare tag is normalised as `papote.tag` does (trimmed, lower case, each run of white space one `-`) and must then be 1–32 characters. A plugin id holds no `:`, so a plugin only ever adds, removes or finds tags starting with its own id and a colon: never the person's, an agent's or another plugin's. Removals are applied before adds; an add already there is skipped, a removal not there ignored.

**The cap.** A conversation has at most 12 tags, whoever set them. A change that would leave more is refused whole, nothing changed (unlike `papote.tag`, which leaves the extra adds out).

**When it is saved.** During a turn the change is held and saved and published with that tool call's result, as `papote.tag`'s is ([[Core tools and cards#`papote.tag`]]); outside a turn (a plugin that asks after its call ended) it is saved and published at once. A `conversation.find` made during the same call does not see that call's pending change.

**Errors.**

| Code | When |
|---|---|
| `-32001` | "no conversation is calling: …": no conversation's tool call is being served (above) |
| `-32001` | past the 12-tag cap: "the conversation can have at most 12 tags and has N: …", nothing changed |
| `-32001` | the core could not do it (conversation gone, store failing, server stopping) |
| `-32602` | bad params: an unknown key, a tag empty or over 32 characters after normalising, a native `serving` that is not an integer |

**Activity.** Each `conversation.tags.set`, done or refused, is an Activity entry: interface `conversation`, target the conversation's id (`no conversation` when none), reason `added a, b; removed c` as the plugin named them, or the refusal. `conversation.find` is not logged.

**Wasm.** The WIT import `interface conversation { request: func(method: string, params: string) -> result<string, string>; }` (`crates/papote-plugin-runner/wit/plugin.wit`); a method not starting with `conversation.` is refused in the runner. The SDK exposes it as `component::conversation`. A component built before the import still links ([[Plugin sandbox#Host interfaces]]).

**Links to a conversation.** `conversation:<id>` is reserved to the core (a manifest declaring that `shell.link` scheme is refused) but nothing opens it yet. From a view, link with `papote:?c=<id>` or `navigate({ route: "/c/<id>" })` ([[URL format]]).

- **Open point: an agent can forge a plugin's tag.** `papote.tag`, the agent's tool, does not refuse a tag shaped `<plugin id>:…`, so an agent can add one that `conversation.find` then returns. A plugin must treat `find`'s answer as hints, not proof that it tagged the conversation.

### Asking the person
*(built 2026-12-10)* During one of its tool calls, a plugin can ask the person for a go-ahead before an action it will not take without them (dispatching a deploy, resolving a review thread), whatever the agent does and whatever the approval level. It is for plugin authors whose tool must never act on an agent's word alone. Every plugin may ask, native or wasm, with no permission item. Code: `crates/papote-core/src/plugin/confirm_ask.rs` (params, answer, card), `crates/papote-core/src/plugin/call_desk.rs` (where the question waits for the turn), `crates/papote-core/src/engine/plugin_confirm.rs` (the card), `crates/papote-plugin-host/src/requests_confirm.rs` (who calls, the clock, Activity).

This is the answer to the earlier proposal of a manifest `confirm` key that would gate a plugin's own tool: the tool-size gate stays as it is, judged by the approval level ([[Permissions and approval levels]]), and `confirm.ask` is the plugin's own question, which no level skips.

| Param | Rule |
|---|---|
| `action` | what will be done: one line of 1–120 visible characters (`ACTION_MAX`), trimmed |
| `target` | optional: what it acts on (a repository, an environment, a pull request), one line of at most 200 (`TARGET_MAX`) |
| `details` | Markdown, not empty, at most 24,000 characters (`DETAILS_MAX`) |
| `warnings` | optional: at most 5, each one line of 1–300 visible characters |
| `typeToConfirm` | optional: text the person must type exactly before **Confirm** is taken; 1–100 visible characters, no white space at either end |

Unknown keys are refused. **Which call** is decided as for tags (above): a native backend names it with `serving` beside the params (`{ "serving": 7, "action": "Deploy main", "details": "…" }`), a wasm plugin's runner sends `{ serving, params }` and fills `serving` itself; the host accepts only an id in its own table of messages in flight to that process that is a conversation's `tools/call`.

**The answer** is the person's, `{ "decision": "confirmed" | "declined", "reason"? }`, `reason` being the person's for a decline. A Stop of the turn, or the call ending before the person answers, answers `{ "decision": "declined", "reason": "stopped" }`.

**The card.** The engine raises a `confirmation` card of `source: "plugin"` in that conversation, always shown to the person at every approval level, Never ask included; no rule and no agent tool answers it, and **Always allow** is refused. The conversation shows *needs you* and rings the bell; the turn stays running, since its call is still open ([[Core tools and cards#`papote.confirm`]]).

**Time.** The call's 120 s timeout is paused from just before the ask until the answer, in the host and in the runner, then resumes with what it had left. The wait itself has no cap (the runner bounds its own bookkeeping at 30 days, `CONFIRM_LIMIT` in `crates/papote-plugin-runner/src/core.rs`).

**Errors.**

| Code | When |
|---|---|
| `-32001` | "no conversation is calling: …": not while serving a conversation's tool call (a view's handler call, a timer, no or an unknown `serving`) |
| `-32001` | another `confirm.ask` of the same tool call still waits for the person |
| `-32001` | the core could not ask (no engine listens, the server stopping) |
| `-32602` | bad params (the table above, an unknown key, a native `serving` that is not an integer) |
| `-32601` | any other `confirm.*` method |

**Activity.** Interface `confirm`, target the `target` param, else the action. The ask is logged `asked the person: <action>`, then its outcome `confirmed by the person: <action>` or `declined (<reason>): <action>`; a refusal is logged with its message. The details are never logged.

**Wasm.** The WIT import `interface confirm { request: func(method: string, params: string) -> result<string, string>; }` (`crates/papote-plugin-runner/wit/plugin.wit`); a method not starting with `confirm.` is refused in the runner. The SDK exposes it as `component::confirm`. A component built before the import still links ([[Plugin sandbox#Host interfaces]]).

### Proposed conversations and notifications
*(Built 2026-12-10.)* A plugin may start work for the person without running anything, and tell them something outside any card, from its backend or from a view. Rules: `crates/papote-core/src/plugin/plugin_asks.rs`; acting: `crates/papote-core/src/engine/plugin_asks.rs`; backend: `crates/papote-plugin-host/src/requests_conversation.rs`, `notify_person.rs`; views: `crates/papote-server/src/plugin_asks_methods.rs` and [[Remote rendering#Asks of the person, turn ends, view state]].

| | From a backend | From a view |
|---|---|---|
| Propose | request `conversation.propose` `{ agent, task, title?, workingFolder? }` → `{ conversation }`, from any message | server method `conversation.propose` `{ workspace, plugin, agent, task, title?, workingFolder? }`, sent by the shell only within the person's press in the view, one per press; the shell then opens the conversation |
| Notify | notification `notify` `{ title, body?, action?: { label, link } }` (SDK `Outbox::notify_person`) | server method `plugin.notify` `{ workspace, plugin, title, body?, action? }` → `{}` (SDK `notify`), no press needed |

**A proposed conversation** is a new conversation of the workspace for `agent`, titled `title` or from the task, with the task **unsent** in `nextMessage` (as `papote.call_agent` in mode `new` leaves it) and `Conversation.proposedBy` set to the plugin. Nothing runs until the person presses Send, on the workspace's default approval level. The composer shows "Proposed by <plugin> — review the task, then Send" while the task is unsent and puts the task in the empty box once, the first time the conversation is shown in that window (`shell/src/ui/dock/ProposedNote.tsx`). A `workingFolder` must be the workspace folder or inside it and exist; the conversation then works there and no folder of its own is made, and a folder another conversation already works in keeps that one's label.

| Refusal | Code |
|---|---|
| bad params, an empty `agent` or `task`, `task` over 20,000 characters, `title` over 120, a `workingFolder` that is not absolute | `-32602` |
| an agent the workspace does not have (the message lists those it has) | `-32602` |
| a `workingFolder` outside the workspace folder, a workspace with no folder, a folder not on this machine | `-32001` |
| an unknown workspace, a plugin not added to it | `-32001` |
| more than **10 a minute** per plugin and workspace (in memory) | `-32001` |

**A notification** is a bell entry of kind `notify` about no conversation, titled "<Plugin name>: <title>", which the shell shows as it shows `papote.notify`: a toast, and a desktop notification when Papote is not in front ([[Core tools and cards]]). The params are read as `papote.notify` reads its own (`title` one line of at most 120 characters, `body` at most 2,000, `label` at most 40). The button's `link` is an in-app route or a `show:` link that stays in the plugin's own workspace (a `/w/<slug>` path and every `ws=` name it; a route naming no workspace, such as Settings, is kept); never a command, an app action or an outside address (`-32001`). At most **5 a minute** per plugin and workspace; the plugin host drops a backend's excess before it reaches the core or Activity and logs it on stderr only, so a looping plugin cannot fill Activity.

**Activity.** A proposal, done or refused, is an entry of interface `conversation`, target the new conversation's id (or `no conversation`), reason `proposed for <agent>: <title>` or the refusal. A notification is interface `notify`, target its title.

**Turn ends** reach views only: the server notification `turn.ended` `{ workspace, conversation, turn, outcome }` (`completed`, `closed`, `stopped`; `crates/papote-core/src/turn_ended.rs`) goes to the connections watching `workspace/<slug>`, once per turn of the person's message (never a nested run) after its end is saved; a turn waiting on a card has not ended. A backend opt-in to hear them is **not built**.

**View state** (`plugin.state.get` / `plugin.state.set`, [[Backend design]]) is for views only: a backend keeps its data in `${data}`.

## Process lifecycle
- **One process per plugin per workspace**, started on demand (a tool call, a handler call, a status item on screen) through `papote-process`. With the runner, the process is the runner; for a native backend it is the power plugin's own program ([[Plugin sandbox#The runner]]).
- **Plugins start in parallel, and a step never waits in series.** Before each model call, `tools()` (`crates/papote-plugin-host/src/api.rs`) starts every idle plugin backend in a task of its own and waits, under one 20 s start timeout for all, only for those whose tool list is not known yet. A plugin's tool list is cached in the host once read and kept across restarts for the server's life, so a step offers the tools of plugins that are running or whose list is known. A plugin still starting is offered on the next step. A failed plugin offers nothing until `plugin.restart`. `warm()` starts, in parallel, the plugins that have a status handler when the workspace opens.
- **The workspace folder is optional.** `${workspace}` resolves to it; a `wasm` plugin whose grant names `${workspace}` in a workspace without a folder does not start and says to set the folder ([[Plugin sandbox#The workspace folder and the data folders]]).
- **`${data}` and `${cache}`** are per workspace and plugin: `<app data>/plugin-data/<workspace>/<plugin id>/` and `<app data>/plugin-cache/<workspace>/<plugin id>/`. Plugins in different workspaces never share state. They are not part of the dev copies.
- **One supervision crate, `papote-process`**, built on `process-wrap` (Job objects on Windows, process groups on Unix). It gives timeouts, output caps and tree kill. Every spawn goes through it; CI bans raw `std::process::Command` and `tokio::process::Command` elsewhere ([[Backend design#Crates]]).
- **Environment.** A native backend starts with an empty environment plus an allow-list (`crates/papote-plugin-host/src/native_env.rs`, `environment()` in `start.rs`): on Windows `SystemRoot`, `SystemDrive`, `windir`, `TEMP`, `TMP`, `PATH`, `PATHEXT`, `COMSPEC`; on Unix `PATH`, `HOME`, `TMPDIR`, `LANG`, `LC_*`; plus every `PAPOTE_*` variable by prefix. The host sets `PAPOTE_WORKSPACE`, `PAPOTE_PLUGIN` and, for a native backend, the proxy variables. `USERPROFILE`, `APPDATA` and `LOCALAPPDATA` are not kept. The runner process gets the same list and builds its own clean environment for its component and programs.
- **A bare program in `backend.run`** (`node`) must be declared in `permissions.programs.always`; a native backend finds it on `PATH` at spawn, not from a recorded path. Only a `native` backend has a `run`; a `wasm` backend names a `component`, and `run` without `"kind": "native"` is refused ([[Plugin manifest#3. Backend and views]]).
- **Timeouts:** 20 s to start (`initialize` and `tools/list`), 120 s per tool call, 15 s per handler call (for a view's call that asked for progress, 15 s since its last report, 10 minutes at most: [[Plugin runtime#Long handler calls]]). A late or off-protocol answer is error `-32005` (`timeout` or `protocol`). **Stop** cuts the 120 s tool call short: the engine drops it and the host sends `notifications/cancelled`. While the call's `confirm.ask` waits for the person, its 120 s clock is paused and resumes after the answer with what it had left *(built 2026-12-10, [[Plugin runtime#Asking the person]])*.
- **stderr** is kept capped (last 64 KiB, for the failure message); its first 200 lines are echoed to the server's own stderr. Each line is read through 64 KiB at most: a longer one is cut there and marked `[cut: longer than the line limit]`, and the rest of it is skipped to its newline, so a plugin writing without newlines cannot grow the server's memory. In the echo, control characters are escaped (`\r`, `\u{1b}`; tabs kept), so a plugin cannot move the cursor or recolour the server's console (`crates/papote-plugin-host/src/stderr.rs`).
- **Failure:** a plugin that cannot start or exits stays `failed` until `plugin.restart` (the shell's **Reload**); the others run on. There is no automatic restart.
- **Status items:** the core calls the item's `handler` with `{ workspace, id }` and gets a `StatusValue` (`text` cut to 80 characters, `tooltip` cut to 500, `link` dropped when over 2,048 bytes and drawn as plain text, `icon` a Lucide name or the path of the plugin's own `.svg` of at most 256 bytes, else the value is refused, `tone`; a control character (a tooltip's line breaks and tabs excepted) or a bidi control character in `text`, `tooltip` or `link` refuses the value too: `StatusValue::from_plugin` in `crates/papote-core/src/plugin/view.rs`). The plugin pushes a new value with `status.changed`. Both are published on `workspace/<slug>/plugins`; `plugin.refreshStatus` asks again. A `link` is an in-app route: `/` followed by a character other than `/` or `\`, no control character; anything else is drawn without a link (`shell/src/state/statusLink.ts`, [[URL format#Status item links]]).
- **Plugin cards:** a tool result's `_meta["papote/card"]` `{ kind, data, fallback }` becomes a card record whose body is a plugin variant with `status: null`. `data` at most **256 KiB**, `fallback` required (cut at 1,000 characters); a malformed card is dropped and the result kept ([[Plugin manifest#Cards: a tool result names one]]).
- **Views:** `plugin.view` hands the shell a module the manifest names, never another file, at most 2 MiB.

### The runner and its compile
A `wasm` plugin is started as `papote-plugin-runner`, found beside the server's executable (a clear error names the path when missing), with the start configuration as the first stdin line ([[Plugin sandbox#The runner]]). The component is compiled at add time (`crates/papote-plugin-host/src/compile.rs`): the host runs `papote-plugin-runner --compile <component> <cache>` in the background when a `wasm` plugin is added and when the server loads the added plugins. There is one compile per plugin, shared by all workspaces and reused until the component file's size or modification time changes. A start waits for a compile under way (or starts one) before it spawns the runner, so the 20 s start timeout does not cover a compile. A compile failure is the start error of that plugin and is tried again at the next start; a compile stops after 10 minutes.

### Finding plugins
The catalogue reads each plugin's `plugin.json`; a refused manifest stays in the list as `failed`, with its reason. Where plugins come from, local folders and installed versions: [[Updates and distribution#Installed plugins]] and [[Updates and distribution#Local folders]]. A plugin found does nothing in a workspace until it is added there (below).

The key of a refused manifest is `folder:<name>` (`Entry::key()` in `crates/papote-plugin-host/src/catalog.rs`, `refused_key` in `crates/papote-core/src/plugin/names.rs`). A plugin id is only lowercase letters, digits, `-` and `_` ([[Plugin manifest#2. Identity and compatibility]]), so a key with a `:` never equals one: a broken folder and a valid plugin of the same name do not share a key. The shell reads the keys of the `workspace/<slug>/plugins` topic as opaque strings and shows the folder name for a `folder:` key.

### Dev copies
Code: `crates/papote-plugin-host/src/devcopy.rs`. A plugin is never run from its own folder, so on Windows a rebuild never hits a file the running plugin holds.
- **When:** at every start and Reload, for every plugin, installed ones included (their read-only mark is cleared on the copy).
- **Where:** `<app data>/plugin-dev/<plugin id>/<pid>-<n>/`, `<pid>` being the server's process.
- **What is copied:** `plugin.json`; a `wasm` backend's component (its compiled code is cached by content, so a copy costs no compile); a native backend's program file and each argument naming a file of the plugin; the views, which the shell is then served from the copy.
- **Removed** when its process's output ends; leftovers of a crashed server are swept when a host starts.
- **Limit:** a native backend that loads more of its folder at run time (`node_modules`) will not find it in the copy.

## The idle stop
Code: `crates/papote-plugin-host/src/lifecycle.rs`, `crates/papote-core/src/conversation.rs` (`WorkspaceSettings`), `engine/settings.rs`.
- **The setting:** `WorkspaceSettings.pluginIdleMinutes`, default **10**, from 0 to 1440; **0 means never**. Changed with `settings.set` ([[Backend design#The methods]]); out of range is `-32602`.
- **The rule.** A plugin is idle while none of these is under way: a call to it (a tool call, a handler call, a status refresh, or a `slot.call` contributor call, counted from before its process starts); an open view of it in the shell; a program its runner started that has not ended. Idle time counts from when the last ended, or from the start. Messages the plugin pushes itself (`status.changed`, `view.event`) and its timers' ticks do not count.
- **`keepAlive`:** a plugin whose manifest says `backend.keepAlive: true` ([[Plugin manifest#3. Backend and views]]) is never stopped, nor, with a runner, its programs. `PluginView.keepAlive` carries it to the shell.
- **The state:** `PluginState` `stopped-idle`, distinct from `failed`. The plugin keeps its tool list and still offers it; a tool call, a handler call or a status refresh restarts it (a step's tool list does not by itself). Its status items keep their last value on the Rust side, and the shell dims them with a "not running" hint (`ui/plugins/StatusItems.tsx`).
- **Views:** `plugin.viewOpened` and `plugin.viewClosed` `{ workspace, plugin }` are held per connection. Views are released as soon as the WebSocket closes, and again after the in-flight requests finish (`crates/papote-server/src/connection.rs`; test `tests/view_release_ws.rs`). The two methods go through a lane of their own, one task per connection that answers them in the order sent, as `sub` and `unsub` do, so a close sent right after its open is never lost (test `a_close_sent_right_after_its_open_is_never_lost`).
- **Which views count:** tabs, panes and viewers; a view slot lent by a plugin and on screen (a Dashboard panel, [[Dashboard plugin]]). Status items and cards do not: they are always on screen and would keep every plugin running. A plugin's `requires` and its `slot.call` contributions are not use either.
- **Shell:** Settings › This workspace has the idle field (minutes, 0 = Never; `ui/settings/IdleStop.tsx`); the plugin list shows each plugin's state and a "keeps running" badge for `keepAlive`; the plugin settings page has a process line (`ProcessLine.tsx`). The shell counts views (`state/openViews.ts`, `viewsOpen.ts`): `plugin.viewOpened` when a plugin's first view mounts in a workspace, `plugin.viewClosed` when its last goes; after a reconnect every plugin still showing a view is opened again.

## Timers
A wasm backend runs only inside a call, so it cannot push on its own clock. A timer the runner holds makes its ticks one more message to the component. Code: `crates/papote-plugin-runner/src/timers.rs`, `serve.rs`, the WIT interface `papote:plugin/timers` (`wit/plugin.wit`); the SDK's `Outbox::every`, `Outbox::stop_timer` and `Plugin::timer` ([[Plugin SDK#The Rust crate: papote-plugin-sdk]]).

- **The import:** `timers.set(id, every-ms) -> result<_, string>` starts or changes a repeating timer, the first tick `every-ms` from now; `timers.clear(id)` stops it. Refused: an `id` that breaks the handler-name rule (a letter, then letters, digits, `_` or `.`; at most 64), a period under **50 ms**, a **17th** timer.
- **A tick** is the notification `papote/timer` `{ id }`, handed to `rpc.handle` by the runner's loop, never sent by the core. What the component pushes while handling it (`view.event`, `status.changed`) goes out at once, with the same checks (64 KiB `view.event` data, 4 MiB line, the rate limit of 60 a second with bursts of 120 per kind).
- **One lane kept:** a tick comes between the core's messages, never during a call, and the core's messages go first when both are ready. A tick due while the component is busy is delivered once when it is free; ticks never pile up. A tick is bounded by the handler limit (15 s); past it the component is started again.
- **Rate:** at most 20 ticks a second per timer, 16 timers.
- **Lifetime:** timers belong to the instance. They are cleared when the component is started again (a timeout or a trap) and end with the runner (Reload, `plugin.restart`, the idle stop). A view closing does not clear a timer.
- **The idle stop is unchanged:** a tick is not a use, and the host never sees ticks. A tick is not reported to Activity; what the plugin does during one (network, programs, files) is.
- Native backends need none of this: their process writes a notification when it likes.
- **Tests:** `crates/papote-plugin-runner/src/timers.rs`, `tests/timers.rs`, `tests/host_timers.rs`, `crates/papote-plugin-sdk/src/outbox.rs`.

## Reload
Code: `crates/papote-core/src/plugin/reload.rs`, `gateway_reload.rs`, `crates/papote-plugin-host/src/reload.rs`, `crates/papote-server/src/plugin_reload_methods.rs`.
- **`plugin.reload` `{ plugin }`**, instance-wide. `plugin` is an id, or a refused folder's `folder:<name>` key. The server reads the plugin's `plugin.json` again and replaces its catalogue entry, then, in every workspace it is added to: its process is killed and, when it was running or starting, started again at once from a new dev copy (otherwise it starts on its next call); its settings are read again under the new manifest; its view on `workspace/<slug>/plugins` is set again; and every running owner of a view slot gets `slot.changed`. Open views are carried over, so the idle stop still counts them.
- **Answer** `PluginReloadResult` `{ plugin, version, ungranted: [ { workspace, permissions } ] }`: the id and version the manifest says now, and for each workspace whose grant lacks some of what the manifest asks for, only what is new (`UngrantedPermissions`). Entries are compared as written; programs by name; secrets by id.
- **Refused, the plugin left as it was:** a manifest that no longer reads, or names another id, or an id another folder has: `-32602`. An unknown key: `-32001`. A refused folder whose manifest now reads takes its id.
- **Notification `plugin.reloaded` `{ plugin }`** goes to every connection once the reload is in force: the shell forgets the plugin's cached view sources and images in every workspace (and forgets all view sources and images on each reconnection of the socket, since a reload missed while it was down is not replayed), builds a new runtime for every `RemoteView` of that plugin (a per-plugin counter, `state/reloadCount.ts`), and its store page reads `plugin.details` again. It is not replayed after a dropped socket.
- **New permissions are asked, never assumed.** A reload never widens a grant: the plugin runs under its grant as recorded. `plugin.grantNew` `{ workspace, plugin, permissions }` is the person's confirmation in one workspace, `permissions` being that workspace's `ungranted[].permissions` as shown. Unless it is still exactly what is new, it is refused `-32002` `changed` and nothing is granted; `-32003` while another change of the workspace's plugins runs. Granted, the grant adds those entries and records the manifest's version, the component's hash and where its programs are found; the plugin is restarted so new file roots apply. Answers `{}`.
- **In the shell:** the **Reload** button of a source row, Settings › Marketplace › Advanced › Sources (`ui/settings/MarketplaceAdvanced.tsx`, `sourceReload.ts`), calls `plugin.reload` for every plugin the source lists, one after the other; a refusal does not stop the others, and the row then names "Kept as before" plugins with the server's words. When `ungranted` is not empty, `ui/settings/GrantNewDialog.tsx` draws one **Grant in <workspace>** per workspace, sending `plugin.grantNew` with exactly what is shown; until granted the plugin runs with its old grant. Strings: `state/pluginReloadStrings.ts`, rules `state/pluginReload.ts`. Tests: `shell/test/pluginReload.test.ts`.

## Plugins added per workspace
Code: `crates/papote-core/src/plugin/added.rs` (rules), `refusal.rs`, `gateway.rs` (changes), `crates/papote-plugin-host/src/added.rs` (host), `crates/papote-store-sqlite/src/schema.rs`; in the shell, `ui/cards/AddPluginCard.tsx`, `ui/settings/MarketplaceCard.tsx`, `StorePage.tsx`, `PluginChangeDialog.tsx`.

- **Record:** one `PluginGrant` `{ plugin, version, permissions, programPaths, backend, componentSha256, addedAt }` per plugin added, in the SQLite table `workspace_plugins`, in the order added. `programPaths` (name → path) is filled at add for the `programs.always` names ([[Plugin sandbox#Grants and recorded paths]]); `backend` (`wasm` or `native`) is required; `componentSha256` is set for a `wasm` plugin only, and adding one whose component cannot be read is refused. All of the manifest's `permissions` block is granted and recorded. The record is in the person's database, not the workspace folder, so a cloned repository cannot add a plugin or grant it anything ([[Threat model]]).
- **The grant pins the backend.** At start a manifest whose kind differs from the recorded one is refused ("add it again"), a `wasm` grant without a hash is refused, and a changed component hash is an update that starts under the same grant, the host logging both hashes (`added.rs`, `start.rs`).
- **Adding** grants what the manifest asks for and adds, in the same change, the plugins its `requires` names that are not added yet, requirements first. It is refused when the plugin is already added, a requirement is not found, its version is outside the range or unreadable, or a contribution of a plugin concerned declares `conflicts` with another added or planned.
- **Only a confirmed plan is added.** `PluginGateway::add(ws, plugin, shown: &AddPlan)` is the only way to add: `shown` is what the person confirmed (`plugin.addPlan`'s answer, or an `add-plugin` card's `data.shown_plan()`). The plan is worked out again from the manifests and compared field by field; any difference, an empty plan or another plugin's plan is refused with `changed` and nothing is written. What is granted is always the manifests', never the plan's.
- **Removing** is refused while another added plugin `requires` it (`added::required_by`, also `PluginView.requiredBy`). An added plugin no longer found can always be removed. Removing stops its process in that workspace at once.
- **One change at a time** per workspace: a second one meanwhile is refused (`-32003`), not queued.
- **Order of writes:** the store first, then the host; a crash between the two is mended at the next start, when the server tells the host each workspace's list (`PluginGateway::load`, before serving).
- **In the host:** a plugin not added to a workspace has no slot there. It never starts, offers no tools, takes no `plugin.call` (`-32001`, `data.reason` `not-added`) and draws nothing. Its view on `workspace/<slug>/plugins` keeps its identity, with `added: null` and empty `tabs`, `status` and `cards` ([[Backend design#The methods]]). Each add or remove sets again the view of every plugin whose grant changed and of each plugin those require.
- **New workspace:** no plugin is added, the demo plugin included. There is no always-on set.
- **In the shell:** the `add-plugin` card in a conversation ([[Core tools and cards]]); **Add** and **Remove** on Settings › Marketplace cards and the store page, each through a confirmation dialog showing `plugin.addPlan` with every plugin it would add, requirements first, and its grants (`ui/plugins/GrantList.tsx`). When the plugin of the open tab is removed, the workspace goes to its first tab and keeps the open conversation.
- **The workspace's Plugins page** is Settings › Marketplace with `?show=added`: `/settings/marketplace?ws=<ws>&show=added` lists only the plugins added to `<ws>`, with the same cards, search, chips, sort, store page and **Add**/**Remove**. It reads the same `workspace/<slug>/plugins` snapshot, whose `PluginView.added` says what the workspace has. `/w/<ws>/plugins` and `/w/<ws>/plugins/catalogue` are a `redirect` route (`parseRoute`, `shell/src/state/routes.ts`) the app replaces with the filtered Marketplace. The filter travels with `q` through `marketplaceHref`, `storeHref`, `settingsRouteHref` and `settingsScopeHref`, and is read by `showAddedParam` (`state/router.ts`). The palette's "Show this workspace's plugins" reaches it. Test: `shell/test/workspacePluginsRoute.test.ts`.

## Programs
- `permissions.programs.always` (`"git>=2.40"`; syntax in [[Plugin manifest#7. Permissions]]): the core finds them on the `PATH` when the plugin is added, checks the version, records the path in the grant (`PluginGrant.programPaths`), and shows the list. **Detect again** refreshes the paths; the runner's start configuration reads its program paths from the grant ([[Plugin sandbox#Grants and recorded paths]]).
- **Detected per workspace:** a plugin whose programs depend on the project lists candidates in `permissions.programs.detect`. At add time the core detects which the workspace uses (`package.json` → node, pnpm; `Cargo.toml` → cargo); the add card grants only those. A program needed later asks with a small grant card.
- **Running them:** the runner runs a granted program by name, as the person, on every OS, in a clean environment, and the add card says "can run commands as you". Grants, the environment, the proxy credential and a missing program: [[Plugin sandbox#Programs]].

## Network
No direct network for plugin code. A component has no network of its own; the runner's host serves `wasi:http` and `wasi:sockets` after checking each request against the allowlist below, and reports it to the core, which logs and counts it ([[Plugin sandbox#Host interfaces]]). The proxy inside the core (HTTP and SOCKS5, `papote-proxy`) serves the programs a plugin runs and gives a native backend advisory proxy variables, with a credential issued per plugin start ([[Plugin sandbox#The proxy and its credential]]). Activity and usage counts: [[Plugin sandbox#Usage counts]], [[App shell and workspace#The Activity pane]]. The component's own DNS lookups are not checked.

Allowlist from `permissions.network` ([[Plugin manifest#7. Permissions]]), checked by the runner for plugin code and by the proxy for programs:

| Grant | Allows |
|---|---|
| `https://host` | `host:443`, plain proxy requests and `CONNECT host:443` (so `https://registry.npmjs.org` suffices for `pnpm install`) |
| `tcp://host:port` | Non-HTTP traffic (database, SSH): `wasi:sockets` for plugin code, SOCKS5 through the proxy for programs |

## What the runner enforces
The whole design is [[Plugin sandbox]]; in short:
- **Files:** only the pre-opened directories, exactly the granted roots. No grant may reach Papote's app data or the compiled code, except the plugin's own `${data}` and `${cache}`; a granted folder that is missing, or a root the OS cannot use, fails the start ([[Plugin sandbox#Which file roots are allowed]]).
- **Answers:** the runner checks the component's answer to each request (a JSON object, the request's `id`, exactly one of result and error); otherwise the call ends `-32005` with reason `protocol` and the component is kept.
- **Programs** run as the person, outside any sandbox, through the broker's checks ([[Plugin sandbox#Programs]]).
- **Limits:** memory (256 MiB) and call timeouts in the runner, process count and tree kill from `papote-process` ([[Plugin sandbox#Limits]]).
- **Large permissions** are shown as such ([[Plugin sandbox#Large permissions]]); a native backend exists only in a power plugin, confirmed by the person before it is added ([[Agent–user interaction#Approval]]).

## Views: code in a worker, drawn by the app shell
- A view runs in a **Web Worker**: no page access, no session token, network limited by the shell's security policy. It also loses its network and shared storage altogether: its Blob module first imports the prelude `/view-prelude.js`, served by the app (`shell/public/view-prelude.js`), which removes `fetch`, `XMLHttpRequest`, `WebSocket`, `WebSocketStream`, `EventSource`, `WebTransport`, the Direct Sockets classes (`TCPSocket`, `UDPSocket`, `TCPServerSocket`), `indexedDB`, `caches`, `BroadcastChannel`, `cookieStore`, Chromium's `webkitRequestFileSystem` and `webkitResolveLocalFileSystemURL` families, `navigator.storage`, `.storageBuckets`, `.locks`, `.serviceWorker`, `.usb`, `.hid`, `.serial`, and **every global of the worker or its prototypes whose name matches `/socket|transport/i`**, before the view's code runs, and stops the view from starting if one is left. It is a deny-list, not an allow-list of constructors, because every WebView2 update would then fail every view; the pattern is what catches a connection API added later. A customisation's views run the same way ([[Customisation]]).
- The worker builds a tree of library components and sends it to the shell, which draws it; clicks and input return as messages.
- **The shell draws everything:** popovers stay on top, Ctrl K and focus work, tokens and provenance colours hold.
- **A loop or crash costs only its slot:** the shell stops the worker and shows that the plugin failed, with **Reload** ([[Frontend performance principles]]). So does **a throw while drawing the view's tree** (a prop no reader caught): `RemoteView` wraps the tree in an error boundary, the worker is stopped as for a crash, and the slot shows "The view could not be drawn: …" with the reason and **Reload**.
- Each interaction costs one message round trip: fine for UI, not animation.
- **The message format is Papote's own contract**, versioned with `api`, Remote DOM first; shell in SolidJS; views in React, Solid or plain JS. Details: [[Remote rendering]].

### What a view can draw
- **Library components**, including rich widgets: the code editor and diff, the log view (`ui-log`, [[Log widget]]), Markdown ([[Widgets]], [[Remote rendering#Rich widgets]]). Each declares extension points other plugins fill; a new widget kind arrives with a Papote release, the library being part of the versioned contract ([[Updates and distribution#Papote updates]]).
- **A sandboxed iframe** for pages Papote does not draw. It needs `permissions.embed` origins ([[Plugin manifest#7. Permissions]]); popovers stay inside the frame.

## Slots that plugins offer
- A view can hold a slot (e.g. the popover a gutter marker opens, `files.editor.gutter`) with the context it chooses to pass, such as the open file.
- The shell runs each contributor's view in its own worker and draws it in place; the owner never sees its code or tree. Not inside an iframe: the shell cannot draw into a frame it does not control.
- A `ui-slot` in the owner's view runs one named `contribution` (`<plugin>.<id>`) from that plugin's `slotViews`, and the lent view may write its own settings back to the owner (`saveConfig`, the `config` message); a *many* slot is not drawn whole by one `ui-slot` ([[Remote rendering#Hosting a lent view, and the editable grid]]).
- **Many extensions are data, not views:** a language plugin's backend supplies diagnostics, hover text, completions and "go to definition" and the library's editor displays them ([[Code editor widget#Extension points]]).

## When several plugins fill one slot
The owner declares the kind under `offer` ([[Plugin manifest#5. Offering a slot]]):

| Kind | Behaviour | Examples |
|---|---|---|
| **Many** | All shown, merged, ordered by priority then the order added | Diagnostics, gutter icons, panes, cards |
| **One** | One active, by priority; the `by` field of `args` picks among contributors | Formatter per language, "Open with…" |
| **Chain** | Each runs on the previous output; order from *before / after*, then priority | Transforms on save, filters on tool output |
| **Menu** | Entries merged into a menu | |

- Each contribution (not the plugin) may declare `priority`, `before`, `after`, `conflicts`.
- Run-time overlaps in a *many* slot (two underlines on one word) are merged by the library component: styles stacked, sorted by priority, both messages on hover.

### `slot.call`
An owner such as Files calls its contributors through the core, with one request, never plugin to plugin: the core already checks permissions on every call ([[Plugin isolation]]), and a slot is a narrow, declared channel. Code: `crates/papote-core/src/plugin/{offer,slot_call,slot_plan}.rs` (the rules, pure), `crates/papote-plugin-host/src/{slot_calls,requests}.rs`, `crates/papote-plugin-runner/wit/plugin.wit`. Types in `bindings/`: `SlotCallParams`, `SlotCallAnswer`, `SlotCallResult`, `SlotCallStep`, `SlotCallError`, `OfferEntry`, `SlotKind`, `SlotAccepts`, `ContextType`. The editor widget never calls contributors: it calls the placing plugin (`<source>.extend`), which calls `slot.call` ([[Code editor widget#Extension points]]).

```json
{ "method": "slot.call", "params": { "slot": "files.save.transform", "args": { "path": "a.ts", "text": "…" } } }
```
Answer `SlotCallAnswer` `{ results, steps?, result?, errors }`: `results` are `{ plugin, contribution, priority, result }`, `errors` are `{ plugin, contribution, code, message }`.

- **`offer` is read strictly:** `kind` (`many`, `one`, `chain`, `menu`) required; `accepts` (`view`, `data`) required, except on a `menu`, which refuses it; `context` maps a field to `string`, `bool`, `number`, `integer`, `object` or `array`; `by` only on `one` and `chain`, naming a `string` field of `context`. A slot name is segments of lowercase letters, digits, `-` and `_` joined by `.`, at most 128 characters. An unknown key or value refuses the manifest.
- **The request** `slot.call` `{ slot, args, live? }` comes from a native backend on stdio, or from a wasm component through the WIT interface `papote:plugin/slots`, `call(params: string) -> result<string, string>` (JSON text; the error is the message alone). The package stays `papote:plugin@0.1.0`. The caller is the process's own plugin, fixed at start.
- **Refused whole, nothing called:** a slot whose id does not start with `<caller id>.` or a name the caller does not offer (`-32001`); a `view` or `menu` slot, params other than `slot`, `args`, `live`, `args` over **2 MiB** serialized, or `args` lacking a `context` field or holding one of the wrong type (`-32602`). Extra fields in `args` are passed on.
- **Which contributors:** the plugins added to the workspace, in the order added, with entries under the slot's id in their `contribute`. The owner's own entries are never called (its backend is inside the call and would wait on itself). Entries are read leniently at call time: an entry without a valid `handler`, with a `for` or `when` that cannot be read, or whose plugin has no backend is one of `errors` (`-32602`); the others stand.
  - `live: true` calls only entries that say `"live": true`; without it, every entry.
  - `for`, on a slot with `by`: an entry whose `for` lists values is called only when `args[by]` is one of them; an entry without `for` serves every value.
  - `when` is judged by the core: `setting` against the contributor's resolved settings, `workspaceHas` against the workspace folder. `file` is the shell's fact, so an entry with it is one of `errors`; `context` is refused.
- **Order:** `priority` (integer, 0 when absent), higher first; ties in the order the plugins were added, then the manifest's. `one`: the first of that order serving the `by` value; none, an empty answer. `chain`: `before` and `after` win over priority; a cycle keeps the priority order.
- **`many`:** all called in parallel under the handler timeout; an error or timeout of one is in `errors`, the others stand. **`one`:** only the first contributor serving the `by` value. **`chain`:** one after another; `args` of the first call is the owner's, each next gets the previous `result` as `args`; a step's result must be an object carrying the slot's `context` fields, else the chain stops there. A contributor that errors stops the chain and the answer names it; the answer holds the final `result` (the owner's `args` when none ran) and the `steps` that ran.
- **What a contributor gets:** `{ workspace, slot, args }`, no caller identity beyond the owner id.
- **Error codes:** the contributor's own; `-32005` for a timeout, a failed start or an answer refused; `-32001` for a plugin not found; `-32602` for an entry left out.
- **Limits:** one contributor's result at most **1 MiB** serialized, all of an answer's results at most **3 MiB** (the owner's channel carries 4 MiB); past them that contributor's result is an error.
- **Time:** each contributor's call has the handler timeout (15 s), is started on demand and queued behind its other messages; the whole `slot.call` ends within **10 s** of the request (two thirds of the handler timeout), so the owner, itself inside a 15 s call, can use the answer. A contributor still running then is a `-32005` in `errors`; a chain stops there.
- **Cycle:** a contributor that itself calls a slot whose contributors include the plugin calling it waits on that plugin until the deadline.
- Tests: `crates/papote-core/src/plugin/{offer.rs,slot_call_tests.rs}`, `crates/papote-plugin-host/tests/slot_calls.rs`, the runner's `tests/host_broker.rs`.

### `slot.list` and `slot.changed`
A view slot's owner learns who fills it. The shapes are on [[Dashboard plugin]]. Code: `crates/papote-core/src/plugin/{offer,slot_view,slot_list}.rs`, `crates/papote-plugin-host/src/slot_lists.rs`. Types in `bindings/`: `EntryType`, `SlotViewEntry`, `PluginView`, `SlotListParams`, `SlotListAnswer`, `SlotContribution`, `SlotUnavailable`, `SlotUnavailableReason`, `SlotEntryError`, `SlotChangedParams`, `SlotPlugin`, `SlotWithheld`, `SlotWithheldReason`.

- **`offer.<name>.entry`** (on a `view` slot only): the fields a contribution may carry beyond `id`, `title`, `icon`, `view`, `when`, `priority`, each a type of `context`'s list or a list of them. A name every contribution has (`id`, `title`, `icon`, `view`, `when`, `priority`, `before`, `after`, `conflicts`, `handler`, `for`, `live`), an empty list or a type twice refuses the manifest ([[Plugin manifest#5. Offering a slot]]).
- **A contribution to another plugin's slot** is kept as written, but a `view` in it must be a valid view path (a `.js` or `.mjs` module) and is declared: the catalog checks its file exists and `plugin.view` serves it. An unserved core slot (`shell.widget`) is not checked.
- **Each plugin's view** on `workspace/<slug>/plugins` carries `slotViews`, `[ { slot, id, title?, icon?, view } ]`: its entries to view slots that a plugin found offers; empty when not added.
- **`slot.list` `{ slot }`** is refused as `slot.call` is when the caller does not own or offer the slot (`-32001`); `-32602` for a `data` slot, a menu, or other params. Answer `{ contributions, unavailable, errors, plugins, withheld }`: the entries of the plugins added, read leniently against the offer, `when` judged as for `slot.call` (`file` and `context` are `errors`), by priority then the order added then the manifest's; the owner's own entries are listed (nothing is called); a plugin whose backend has failed is under `unavailable` (`reason: "failed"` and its error); `plugins` is every plugin added `{ id, name }` in the order added, whether it lends to the slot or not; `withheld` the well-formed entries whose `when` is false, `{ plugin, id, reason: "when" }`. No time limit: nothing is called.
- **`slot.changed` `{ slot }`** goes to the owner's running process when a plugin is added or removed, or its order changes (every running owner of a view slot is told), when its grant changes, when it enters or leaves the failed state, when its settings change, or when the workspace's folder changes. A plugin is not told about itself.
- **Wasm:** `papote:plugin/slots` also has `contributions(params: string) -> result<string, string>` (`list` is a WIT keyword). `slot.changed` reaches a component through `rpc.handle`.
- Tests: `slot_list_tests.rs`, `slot_view_tests.rs`, `offer.rs`, `crates/papote-plugin-host/tests/slot_lists.rs`, the runner's `tests/host_broker.rs`.
