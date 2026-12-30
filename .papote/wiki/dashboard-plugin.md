# Dashboard plugin

Dashboard is a tab of dashboards, each a grid of panels, kept in `.papote/dashboard/dashboards.json`. A panel is either one the plugin draws itself or a view another plugin lends to its slot `dashboard.panel`; the slot, the grid and a call's path are in [[Plugin system › By example]], the manifest keys in [[Plugin system › Manifest]].

**Checked against the code on 2026-12-18.**

## Panels the plugin draws

The plugin ([plugin.json](file:plugins/dashboard/plugin.json), 0.2.0) has six: **Note**, **Todos** and four conversation panels. The Assistant's `add_panel` adds each by kind (`note`, `todos`, `needs-you`, `working`, `spend`, `by-tag`).

| Panel | Shows | Setting kept in the panel |
|---|---|---|
| Needs you | Conversations waiting on the person, last active first, with why (a question, an approval, a paused turn, the person's turn) | none |
| Working now | Conversations whose turn runs, with agent, steps and cost against the turn's allowance | none |
| Spend | Cost today and over 7 days, the top 5 by conversation or by agent, the cost cap per turn; one row tall, the two totals as text alone | the grouping |
| By tag | The open conversations carrying one tag | the tag |

The four read through one backend handler, `conversations.list` ([conversations.rs](file:plugins/dashboard/backend/src/conversations.rs)), which passes `states`, `tag`, `since` and `limit` to the core's request `conversation.list` and returns its answer. The core answers only a plugin whose grant holds `capability:conversations.read` (small), which the manifest asks with a reason; without it a panel says so and links to the permissions. A panel lists again when the core sends the view event `conversations.changed` and when the tab is shown, never on a timer. It sees a conversation's title, state, tags, agent and costs, never a message; each title links to its conversation ([convViews.ts](file:plugins/dashboard/views/convViews.ts)). The request and the event are in [[Plugin system › Runtime#Protocol]].

## The header

The dashboards are the page's header ([bar.ts](file:plugins/dashboard/views/bar.ts)): a `ui-page-header` with `lead: "tabs"` ([[UI guidelines › Component library]]), one 48 px row at every width. From the left edge come the dashboards as underlined tabs, then the "+" of **New dashboard**, then, at the row's end, the shown dashboard's count of panels, **Add a panel** as the primary button (icon `grid-2x2-plus`, a grid with a "+" in a corner, from [pluginViewIcons.tsx](file:shell/src/ui/lib/pluginViewIcons.tsx)) and the ⋯ menu "Actions for {name}": rename or change icon, move left or right, delete. The title "Dashboard" is not drawn but names the header. On a narrow page the count gives way first, then the tabs scroll sideways with the current one kept in view; below 24 rem **Add a panel** is its icon alone. There is no picker.

- **New dashboard** is shown only while the file is writable and under the limit; otherwise the ⋯ menu names it, disabled.
- At an address that names no dashboard ("No such dashboard"), **Add a panel** and the ⋯ entries are disabled and the ⋯ is named "Dashboard actions"; the strip and its "+" stay.
- Showing or renaming another dashboard changes the tabs in place, so the strip's scroll and the focused tab are kept.

## Other details


- A done todo is a `ui-checkbox` with `done`: struck through and muted. A Note's editor, once closed (Escape, Cancel, Save), gives the focus back to its pencil, and says the note's size only from 80% of the limit ([note.ts](file:plugins/dashboard/views/note.ts)).
- The automation form says what is wrong under each field (prompt, hours, time), several at once, never in a toast ([automationForm.ts](file:plugins/dashboard/views/automationForm.ts)).

## Panels other plugins lend

Each is a `dashboard.panel` entry of the lending plugin's manifest, run in its own worker with its own grant. The Dashboard sees none of their data.

| Plugin | Panel (`<plugin>.<id>`) | Columns | Fed by |
|---|---|---|---|
| Git 0.5.0 | Branch (`git.branch`) | 1 | the Git tab's handlers `changes` and `history` |
| Git | Pull requests (`git.pulls`) | 2 | `pulls.summary`: one GitHub GraphQL request ([pulls.rs](file:plugins/git/backend/src/pulls.rs)) |
| Git | Worktrees (`git.worktrees`) | 2 | the handler `worktrees` |
| Rust 0.1.0 | Rust diagnostics (`rust.diagnostics`) | 2 | `diagnosticsPanel`, from a passive watch ([watch.rs](file:plugins/shared/language-server/src/watch.rs)) |
| TypeScript 0.1.0 | TypeScript diagnostics (`typescript.diagnostics`) | 2 | the same watch, shared ([watch.rs](file:plugins/shared/language-server/src/watch.rs)) |
| Security 0.1.0 | Security (`security.findings`) | 1 | `summary` ([panel.rs](file:plugins/security/backend/src/panel.rs)); event `findings.changed` |
| Terminal 0.2.0 | Terminals (`terminal.sessions`) | 2 | the core's terminal sessions; acts for the person |
| Runner 0.1.14 | Quick start (`runner.quickstart`) | 1 | the scripts picked, kept in the panel's `config`; acts for the person |
| Runner | Runs (`runner.runs`) | 2 | the running scripts and last runs |
| Browser 0.2.0 | URL check (`browser.urlcheck`) | 1 | the core's `browser.check` through `url.check` |

Claude, Monitor and the provider plugins (Anthropic, Codex, Gemini, Mammouth, Mistral, Ollama, OpenAI) lend panels too; the table lists the ones this page covers. A provider plugin's tab is hidden until its **Show the tab** setting is on (a `when` on the tab entry), and its panel does not link to the tab. The words and pieces the provider tabs share (one Refresh, one "Updated {time}", "Not set up" as a warning state, the link to Settings › Agents & models › Providers) are in [shared.ts](file:packages/plugin/src/provider/shared.ts). Gemini and Codex run their CLI only once `programs::state` says it is ready ([cli.rs](file:plugins/shared/cli-provider/src/cli.rs)), so a CLI not installed or not granted shows its one remedy and raises no refusal.

- **Pull requests** lists up to 20 open pull requests of the repository's GitHub remote, newest first, each with its checks (`passing`, `failing`, `pending`, `none`, `unknown`) and unresolved review threads, using the Git token by reference. Without a GitHub remote, a token or an answer, it says which.
- **Diagnostics** panels never start the language server and never keep it from its idle stop: the plugin reads the messages the server writes on its pipes (`publishDiagnostics`, `$/progress`, `experimental/serverStatus`) and answers from them. The panel has a Start button when the server is not running. Both plugins share the watch and the panel's handlers (`plugins/shared/language-server`, `watch.rs` and `watching.rs`) and the panel's view (`@papote/plugin-common/diagnostics`), each giving its server's name.
- **Security** answers counts and scanner states only, from what is kept: it starts no check or scanner and returns no path, rule or value.
- **Quick start** starts, stops and restarts the scripts the person picked; it never allows a script: a link opens it in the Runner tab, where Allow is. Its picker ends with Cancel then Save.
- **URL check** checks one address, set in the panel's `config`, in a throwaway page of no owner; a host that is neither local nor in `allowedHosts` is refused at once, never on a card. The thumbnail is kept in the backend's memory only.

### Acting for the person

A lent entry may set `actsForPerson: true`. It is the lending plugin's flag, judged against the lending plugin's own grant (`terminal.person`, `run.person`, `browser.person`) as for its own tab; the Dashboard, the slot's owner, gains nothing from it. Terminals and Quick start set it. The reader refuses the flag on an entry with no `view`, or one that is not a boolean ([contribute_parse.rs](file:crates/papote-core/src/plugin/contribute_parse.rs)); [view_ref.rs](file:crates/papote-core/src/plugin/view_ref.rs) reads it when a view's call is checked, and an update that gains one is left for the person ([install_powers.rs](file:crates/papote-core/src/plugin/install_powers.rs)).
