# Claude plugin

The Claude plugin (`claude`) shows what the person's Claude subscription and the Claude Code CLI are doing on this machine: whether `claude` is installed and signed in, how much of the plan's quota is used and when it resets, and whether Claude's services are up. It is for a person who chats through the [[Claude Code provider]] and wants to see, on a tab or on the [[Dashboard plugin]], why a turn was slow or refused.

The core already runs Claude Code as a provider, so the plugin reads what the core knows (through the request `claude.status`) instead of reading the CLI's files. It reads no credential and no file, and runs no program. It lives at `plugins/claude/`: a `wasm` backend in Rust (`backend/src/{lib,plugin,service_status}.rs`) and two TypeScript views (`views/claude.ts`, `views/panel.ts`).

What it leaves out, on purpose: the account name and email (they are in `~/.claude.json`, which no grant reaches), and Claude Code's agents, skills, `CLAUDE.md` and memory. Papote's conversations do not use them: the provider runs `claude` with `--setting-sources ""`, `CLAUDE_CODE_DISABLE_CLAUDE_MDS=1`, `CLAUDE_CODE_DISABLE_AUTO_MEMORY=1` and `--disable-slash-commands` ([[Claude Code provider]]). Papote's own equivalents are `.papote/agents/*.md` and `.papote/instructions.md`.

## The core request: `claude.status`
A plugin cannot otherwise ask the core for the provider's data: besides `settings.get` and `secret.read` (runner only) the host answers only `slot.call` and `slot.list` (and `processes.owners`, a native backend's), and anything else `-32601` (`crates/papote-plugin-host/src/requests.rs`, [[Plugin sandbox]]). `claude.status` is one more read-only request.

