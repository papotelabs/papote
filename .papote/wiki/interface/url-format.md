# URL format

One address scheme for every screen and state, so a notification, a link, a bookmark or "Copy link" opens the exact place. Code: `shell/src/state/{routes,pluginAddress,router,tabPlaces,query}.ts`, `shell/src/ui/frame/WorkArea.tsx`, `shell/src/ui/plugins/PluginTabPage.tsx`.

## Principles
- **Path routing**, not `#/…`: `/w/dev/files/server/src/main.rs?c=c_01JD3X9A2K`. The workspace is in the path; the conversation **never**, only in the query `c`.
- One address is the whole returnable state (workspace, tab, plugin selection, panes, conversation); Back and Forward restore it.
- A plugin owns the part under its tab.

## Ids and slugs
- **Workspace**: a lowercase slug. A rename changes the name only (`renameWorkspace` in `shell/src/state/client.ts`), so the address stays.
- **Ids** are ULID-style, sortable by time, with a **type prefix**: `c_` conversation, `m_` message, `r_` run (one turn of the agent), `k_` card (API only, never in a URL); other kinds follow `<letter>_<ulid>`. Opaque, never the title.
- **Conversation**: `?c=<id>`. `/c/<id>` is its **entry address** (notifications, links): it resolves the workspace and replaces itself with the workspace address plus `?c=<id>`, or `/?c=<id>` for a conversation outside any workspace. After a move into a workspace, the same `/c/<id>` resolves there.
- **Message**: `/c/<id>#m_<id>`, so the fragment never reaches the server. Switching to another conversation or closing the open one (`withConversation` in `shell/src/state/router.ts`) keeps the path and the other parameters and drops the `#m_…` fragment: it names a message of the conversation being left.
- Tabs that show a conversation's working folder read it from `c` ([[Conversations and agents#Worktrees]]).

