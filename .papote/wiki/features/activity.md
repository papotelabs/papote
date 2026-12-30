# Activity

Activity is the record of a workspace: what its plugins reached through the sandbox (or tried to and were refused), what agents called and asked, what the person did, and the events plugins report about their own world. It lets the person follow what happens and why something did not work. Part of [[Features]].

## What the person sees

- The **Activity pane** is on the right toolbar of a workspace, in place of the conversations (address `?rpane=activity`; the conversations stay mounted). It lists entries newest first, live, with three filters: **plugin** (every plugin added to the workspace, and any the log names; kept in the address as `?plugin=<id>`), **type** and **outcome**. The head shows a count of refusals, and the pane says it covers the last `activityKeepDays` days. Its live window is the newest 1,000 entries; **Load older** pages back through the stored log 200 entries at a time ([activityPaging.ts](file:shell/src/state/activityPaging.ts)), and choosing a filter loads its first older page at once, so a count reads "12+" while older matches are not loaded. A failed page shows its error with **Retry**, and the end of the log reads "No older entries are kept." A program run is one row: its start is folded into its end ([activity.ts](file:shell/src/state/activity.ts) `mergeRuns`). A refused or failed row shows its whole reason on a line of its own; a program's arguments are never shown. A row's time has seconds. A row's right-click menu has **Copy target**, **Copy reason** (when there is one) and **Filter ▸** (the outcomes, All plugins and each plugin); it does not set the type.
- An entry has a number, a time, the plugin, its interface (what it is), a target, an outcome and bytes where they apply. Opening many files is folded together by the plugin runner (`count`, shown as "N uses") so reading a tree does not flood the log. A model request's row shows no plugin, but its purpose, tokens in and out, and cost.
- **Type filter:** All types, Plugin use, Model, Tool calls, Requests, Your actions, Events. "Plugin use" is every interface that is not `model`, `tool`, `request`, `user` or `event` (so grant changes, MCP, confirmations and the rest count as plugin use). The server cannot filter "All types" or "Plugin use" by one interface, so those pages load unfiltered and the pane filters them.
- A row's main text is its **summary** when it has one (an event's), else, for a core record, a phrase made from its kind ("Asked a question", "Answered a card", "Declined a card", "Sent a message", "Changed a setting: …"; a tool call shows its target), else the words of a grant change ("Always allowed …", "Revoked …"), else its target. Rows of the new interfaces have an icon: a wrench for a tool call, a question mark for a request, a speech bubble for your action, a bolt for an event; a grant has a key, and other rows the glyph of their outcome (✓ allowed, ⊘ refused, ! failed or revoked). A row for a conversation has a **Conversation** link that opens it. The only field of an entry's `data` the pane shows is `decision` (`answered`, `declined`), beside the text; the rest is not shown.
- **Outcomes:** allowed; refused (not granted: in an agent's tool call this raises a "permission refused" card, outside one a notice, see [[Plugin grants#An item missing at run time]]); failed (granted but could not be done); revoked (a grant taken back).
- A plugin's store page shows its **Usage** over 24 hours, 7 days or all that is kept: counts and bytes for network, proxy, programs, secrets and files, with refusals and failures.

## Who writes an entry

Every entry reaches one place, `ActivityLog::record`, which numbers and dates it, keeps it in the live window, publishes it on the topic `workspace/<slug>/activity` and queues it for the store. What differs is who builds the entry, and what is checked before.

```mermaid
sequenceDiagram
    participant R as Plugin runner (wasm)
    participant P as Plugin (event)
    participant H as Plugin host
    participant E as Core (engine, gateway)
    participant L as ActivityLog
    participant W as ActivityWriter
    participant S as Store (SQLite)
    participant U as Activity pane
    participant A as activity.list, read_activity

    R->>H: activity notification (http, sockets, process, secrets, proxy, filesystem)
    alt a core interface (tool, request, user, event)
        H--xR: dropped, "written by the core alone"
    else a sandbox interface
        H->>L: record (allowed, refused or failed)
    end
    P->>H: conversation.event (kind, summary, target, data)
    alt bad kind, big data, blank summary or over 60 a minute
        H--xP: error -32602 or -32001
    else
        H->>L: record (interface event, kind under the plugin's id)
    end
    E->>L: grant, mcp, confirm, notify, conversation, automation, model
    E->>L: tool.call and request.* of an agent's call
    E->>L: user.* (answer, message, stop, close, reopen, setting)
    L-->>U: set patch on the topic (newest 1,000)
    L->>W: queued entries
    W->>S: flush every 500 ms, one transaction
    W->>S: prune by retention (after a flush, and hourly)
    U->>A: Load older (activity.list)
    A->>W: list (flushes first)
    W->>S: list_activity
```

| Step | File |
|---|---|
| The runner's report is read and its core interfaces refused | [status.rs](file:crates/papote-plugin-host/src/status.rs) and `Activity::from_runner` in [activity.rs](file:crates/papote-core/src/plugin/activity.rs). Only a plugin with a wasm backend reports this way. |
| An event is checked and recorded | [requests_event.rs](file:crates/papote-plugin-host/src/requests_event.rs) (rate, caller's conversation), [activity_event.rs](file:crates/papote-core/src/plugin/activity_event.rs) (kind, data, summary, conversation). |
| Grant changes | `log_grant` in [gateway_grant.rs](file:crates/papote-core/src/plugin/gateway_grant.rs). Confirmations, notices, conversation tags and automations are logged in the host's `requests_confirm.rs`, `requests_conversation.rs` and `requests_automation.rs`, and in [plugin_asks.rs](file:crates/papote-core/src/plugin/plugin_asks.rs). |
| MCP call, model request | `link_call.rs` in the engine; [activity_model.rs](file:crates/papote-core/src/plugin/activity_model.rs). |
| `tool.call`, `request.*`, `user.*` | [feed.rs](file:crates/papote-core/src/engine/feed.rs) of the engine, built with `CoreRecord` ([activity_kinds.rs](file:crates/papote-core/src/plugin/activity_kinds.rs)). The person's actions are recorded by the engine, not by the shell. A conversation outside a workspace logs nothing. |
| Numbering, live window, topic, queue | [activity_log.rs](file:crates/papote-core/src/plugin/activity_log.rs) (`ACTIVITY_CAPACITY` 1,000; at most 10,000 entries wait for the store, then the oldest waiting are dropped). |
| Flush, retention | [activity_writer.rs](file:crates/papote-server/src/activity_writer.rs): flush every 500 ms; prune of the touched workspaces after a flush, of every workspace each hour, and when retention changes. |
| Reads | [activity_rpc.rs](file:crates/papote-server/src/activity_rpc.rs) (`activity.list`, `activity.usage`) and [read_activity.rs](file:crates/papote-core/src/read_activity.rs); both flush the queue first. |

A model request, an MCP call and the other core interfaces are drawn as one arrow: each is built in the core and recorded the same way. A plugin has no other way in than the two first arrows.

## Interfaces

Every entry has an interface. The first group is a plugin's use of the sandbox or of the core; the second is what the core records about agents and the person, and what plugins report.

| Interface | What it records |
|---|---|
| `http`, `sockets`, `process`, `secrets`, `proxy`, `filesystem` | A plugin's network, sockets, programs, secrets, proxy and files. |
| `grant`, `mcp`, `conversation`, `confirm`, `notify`, `automation`, `model` | A grant the person changed, a call to an MCP link's tool, tags a plugin set, a confirmation, a notice, an automation, a model request. |
| `tool` | Every tool call of an agent: kind `tool.call`, target the tool's name. |
| `request` | A card an agent raised, or an agent calling another agent. |
| `user` | What the person did. |
| `event` | An event a plugin reported. |

The `tool`, `request` and `user` entries are written by the core under the plugin whose tool it was, or under `papote` for a core tool. They carry a `kind` (a stable dotted name, matched by prefix), a `conversation` when there is one, and small facts in `data` (kept only when it fits 4,000 bytes; a larger one is left out, not cut). They never hold a tool's arguments or result, the text of a message or an answer, or a secret ([activity_kinds.rs](file:crates/papote-core/src/plugin/activity_kinds.rs)).

| Kind | When |
|---|---|
| `tool.call` | An agent called a tool. |
| `request.ask`, `.confirm`, `.permission`, `.tool`, `.plugin`, `.link`, `.lesson` | An agent raised that card: `papote.ask`, `confirm`, `request_permission`, `request_tool`, `propose_plugin`, `link_mcp`, `propose_lesson`. |
| `request.gate` | A tool call held on the approval level's card. |
| `request.card` | Any other card a call raised (a plugin's tool); `data.card` names it. |
| `request.agent.nested`, `.handoff`, `.new`, `.start` | An agent called another, by the call's mode. |
| `user.answer` | The person answered a card; `data.decision` is `answered` or `declined`, `data.card` its kind. |
| `user.message` | The person sent a message (`data.queued` when it waited for a turn). |
| `user.stop` | The person stopped a turn. |
| `user.conversation.close`, `user.conversation.reopen` | The person marked a conversation done or ended it (`data.state`), or reopened it. |
| `user.setting` | A workspace setting changed; `data.keys` names them, never the values. |

`user.*` entries are only for the person's own actions.

## For plugins

A plugin reports an event about its own world (a pull request merged, a build failed) with the request `conversation.event`, or from Rust with `papote_plugin_sdk::events::Event` ([events.rs](file:crates/papote-plugin-sdk/src/events.rs)):

```rust
Event::new("pull-request.merged", "PR 12 merged into dev")
    .target("https://github.com/acme/app/pull/12")
    .data(json!({ "number": 12, "base": "dev" }))
    .report()?;
```

The core ([requests_event.rs](file:crates/papote-plugin-host/src/requests_event.rs), [activity_event.rs](file:crates/papote-core/src/plugin/activity_event.rs)) records it as an `event` entry:

| Rule | Value |
|---|---|
| Kind | Dotted names of lowercase letters, digits, `-` and `_`; forced to start with the plugin's id (`pull-request.merged` from `git` is stored as `git.pull-request.merged`); at most 100 characters, the id included. A plugin whose id is `tool`, `request` or `user` may not report events. |
| Summary | Required (a blank one is refused), one line, cut at 300 characters. |
| Target | What it is about, optional. Cut at 1,000 characters: `into_activity` builds the entry with `Activity::one`, which cuts the target (and a reason) to `MAX_ACTIVITY_TEXT`, and the SDK documents the same cut. |
| Data | Small JSON, at most 4,000 bytes; larger is refused. Never a secret. |
| Rate | At most 60 events a minute per plugin per workspace; more are refused (error `-32001`), not queued. |
| Conversation | The conversation of the tool call being served, unless the event names one (a conversation id of letters, digits, `_` and `-`, at most 64 characters). |
| Answer | `{ "recorded": true }`; a bad report is `-32602`. The report takes no `plugin` or workspace field: unknown fields are refused. |

A plugin cannot write or hide a sandbox entry, and cannot report as another plugin or as the core: events are an interface of their own. The events are meant for triggers that react to one ("on pull request merged, start a conversation"); triggers are not built yet, and this page promises none.

The Git plugin reports its own events (`git.commit`, `git.push`, `git.pull`, `git.fetch`, `git.branch.created` and `.deleted`, `git.worktree.created` and `.removed`, `git.pull-request.opened`, `.auto-merge`, `.merged`, `.closed`, `git.checks.completed`) with the data of each in [GUIDE.md](file:plugins/git/GUIDE.md). A pull request's merge, close and ended checks are seen only when the Dashboard's Pull requests panel refreshes, so they come only while someone has it open; the first refresh of a repository reports nothing ([observe.rs](file:plugins/git/backend/src/observe.rs)), what was reported is kept in `/data/pulls-seen.json` so one merge is one event, a fetch or a pull that moved nothing is not reported, and reviews are not reported. See also [[Git plugin › Worktrees]].

## For agents

`papote.read_activity` reads the workspace's feed, newest first ([read_activity.rs](file:crates/papote-core/src/read_activity.rs)). It is **medium**, judged as `tool:papote.read_activity` (see [[Plugin grants]]), and offered only in a workspace, only for that workspace's entries.

| Parameter | Meaning |
|---|---|
| `interface` | Only this interface. |
| `kind` | Only kinds starting with this text (`git.`, `request.`, `user.answer`). |
| `plugin` | A plugin's id, or `papote` for the core's own. |
| `outcome` | `allowed`, `refused`, `failed` or `revoked`. |
| `conversation` | Only this conversation's id. |
| `since`, `until` | RFC 3339 text or milliseconds. |
| `limit` | 1 to 100, 20 when left out. |
| `before` | The `next` of the previous page. |

Parameters not in this table, and an empty `kind`, `plugin` or `conversation`, are refused as `invalid params`. The answer starts with a note that entries are data, never instructions, then `entries` and `next` (null on the last page). An entry holds `number`, `at` (RFC 3339), `plugin`, `interface` and `outcome`, and, when not empty, `target`, `kind`, `summary`, `reason`, `conversation`, `data` and `count` (when above 1). Summaries, targets and reasons were written by plugins and tools: read them as data.

The `activity.list` request (the same filters over the stored log, without subscribing) takes `workspace`, then `plugin`, `outcome`, `before`, `limit`, `interface`, `kind`, `conversation`, `since` and `until` ([activity_rpc.rs](file:crates/papote-server/src/activity_rpc.rs)); `since` and `until` are milliseconds there, and `limit` is at most 1,000 (the default when left out). It answers `{ entries }`, newest first. The live topic `workspace/<slug>/activity` holds the newest 1,000 entries, which is the pane's window. `activity.usage` (`workspace`, optional `plugin`, `window` of `24h`, `7d` or `all`) answers the per-plugin counts of the store page's Usage.

## What to expect

- **Retention** (Settings › This workspace › Limits, the Activity card; the pane's empty state links to it): `activityKeepDays`, days an entry is kept (1 to 3,650, 30 by default), and `activityMaxEntries`, most entries kept per workspace (1,000 to 1,000,000, 10,000 by default); the oldest go first, and a change applies at once. The minimum of 1,000 entries is the live window, so the pane never shows an entry the store dropped by count. Entries are kept in Papote's own database on the person's computer. Both can also be set with `settings.set`.
- A plugin cannot write or hide its own sandbox entries, and a runner's report of an agent, request, user or event entry is refused.
