# Claude plugin

Release 1 of the Claude plugin (wiki: *Claude plugin*). It shows, for a person who chats through Papote's Claude Code provider:

- a **Claude** tab with three sections, each read on its own so one failing never hides the others:
  - **Claude Code**: found or not, version, path, signed in or not, the sign-in method, the plan's name and the account signed in (its email, then its organization when Claude Code says one: `a@b.c · Acme`), as the provider detected them. The account is only drawn in this tab: the backend passes it through untouched, never logs or sends it, and the Dashboard panel leaves it out, since it may be on screen while sharing. **Look again** asks the core to detect Claude Code again (about 10 s). When it is not found or not signed in, the section says what to do: run `claude auth login` in a terminal, then press Detect in **Settings › Providers & models**. There is no sign-in from the plugin yet (release 2).
  - **Plan quota**: the five-hour and seven-day windows of the last Claude Code turn's report, then each model's week when the report has one, each with its percentage and when it resets, "As of the last Claude Code turn, *age*". A window whose reset time is past says **Reset**. Before any turn: "No Claude Code turn yet: the quota shows after your first one." over "Each turn of a conversation on Claude Code brings back how much of the plan is used." (`noTurn` and `noTurnText` in `views/strings.ts`).
  - **Service status**: every one of Claude's services from `status.claude.com`, with its state, and the open incidents.
- a **Status** panel for the Dashboard plugin (`dashboard.panel`, `status`): at one column the overall service line and the two plan meters (five hours and seven days, never a model's week); wider, the services that are not operational (or "All systems operational") and the incidents, with the quota.

Both read everything again every `statusRefreshMinutes` (a setting, 1 to 60, 5 by default) while they are shown. **Refresh** reads the three sources again, the status page fresh. Reads may overlap (a refresh during Refresh): each source draws the answer of its latest read, an older answer coming late is dropped (`inOrder` in `views/draw.ts`).

## Where the data comes from

| Section | Source | Grant |
|---|---|---|
| Claude Code, Plan quota | the core's `claude.status` (WIT `papote:plugin/claude`.`status`), which answers the provider's last detection and the latest plan report across conversations | none: the request has no gate |
| Service status | `GET https://status.claude.com/api/v2/summary.json` over `wasi:http`, one 12 s budget for the whole request | `network:https://status.claude.com` |

The plugin reads no file, runs no program, holds no secret and lends no tool.

## Folder layout

```
plugins/claude/
  plugin.json                 the manifest: the tab, the Dashboard panel, the setting, the one network grant
  package.json                `build` bundles the views and builds the component; `typecheck`; `test`; `lint`
  scripts/build-backend.mjs   cargo build --target wasm32-wasip2, copied to dist/backend/claude.wasm
  backend/src/lib.rs          the component's entry: `papote-plugin-sdk`'s `export_plugin!` over `Claude`, with the imports (claude, settings, wasi:http)
  backend/src/plugin.rs       the views' handlers: cli.inspect, quota.read, status.read, settings.read (the protocol is the SDK's)
  backend/src/service_status.rs  the status page's summary, as the views read it
  backend/src/tests.rs        cargo test: parsing, handlers, sharing, settings, one source failing
  shared/types.ts             what the handlers answer, and the checks the views run on it
  views/claude.ts             the tab
  views/panel.ts              the Dashboard panel
  views/draw.ts               what both draw: the reads, a meter, a service, the sign-in help
  views/model.ts              meters, durations, the panel's service filter, Claude Code's state (no drawing)
  views/refresher.ts          the reads again every statusRefreshMinutes
  views/strings.ts            the words by key, and the locale's numbers, times and ages
  test/                       vitest: the model, and both views against a stand-in shell (fakeShell.ts)
```

## Build and test

```
pnpm install                       # at the repository's root
pnpm --filter papote-plugin-claude build
pnpm --filter papote-plugin-claude test
```

The backend needs Rust and `rustup target add wasm32-wasip2`. After a rebuild, press **Reload** on the plugin's source (Settings › Marketplace › Advanced › Sources): Papote reads the manifest again and restarts the running plugin from a new copy, with no restart of Papote.