## Shape
| Address | Shows |
|---|---|
| `/[?c=<id>]` | Home; `c` opens a conversation in its panel ([[App shell and workspace#Home]]) |
| `/conversations[?c=<id>]` | All conversations of every workspace, those outside any workspace first: the open conversation on the left, the grouped list on the right; under 768 px, Conversation / List tabs |
| `/w/<workspace>[?c=<id>]` | A workspace, first tab |
| `/w/<workspace>/<tab>[/<plugin path>][?c=<id>]` | A plugin tab and a page in it |
| `/w/<workspace>/plugins[/catalogue]` | Replaced by `/settings/marketplace?ws=<workspace>&show=added`, the Marketplace filtered to the plugins added to that workspace; `?c` is not carried |
| `/settings[/<category>][?ws=<ws>]` | Settings ([below](#settings)) |
| `/c/<id>` | A conversation's entry address |

- Parts are lowercase slugs; `conversations`, `plugins`, `customisations` and `settings` are reserved: no plugin may take them as a tab.
- **Shell query keys:** `c`; `pane` and `rpane` (toolbar panes: `rpane=activity` is the Activity pane, a plugin's pane is `<plugin>:<pane id>`); `plugin` (the Activity pane's filter, `?rpane=activity&plugin=files`; changing it replaces the entry, [[App shell and workspace#The Activity pane]]); `show=added` (the Marketplace showing only the `?ws` workspace's plugins, kept like `q` on its store pages and by the workspace picker); `q` (the Marketplace search: at most 200 characters and 12 words of plain text, a repeated `q` keeps the first); `ws`; `palette`; `preview`.

### Settings
`/settings` alone opens `this-workspace`. A category about one workspace takes `?ws=<ws>`; without it, the first workspace is written into the address. On instance-wide categories `?ws` only picks the workspace whose frame (conversations panel, status bar) surrounds the page. `?ws` is changed only by the page's own scope chip ("in <workspace> ▾"), which stays on the same page; the header's workspace switcher opens `/w/<slug>` ([[App shell and workspace#The workspace menu and New workspace]]). Categories are listed in `shell/src/ui/settings/categories.ts`.

| Address | Page |
|---|---|
| `/settings/general` | Papote's own updates, first under Papote, instance-wide |
| `/settings/this-workspace?ws=<ws>` | This workspace |
| `/settings/plugins/<plugin>?ws=<ws>` | A plugin's settings page (`pluginSettingsHref`); `#plugin-grants` scrolls to **What it may touch**, where the `permission-refused` card links (`pluginGrantsHref`); `#setting-<key>` scrolls to that setting's row and rings it, opening Advanced when it is there (SDK `settingsRoute(key?)`, `pluginSettingsRoute(workspace, plugin, key?)`, *built 2026-12-10*, [[Plugin SDK#Where the view is]]); its **See its log** link is `/w/<ws>?rpane=activity&plugin=<id>` |
| `/settings/providers` | Providers & models: the providers found on this computer, **Detect** and the default, instance-wide ([[Providers]]) |
| `/settings/mcp[?ws=<ws>]` | MCP servers (second in the left list, right after Marketplace, in the Plugins group): the list of links to outside MCP servers, instance-wide; `ws` picks the workspace the switches act on ([[External MCP servers]]) |
| `/settings/mcp/add[?ws=<ws>]` | The add form; the link id `add` is reserved so it cannot clash with the next row |
| `/settings/mcp/<link>[?ws=<ws>]` | One link's page; `#mcp-edit` opens its Edit section |
| `/settings/secrets` | The secret store's state, what unlocks it and the secrets kept, instance-wide; after Agents, before Marketplace ([[Secrets]]) |
| `/settings/experimental` | Last in the Papote group: the Remote marketplace and Updates toggles (Remote marketplace off by default, Updates on), instance-wide ([[Updates and distribution]]) |
| `/settings/marketplace[?q=<text>]` | The Marketplace, instance-wide; `q` is the search (the category, source and sort filters are not in the address) |
| `/settings/marketplace/<plugin>[?q=<text>]` | A plugin's store page ([[Plugin anatomy#Store page]]); its back link, breadcrumb and keyword chips return to the search |
| `/settings/marketplace/install/file` | Installing a plugin from a folder or a zip (`installHref`); four segments, so no plugin id can collide with it ([[Updates and distribution]]) |

## A plugin's part of the address
`/w/<workspace>/<tab>/<plugin path>?<query>`. The manifest declares no routes: the shell could not check a file path against a list, so the sub-path is opaque and passed through, and the plugin shows its own "not found".

| Rule | |
|---|---|
| **Tab** | The segment after the workspace is checked like a path segment: `.`, `..` and control characters make the address `not-found` (`/w/dev/%2E%2E`, `/w/dev/%0A`) |
| **Plugin path** | Every segment after the tab, each percent-encoded, decoded to `string[]` and passed to the view as `path`. `.`, `..`, empty segments inside the path (`a//b`) and control characters make the address `not-found`; a trailing `/` is no segment. At most 64 segments of 1,024 characters from `navigate` |
| **Plugin query** | Every query parameter except the shell's own, passed as `query`, an object of strings. A key is letters, digits, `_`, `.` or `-`, at most 64 characters (others are dropped); a value over 2,048 characters drops its key; control and bidi characters are taken out; a repeated key keeps the first; at most 20 keys. `__proto__` is a plain key. Plugin hints: `line`, `find`, `search`, `do`, `viewer`, `diff` |
| **To the view** | `init` and `context` carry `{ tab, path, query }` ([[Remote rendering#Lifecycle]]); a change of address (a link, Back, Forward) sends `context` again. A tab opened from a link starts with the full context, so a deep link works on a cold load |
| **From the view** | `navigate { path?, query?, route?, replace? }`. `path` and `query` replace the plugin's part (one left out keeps the current one), keeping the shell's own parameters, `c` included. `route` is an in-app route, checked as a status link is ([below](#status-item-links)), or a `papote:` address of the view's own workspace: `papote:files/<path>?line=12` becomes `/w/<this workspace>/files/<path>?line=12`, `papote:settings/plugins/<id>` becomes `/settings/…?ws=<this workspace>`, resolved by the same `workspaceLinkRoute` a `ui-link` uses, so a view needs no slug to write it (it is told its workspace in `init.workspace` since 2026-12-10, [[Remote rendering#Lifecycle]]). The SDK also takes the route alone as a string: `navigate(workspaceLink(["files", "a.rs"], { line: "12" }))`. A refused navigate moves nothing and is answered with an `error` of code `bad-navigate` and the reason, which the SDK logs. More than 10 a second are dropped. Code: `shell/src/plugins/navigate.ts` |
| **History** | **Push** when the selection changes (another file), **replace** for hints, scrolling and typing; the view says which with `replace`. A one-off hint such as `line` is removed by a `replace` once used; a hint on the tab's root keeps the open file |
| **Remembered** | For the session, in memory, per workspace and tab: its path and query. The header tab's link is that address (with `?c`), so coming back needs no redirect; a reload forgets it |
| **Panes** | `?pane=<plugin>:<pane id>` opens one of the tab's panes; without `?pane` the first pane is open; `?pane=none` closes the column; an unknown key opens none; choosing a pane pushes an entry. A header tab's link carries no `pane`. `?rpane=<plugin>:<pane id>` shows a plugin's right pane in the conversations' place; pressing its button again collapses the side. Panes, status items and cards get `route` read-only in `context`; a pane may `navigate` with a `route` (Git's Changes opens a compare in Files' tab) |
| **A handler's route** | A command or menu handler may answer `route: { tab, path?, query? }`; the core builds the address and the shell follows it, keeping its own parameters unless the route sets them (a plugin's query may not name them: `SHELL_QUERY_KEYS` in `slot_route.rs`) ([[Core slot handlers]]) |

## How links resolve
```mermaid
flowchart TD
    L[Link written by a plugin] --> O{Owner of the scheme}
    O -->|file: Files, mockup: Mockups, wiki: Wiki, conversation: and show: Papote| R["One batched call per plugin: { route, target?, title, icon? }"]
    R --> N[Navigate, ring the target]
    R -->|not-found| T[Plugin's tab root with a notice]
    O -->|no owner: plugin removed or off| G[Greyed, tooltip names the plugin; click opens the catalogue]
```
`target` is a selector, a line range or a heading; `title` and `icon` feed the link chip ([[Core slot handlers#shell.link]]).

**`show:` is the exception (built 2026-12-10, Papote 0.1.10):** the core owns it and no plugin is asked. The shell reads `show:<route>#<anchor>` itself (`shell/src/state/showLink.ts`), navigates to the route (an in-app route, checked as [below](#status-item-links)) keeping `c`, and rings the element marked `data-anchor="<anchor>"` (or with that `id`). Settings already ring a fragment the same way ([below](#settings)). Agents get ready links from `papote.find_place`: [[Show links]].

## Status item links
A plugin's status item may carry a `link` (`shell/src/state/statusLink.ts`). It must be an **in-app route**: `/` followed by a character other than `/` or `\`. `//other-host` (which a ctrl-click would open as another site), `/\other-host` and a lone `/` are refused, as is anything not starting with `/`, and any control character (U+0000–U+001F, U+007F: browsers strip tab, LF and CR, so `/\t/host` would become `//host`). A `.` or `..` segment of the path is refused too, whether written literally, `%2e`-encoded in any case (`%2e%2e`, `.%2E`) or after a `\` (the URL parser reads all of these as dots and slashes, so `/w/a/files/%2e%2e/%2e%2e/settings` would climb out of the tab); the `?query` and `#fragment` are not checked (`DOTS` in `statusLink.ts`, shared with `workspaceLink.ts`). Other percent escapes are left as they are (`/%2F%2Fhost` is a path on this origin). A refused link is not an error: the item is drawn as plain text.

## Navigation history
Push on a change of workspace, tab, plugin selection, pane or conversation. Replace for redirects, scrolling, typing, hints and previews. Typing in the Marketplace search replaces the entry after 300 ms (Enter or leaving the field writes it at once); Back and Forward refill the field from `q`.

## Examples
Made-up ids.
- `/w/dev/files/server/src/runner/restart.rs?c=c_01JD3X9A2K&line=16-17&pane=git:changes`
- `/w/dev/wiki/Runner#restarts`
- `/c/c_01JD3X9A2K` becomes `/w/dev?c=c_01JD3X9A2K`
- A message: `/c/c_01JD3X9A2K#m_01JD3XB7QH`