| | |
|---|---|
| **Name** | `claude.status` (the constant `CLAUDE_STATUS` beside `SETTINGS_GET`, `SECRET_READ`, `SLOT_CALL`, `SLOT_LIST`) |
| **Asked by** | A `wasm` plugin's runner only, through a WIT import. A native plugin's request table (`requests::native`) answers `-32601` |
| **Params** | `{ "refresh"?: boolean }`, default `false`. `false` runs nothing: it answers what the core already holds. `true` first runs the provider **Detect** (`ProviderAdmin::detect`, which joins a Detect already running; two `claude` runs of 5 s at most each) and answers its result. A refresh runs at most every 10 s (`REFRESH_EVERY`): one asked sooner after the last answers what that one found, and refreshes asked at the same time share one run (the first holds the lock while it detects). No params (`null`) reads as `{}`. Params that are not an object, or a `refresh` that is not a boolean, are `-32602` |
| **Gate** | None: no permission and no manifest key, as `settings.get` has none. The answer holds no credential: percentages, reset times, the `claude` path and version. The path usually contains the person's user name |
| **Errors** | `-32001` (the core's "not available", `REFUSED` in `requests.rs`) when the core is stopping or the detection could not be applied (`AdminError::Store` or `Build`). The component receives the message only, never the code |

Answer: JSON, camelCase as `PlanUsage` is (`#[serde(rename_all = "camelCase")]`). Times are the core's `Timestamp`, milliseconds since the Unix epoch, except `resetsAt`, which stays in Unix **seconds** as `PlanWindow` has it.

```json
{
  "cli": {
    "found": true,
    "path": "C:\\Users\\me\\.local\\bin\\claude.exe",
    "version": "2.1.319",
    "signedIn": true,
    "signInMethod": "claude.ai",
    "subscription": "max",
    "problem": null,
    "configDir": null,
    "detectedAt": 1763730000000
  },
  "plan": {
    "reportedAt": 1763731200000,
    "status": "allowed",
    "limitType": "five_hour",
    "resetsAt": 1763748600,
    "fiveHour": { "utilization": 0.53, "resetsAt": 1763748600 },
    "sevenDay": { "utilization": 0.15, "resetsAt": 1764200000 },
    "usingOverage": false
  }
}
```

| Field | From | Meaning |
|---|---|---|
| `cli.found` | `ClaudeCheck.path` | `false` when no `claude` was found; then `path`, `version`, `signInMethod` and `subscription` are `null` |
| `cli.path`, `cli.version` | `ClaudeCheck.path`, `.version` | The path the provider runs and the version `--version` printed |
| `cli.signedIn`, `cli.signInMethod` | `ClaudeCheck.sign_in` | `signInMethod` is the `authMethod` of `claude auth status` |
| `cli.subscription` | `subscriptionType` of `claude auth status`, kept on `ClaudeCheck` by `detect.rs` (blank is `null`) | The plan name (`max`). *Unconfirmed against a real CLI*: the only source in the repository is the fixture in `detect.rs`'s tests |
| `cli.problem` | `ClaudeCheck.problem` | Why it is not usable, in a few words (`not signed in`, `is older than 2.1.319`), or `null` |
| `cli.configDir` | the core process's `CLAUDE_CONFIG_DIR` (blank is `null`) | The value the provider's own runs inherit (`allowed_env`, `command.rs`). Said even when no `claude` is found |
| `cli.detectedAt` | `ProviderAdmin` state (`detected_at`) | When the last Detect finished. Typed `Timestamp \| null`; the sidecar always has one, since its start runs a Detect |
| `plan` | the conversation's `outsideSession.plan` with the latest `reportedAt` | `PlanUsage` as it is. The rest is the stream's `rate_limit_event`: `utilization` is 0 to 1 |
| `plan.reportedAt` | `PlanUsage.reported_at` | When the core saved the report. Optional in the type (`reportedAt?: Timestamp` in `bindings/PlanUsage.ts`), always set in a `claude.status` answer. The engine sets it from its clock when it saves `SegmentEvent::Plan` |
| `plan.models` | `PlanUsage.models` | One window per `seven_day_<model>` of the CLI's `unifiedWindows` (`fable` for `seven_day_fable`), except the suffixes that are not a model (`overage_included`, any starting with `overage`). *Unconfirmed*: no recorded report has a model's window, and the key name follows the usage endpoint's `seven_day_opus` |
| `plan.sevenDayOverage` | `PlanUsage.seven_day_overage` | The CLI's `seven_day_overage_included`: the seven-day window counting paid extra usage, drawn as "Seven days, with extra usage" in the tab (not in the one-column panel). A report saved before the field existed holds it as `models.overage_included`; `PlanUsage::fill_from` and the tab's `meters()` both move it out of `models` |

**Which plan.** The report of the conversation whose `plan.reportedAt` is the latest, across every conversation of every workspace: the quota belongs to the person's account. The answer carries no conversation id, title or workspace. A report saved before `reportedAt` existed dates from its conversation's `updatedAt`, so one saved before the field existed in a conversation touched later can win over a newer report. `Store::all_conversations` reads headers only and leaves out conversations pending deletion.

**Before any turn has run** no conversation has a `plan`: the answer is `"plan": null`, and `cli` is answered as usual, because the sidecar runs a Detect at its start (`ProviderAdmin::start`).

**How a wasm plugin reaches it.** The WIT world (`papote:plugin@0.1.0`, `plugin.wit`) has an import `claude` with `status: func(params: string) -> result<string, string>`, params and answer as JSON text. The runner relays it (`papote-plugin-runner/src/core.rs`, `broker.rs`) and refuses params text that is not a JSON object before asking the core. The host answers in `requests::runner` through the trait `ClaudeStatusSource`, held as `Sandbox::claude`. `papote_server::app` binds it to `ServerClaudeStatus` (`crates/papote-server/src/claude_status.rs`), which reads `ProviderAdmin::claude` (the held `ClaudeCheck` and `detected_at`) and calls `ProviderAdmin::detect` for `refresh`. The types (`ClaudeStatus`, `ClaudeCli`), the plan choice (`latest_plan`), the params check (`refresh_param`) and `NoClaudeStatus` (refuses every request) are in `crates/papote-core/src/plugin/claude_status.rs`. `bindings/ClaudeStatus.ts` and `bindings/ClaudeCli.ts` are generated (ts-rs) and re-exported by `packages/plugin`.

**Time.** A `refresh` waits for the Detect. A view's `call` to the plugin's backend has the handler timeout, 15 s by default, and the runner waits 30 s for the core's answer, so a refresh fits; a backend method that refreshes should do nothing else slow in the same call.

**Tests.** Core: `plugin/claude_status_tests.rs`, `engine/tests/outside_steps.rs`. Host: `requests_claude_tests.rs` and `claude.status` in `tests/hostile_plugins.rs`. Runner: the test plugin's `claude` tool in `tests/host_broker.rs`. Server: `claude_status_tests.rs` over SQLite.

## Where it is and how it is addressed
A tab, `shell.tab` `claude`, at `/w/<workspace>/claude` ([[URL format]]), with no path inside it. It writes nothing and has no tools.

## The tab
Sections, in this order. Each loads on its own, so a failure in one does not hide the others: they are separate backend calls the view makes independently.

1. **Claude Code**: the CLI line ("Claude Code 2.1.319 at `C:\…\claude.exe`, signed in (claude.ai)", or "Not installed") from `cli`, and the plan name when there is one. **Look again** re-detects (`cli.inspect` with `refresh`). When `claude` is not found or not signed in, the section says to run `claude auth login` in a terminal, then press Detect in **Settings › Providers & models**.
2. **Plan quota**: one meter per window the report has: five-hour, seven-day, and one per model's week ("Seven days, Fable") when the report has one. Each shows its percentage and reset time. A window whose `resetsAt` is in the past has reset: the meter says "Reset" instead of a percentage, because the real use is unknown. A report older than 6 hours says how old it is. Before any turn: "No report yet: the plan's usage is known once a conversation has run on Claude Code."
3. **Claude's services**: the overall state as a badge, a link to the status page, **all** of Claude's services with their state, and the open incidents.

The tab says "Status read at HH:MM". **Refresh** rereads the three sections (`readAll(true)`) but does not re-detect. A status is written in words and a mark, never by colour alone ([[Design principles]]). The views use library components only (`ui-progress`, `ui-badge`, `ui-link`, `ui-spinner`, `ui-empty`, `ui-grid`, `packages/plugin/src/display.ts`). The tab's icon is `bot`, since the shell does not draw `sparkles`.

## The panel
The plugin lends one panel to the Dashboard's `dashboard.panel` slot ([[Dashboard plugin]]): id `status`, title **Status**, the Dashboard shows the owner's name, Claude, beside it. Its manifest entry:

```json
"dashboard.panel": [
  { "id": "status", "title": "Status", "icon": "bot",
    "description": "Claude's service status and how much of the plan is used.",
    "view": "dist/views/panel.js", "width": 2, "height": "fit" }
]
```

Outside the plugin the panel is addressed as `claude.status` (a panel id; not the core request of the same words). The entry is inactive while the Dashboard is absent or off, with no error. The mockup is `papote/claude-plugin`.

The panel is a view in a worker like any other. It draws content only: the Dashboard draws the frame, the pencil menu and the move handle. It calls its own backend with `call`. It receives `columns` (1 to 4), `rows`, `instance`, `dashboard` and `config` in `context`, and redraws when `columns` or `rows` change. `config` holds nothing. The panel has no "Open Claude" link from the frame, so it carries its own **Open the Claude tab** link.

| Width | Content |
|---|---|
| 1 column (`compact`) | One line of service status with its mark, and **only the two plan meters** (five-hour and seven-day; a per-model week is left out here). No list |
| 2 columns (default) | The services beside the quota (`ui-grid` with `fold: false`): the service line and status page link; **only the services that are not operational** and the open incidents, or a single "All systems operational" line when none has a problem; the meters with their reset times; the plan name |
| 3 to 4 columns | The same, the meters in a 2-column `ui-grid` |

Height is `fit` by default; in a fixed height the body scrolls inside the frame. The services and the plan are `Region`s, so an answer or a refresh tick redraws only them and focus on a link stays.

### States
The frame's own states (Loading, Failed, Plugin failed, Switched off) are the Dashboard's ([[Dashboard plugin]]). Inside the content the panel says its own:

| Cause | Words |
|---|---|
| Status page unreachable | "Could not read Claude's status: <reason>." (the quota still shows) |
| `plan` is `null` | "No usage report yet. It appears after a conversation has run on Claude Code." |
| `cli.found` is `false` | "Claude Code is not installed." and a link to **Settings › Providers & models** (`workspaceLink(["settings","providers"])`) |
| `cli.signedIn` is `false` | "Claude Code is not signed in to a Claude plan: Papote's Claude Code provider will not answer until it is." and the instruction to run `claude auth login` in a terminal, then press Detect in **Settings › Providers & models** |
| A window has reset | "Reset" in place of the percentage |

A `claude.status` answer with no `plan` key is refused ("Papote's answer has no plan field"); `plan: null` is read as "no turn yet". A reset time uses `isSameCalendarDay` (local calendar day).

## Backend
A `wasm` component in Rust, as the Files and Dashboard plugins' are. It is the only code that reaches the network. The handlers are `cli.inspect`, `quota.read` (both call `claude.status`; `cli.inspect` may pass `refresh`), `status.read` and `settings.read` (`plugin.rs`). `packages/plugin/src/contract.ts` re-exports `ClaudeStatus`, `ClaudeCli`, `PlanUsage` and `PlanWindow`.

- **Service status.** `GET https://status.claude.com/api/v2/summary.json` over `wasi:http` ([[Plugin sandbox]]). The GET has one 12 s budget for the whole request, redirects included (`GET_TOTAL` in `plugin.rs`, `Get::total_timeout` in the SDK, [[Plugin SDK]]), under the handler's 15 s limit, which kills the component and loses its settings. The status link uses `st.url` (https only).
- **Sharing.** A status-page read is shared for 60 s (`SHARE_MS`) between the tab and the panel.
- **One message at a time.** A component takes one message at a time ([[Plugin runtime]]), so a slow network call delays every other call. The views start the reads independently and draw each as it arrives. Reads of one source that overlap keep the latest answer: an answer that arrives after the answer of a read started later is dropped, so an older read never replaces a fresher one (`inOrder`, `views/draw.ts`, for the tab and the panel alike).
- **Settings.** The SDK asks `settings.get` once when a restarted component has no settings; a `settings.changed` notice still applies settings.

## Manifest and permissions
`plugins/claude/plugin.json` ([[Plugin manifest]]): `id` `claude`, `category` `Tools`, `backend` `wasm` (`dist/backend/claude.wasm`), a `shell.tab` `claude` (icon `bot`, `dist/views/claude.js`) and the `dashboard.panel` above.

| What | Grant |
|---|---|
| Service status | `network`: `https://status.claude.com` only |
| Plan quota, the CLI line | none: `claude.status` has no gate |
| Files, programs, secrets | none |

The add card lists only the one network host. A `wasm` plugin's `wasi:http` is checked against the grant on every hop, and a name that resolves to a private address is refused.

| Setting | Type | Default | Meaning |
|---|---|---|---|
| `statusRefreshMinutes` | integer, 1 to 60 | 5 | How often the tab and the panel read Claude's status and the quota again |

The views re-read on that interval while shown (`views/refresher.ts`); the value reaches them by `settings.read` and by a `settings` event when it changes. The default and range are one set of constants in `shared/types.ts` and `plugin.rs`; `plugin.json` spells them too. A running view keeps its plugin from the idle stop. A rebuilt plugin is picked up by **Reload** (Settings › Marketplace › Advanced › Sources, `plugin.reload`, [[Plugin runtime]]).

## Not used on purpose
- **The usage endpoint** (`api.anthropic.com/api/oauth/usage`) and Claude Code's `.credentials.json`: the plugin takes the quota from the provider's reports, so it never reads a token.
- **Agents, skills and memory**: see the top of the page.
