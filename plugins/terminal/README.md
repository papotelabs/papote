# Terminal

Papote's Terminal plugin, steps 16, 17 and 18 (but `closeOnExit`) of [[Terminal plugin#Build order]]: **the plugin's base, the Terminal tab, rename and the tab's menu, reorder and Duplicate, ended tabs after a restart**. The sessions, the shells, the screen and the access rules are the core's (`papote-terminal`, the `terminal.*` requests, [[Terminal plugin#Decisions]] 1); this plugin is a thin WebAssembly component that forwards the Terminal tab's calls to the core, keeps the tab layout in its data folder and feeds the status item. Custom profiles are step 19b (below); the first agent tools step 20a ([Agent tools](#agent-tools-step-20a)), the agent mark on tabs step 20b ([The agent mark](#the-agent-mark-step-20b)), the rest steps 20c to 22.

## What it is made of

| Part | Where |
|---|---|
| Manifest: `permissions: ["capability:terminal", "capability:terminal.person"]` (both large), the settings of [[Terminal plugin#Settings]] with the core's ranges, the tab (`actsForPerson`), the status item `sessions`, the command `new` | `plugin.json` |
| The handlers, each one `terminal.*` request with `"v": 1` | `backend/src/plugin.rs` |
| The tab layout in `/data/layout.json` (session, profile, name, folder; never output) | `backend/src/layout.rs` |
| The status item's value | `backend/src/status.rs` |
| The `papote:plugin/terminal` binding | `backend/src/core.rs` |
| The widget's props from the settings (handler `look`, view event `look`) | `backend/src/look.rs` |
| The strip tab's menu `terminal.tab` (`offer.tab`, context `{ session }` and `named` when the session has a name; items Rename, Reset name and Close), relayed to the view as the event `action` | `plugin.json`, `backend/src/menu.rs` |
| The Terminal tab: the strip of sessions, the + menu of the detected shells, one `ui-terminal` for the session in the address (`?session=<id>`), close with confirmation while a program runs, `?new=<token>` from the command (a session starts only for a token the command gave) | `views/tab.ts`; the pure choices in `views/model.ts`, the strip in `views/strip.ts`, the words in `views/strings.ts` |
| Rename in the tab: a double-click (`activate`), F2 or the menu's Rename sets `editing` (and `maxLength` 60) on the strip tab, whose label becomes a field; Enter or blur sends `rename`, Escape, an empty or an unchanged name `renamecancel`. The SDK cannot tell an emptied field from Escape, so the automatic name is the menu's **Reset name**, offered only on a session with a name (`named` in the menu context, `when` in the manifest) | `views/strip.ts` (`edit`, `end`), `views/tab.ts`, `renameTo` in `views/model.ts` |
| Ended tabs: after a server restart, a tab the layout keeps and the core no longer lists (at the tab's first listing) is shown "<name> · ended" with a panel, Restart (a new session with the same profile, folder and name, in the same place) and Close (drops the layout entry). A session whose program exited keeps its last screen with a line offering Restart and Close. The tab menu has Restart and Close all ended on ended tabs (context `ended`, `restartable`; `restored` hides Rename and Reset name) | `views/restore.ts`, `views/ended.ts`, `views/tab.ts`; backend `restart`, `forget` |
| Custom profiles (step 19b): the person's own, kept in `/data/profiles.json` (`{ version: 1, profiles: [ { id, name, program, args, cwd, env, icon } ] }`, per workspace, never in the repository), checked with the core's limits on save and on reading; merged after the detected ones into `list_profiles` (`source: "custom"`, no program); `create` and `restart` with a `custom:` id send the core `custom` instead of `profile`, as the store has it now. The + menu ends with **Custom profiles…**, a dialog that lists them (Edit, Remove, Add a custom profile) and edits them. The person's only: no agent tool may list or resolve them (step 20) | `backend/src/custom.rs`; `views/plusmenu.ts`, `views/profiles.ts`, `views/custom.ts` |
| Unit tests: a stand-in core (cargo), a stand-in shell and the manifest (vitest) | `backend/src/tests.rs`, `backend/src/tests_tools.rs` (the agent tools), `backend/src/menu.rs`, `test/` (the tab's rig in `test/rig.ts`) |
| End to end: real host, real runner, real shell; the tab's handlers and an agent's tool calls (with the engine's approval desk) | `e2e/tests/tab.rs` |

## Handlers

Called by the Terminal tab; the core acts for the person only for a view marked `actsForPerson`, and refuses any other caller.

| Handler | Core request | Params passed on |
|---|---|---|
| `list_profiles` | `terminal.list_profiles` | `refresh` |
| `list_sessions` | `terminal.list_sessions` | `all` |
| `create` | `terminal.create` | `profile`, `cwd`, `name`, `cols`, `rows` |
| `close` | `terminal.close` | `session`, `force` |
| `rename` | `terminal.rename` | `session`, `name` (`null` or absent: the automatic name) |
| `share` | `terminal.share` | `session`, `share` |
| `hold` | `terminal.hold` | `session` |
| `release` | `terminal.release` | `session` |
| `look` | none: the `ui-terminal` props of the settings (`fontSize`, `fontFamily`, `cursorStyle`, `cursorBlink`, `scrollback`, `bell`, `copyOnSelect`, `warnMultilinePaste`); every view hears the `look` event when they change | none |
| `layout` | none: the saved tabs, `{ tabs: [ { session, profile, name, cwd } ] }` | none |
| `order` | puts the saved tabs in the strip's order; an id without a tab is first looked up with `terminal.list_sessions` (only then) and, when listed, gets a tab: an agent's session the person moved (decision 23), its tab keeping `conversation` | `sessions` |
| `restart` | `terminal.create` with the profile, folder and name the layout keeps for `session` (one that ended), else, for an agent's session never moved, those `terminal.list_sessions` gives; the new session is the person's and takes the old tab's place in the layout (at its end when there was none) | `session` |
| `custom_profiles` | none: the custom profiles, whole, `{ profiles: [ … ] }` | none |
| `save_profile` | none: saves `profile` (`{ id?, name, program, args?, cwd?, env?, icon? }`; no `id`: a new one, its id made from the name); answers `{ profile, profiles }`; a field past the core's limits is `-32602` naming it | `profile` |
| `remove_profile` | none: removes the profile of `id`; answers `{ removed, profiles }` | `id` |
| `forget` | none: drops the saved tabs of `sessions` (ended tabs closed after a server restart, which have no core session to close) | `sessions` |
| `status` | none: the status item, from the last count the tab saw | (Papote's `workspace`, `id`) |
| `newTerminal` | none: answers `{ route: "/w/<ws>/terminal?new=<token>" }`, a token nobody can guess, kept in memory (the last 8); the tab creates the session | (Papote's `workspace`) |
| `take_new` | none: `{ start: true }` once for a token `newTerminal` gave, else `{ start: false }`: a link that only says `new=1` (an agent's reply, a Markdown file) starts no shell | `token` |
| `menu.run` | none: an item of `terminal.tab` (`restart`, `rename`, `reset`, `duplicate`, `move-left`, `move-right`, `close`, `close-ended`), sent to the views as the event `action { action, session }`; the tab carries it out | (Papote's `workspace`, `place`, `context`, `item`) |

Any other param, `owner` and `v` included, is refused (`-32602`) before the core is asked; the plugin adds `"v": 1` itself. A refusal of the core is the handler's error (`-32000`) with the core's words. `create` adds a tab to the layout and `close` removes it; `list_sessions` updates the tabs it lists and adds none (an agent's session gets a tab only through `order`).

The runner relays a refusal of the core as `-32000` with its words, the core's code lost (a too-long name is `-32602` in the core); the tab shows the words in its error line.

## Agent tools (step 20a)

On the plugin's MCP channel (`terminal__<tool>`), listed in the manifest's `tools`; `backend/src/tools.rs`, run by `Terminal::tool` in `backend/src/plugin.rs`. Each schema is closed: an unknown argument (`owner`, `custom` included), a missing or mistyped one, or a value out of range is a result with `isError`, and the core is not asked. Otherwise one `terminal.*` request with `"v": 1`, and the core's answer is the result, passed on whole; a refusal of the core is an `isError` result with the core's words. The core knows the conversation and its working folder from the call, checks the folder and applies the approval gate of an agent's create; the plugin sends neither.

| Tool | Core request | Arguments |
|---|---|---|
| `list_profiles` | `terminal.list_profiles` | `refresh?`; the core's detected profiles alone, never the custom ones |
| `list_sessions` | `terminal.list_sessions` | `all?` |
| `create_session` | `terminal.create` | `profile?` (a `custom:` id is refused here, and `custom` is never sent), `cwd?`, `name?` (≤ 60 characters), `cols?` (20 to 400), `rows?` (5 to 200) |
| `close` | `terminal.close` | `session`, `force?` |

The tools never touch the tab layout: an agent's session has no tab of it until the person moves it in the strip. `write`, `read` and `resize` are steps 21 and 22.

## The agent mark (step 20b)

An agent's session (`owner.kind: "agent"`) shows a `bot` icon in place of the profile's on its tab, and above its screen a header: an "Agent" badge, "Opened by an agent." and **Show its conversation**, a `ui-link` to `papote:terminal?session=<id>&c=<conversation>` (the conversation opens beside the tab). The core gives the conversation's id and no title, so no title is shown (`views/agentbar.ts`, `views/model.ts`). Its place (decision 23, `views/order.ts`): at the end of the strip, in opening order, until the person moves it; then it is in the order and the layout and keeps its place after a reload, and after a server restart it comes back ended with its mark. A move that leaves an agent's tab before a placed one places it too. Restart and Duplicate of an agent's session start a session of the person's; a Duplicate of an unplaced agent's tab goes after the placed tabs. Tests: `test/agent.test.ts`, `test/order.test.ts`, `backend/src/tests_agent.rs`.

## Build and test

```sh
pnpm build        # the view (esbuild) and the component (dist/backend/terminal.wasm)
pnpm typecheck
pnpm test         # vitest, cargo fmt --check, cargo test
pnpm lint         # clippy
pnpm e2e          # builds the runner, then runs e2e/ against the built component
```
