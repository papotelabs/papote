# Wiki plugin

**The Wiki plugin keeps a workspace's documentation as Markdown pages filed in folders and linked by name, each written from sources you can list. It lends a Wiki tab, a Pages pane, `wiki:` links, Ctrl K search, four agent tools and a writer agent.** It is for people who read the docs, for agents that write them, and for authors of plugins that link to pages.

The pages are plain Markdown files beside a JSON index; the **Folder** setting says where they are. The code is `plugins/wiki/`; the manifest is `plugins/wiki/plugin.json` ([[Plugin manifest]]).

## What it does

| Part | In short |
|---|---|
| Storage | an index `wiki.json` and one Markdown file per page, in folders, each page with sources (files, URLs, notes) |
| Tools | `wiki.list`, `wiki.create`, `wiki.update`, `wiki.delete` |
| Links | `[[Page]]`, `[[Page#Heading]]`; a rename carries the links to the page along |
| The tab | folder listing, a page open, sources, unlisted pages, settings of a page, right-click menus |
| Search | name, description, text, sources; excerpts; the Pages pane and Ctrl K |
| Guide and note | what "doc" means to every agent of the workspace |
| The writer | `wiki.writer`, an agent that writes pages from the code |
| Safe writes | a lock file and temporary files, so two writers never lose each other's change |

## Storage

**"Doc" is the code's word for an entry; the person reads "page".** With the **Folder** setting at its default `.papote/wiki`:

| File (relative to the workspace folder) | Holds |
|---|---|
| `.papote/wiki.json` | the index: `{ "docs": [ … ] }`, pretty-printed JSON with two-space indent, in listing order |
| `.papote/wiki/<folder>/<name>.md` | one page each: the page's Markdown plus one final newline; an empty page is an empty file |
| `.papote/wiki.lock` | the lock, present only during a write |
| `.papote/wiki.lock.takeover` | present only for the instant a waiter takes over a stale lock ([Safe writes](#safe-writes)) |
| `*.tmp` beside a file | a write in progress |

For another Folder `F`, the index is `F.json`, the lock `F.lock`, the pages are under `F/`, and a page's `page` is relative to the folder that holds `F` (so `wiki/x.md` for `.papote/wiki`). Pages are only read and written inside `F/`.

### One entry

```json
{
  "id": "24162050-8d90-4788-80d0-f7c8e24925a8",
  "name": "Design principles",
  "description": "The aim of Papote and the UI practices to keep when drawing or building its screens.",
  "dir": "",
  "sources": [ { "kind": "file", "path": "README.md" } ],
  "page": "wiki/design-principles.md"
}
```

| Field | Rule |
|---|---|
| `id` | a UUID v4, minted from `wasi:random`. Never changed: a page is renamed freely, so it is known by its id |
| `name` | trimmed, not empty, at most 200 characters; the label other pages link to. A name holding `#`, `|`, `[`, `]` or a control character (a line break) is refused when it is written (create, rename, adopt), because a `[[link]]` could not name it; an entry already named so still reads. An unlisted page whose first heading holds one is adopted under its file name |
| `description` | trimmed, may be empty, at most 10,000 characters |
| `dir` | the folder the page is filed in, `/`-separated, `""` for the top level. `\` is read as `/`; empty and `.` segments are dropped; a `..` segment is refused; at most 500 characters. A folder is a name to file pages under, not a place on disk |
| `sources` | an ordered list of three kinds ([below](#sources)); at most 500; a duplicate is dropped |
| `page` | where the page is, relative to the folder that holds the pages' folder, `/`-separated, first segment the pages' folder, a `.md` file, no `..`, not absolute, no drive |
| the page's text | not in the index; at most 200,000 characters, trimmed |

An entry that lacks `id` or `page` (an agent added it by hand) gets them the next time the index is read, and the index is written back with them. An entry's old `files` array of paths is read as file sources and never written; an entry's inline `documentation` is moved to its page. Two entries that name one page (compared ignoring case): the later one gets a page of its own, empty: it does not copy the first one's text. A page the index names that is not on disk is an empty page. A page file that is not UTF-8 text is read with U+FFFD in place of what is not, so every other page still opens, searches and writes; the plugin never replaces or moves such a page (a write that would is refused, [Safe writes](#safe-writes)), and deleting its entry still works.

### The page's file name

`wiki/<folder>/<name>.md`, each part made a file name: lowercase letters and digits, every run of anything else one `-`, at most 60 characters, never empty (`doc`), never a Windows device name (`con`, `prn`, `aux`, `nul`, `com1`–`com9`, `lpt1`–`lpt9` get `-doc`). When the name is taken (ignoring case) `-2`, `-3`… go before `.md`. A name is taken by a page the index lists and by any `.md` file on disk, so a new, renamed or moved page never takes the file of an unlisted page: it gets the next free name and the unlisted file stays as it is. The same holds for the page an entry that has none is given while the index is read, when that entry brings text of its own (an old inline `documentation`); an entry with no text may take the file already at its name, if that is UTF-8 text, as its page, and a non-UTF-8 file at the name is skipped for the next. Every write also checks that the file of a new page is still absent. A rename or a move gives the page a new file name; the old file goes once the index is written. The index's `page` is what counts: **an agent that edits a page's file in place never needs to know the rule**.

### Sources

What a page is written from. Stored tagged by kind; `title` is left out when empty.

| Kind | Stored | Checked and normalised |
|---|---|---|
| file | `{ "kind": "file", "path": "src/main.rs" }` | `/`-separated, relative to the workspace folder; `\` read as `/`; `.` and empty segments dropped; **refused** (not repaired) when absolute, naming a drive, climbing with `..`, or empty; at most 1,000 characters |
| url | `{ "kind": "url", "url": "https://…", "title": "…" }` | trimmed; `http://` or `https://` (any case), a host, no whitespace; at most 2,000 characters; the title trimmed, at most 200 |
| text | `{ "kind": "text", "text": "…" }` | trimmed, not empty, at most 4,000 characters: a note, a quote or a requirement, not a document |

The plugin never fetches or reads a source, so it needs no network permission.

### Limits

Only three sizes are settings (`maxPageChars`, `maxSources`, `searchMaxResults`, [Settings](#settings)); the field limits above are part of the format. **A limit applies when writing, never when reading:** Papote reads what is there and refuses only the write that would make it worse.

### Safe writes

- **Order:** the pages that changed, then the index, then the removal of pages no entry lists any more (and the folders they leave empty). A crash between leaves an index whose pages are all there.
- **Each file** is written to `<file>.tmp` and renamed over it, creating the folders ([[Files plugin]] does the same). A page is written only when its text differs from what was on disk.
- **The lock** (`.papote/wiki.lock`) is created exclusively and removed when the write ends; it holds a note naming the plugin and a token of that one write (a component has no process id). A writer waits for it at most 5 seconds, trying every 50 ms, then fails with *another change to the wiki is in progress; try again*. The lock is removed only while it still holds the writer's token: a writer whose lock was taken over leaves the new one alone.
- **A stale lock**, older than 30 seconds, is a crashed writer's and is taken over, by one waiter at a time: the one that creates `<folder>.lock.takeover` (`.papote/wiki.lock.takeover`) exclusively, finds the lock still stale under it, removes it and then the takeover file. A waiter that finds the takeover file leaves the lock to it; a takeover file older than 30 seconds is a crashed waiter's and goes. So two waiters that both saw the lock stale never both remove it, nor the fresh lock the first one then made.
- **Why a lock**, when the runner handles one message at a time: it is for the other writers of the same files that take it (a second window, another copy of the plugin). They take turns through the lock file. The wait is blocking, inside the 15-second handler timeout.
- **A writer that does not take the lock** (an agent's `files.write`, an editor) is caught by the fingerprint check instead. Each file the read looks at is fingerprinted (a hash of its bytes, or "absent"). Before the first write, every page the write replaces or removes and the index are checked to be as they were read, and each is checked again just before its own write. A file changed, made or removed since stops the write with *`<path>` changed while the wiki was being written, so the change was not made; try again* (reason `busy`), and nothing after it is written. A page whose removal finds it changed after the index is written stays on disk, as an unlisted page.
- **A page that is not UTF-8 text** is never replaced or moved: a write that would is refused with *`<path>` is not UTF-8 text, so the wiki does not write over it or move it: save it as UTF-8 text, then try again*. Deleting its entry, or any write that leaves it as it is, goes through.
- **Create** makes the state folder when there is none. **Every other change** in a workspace with no state folder finds no page (`no doc has id …`) and writes nothing.

### Unlisted pages

A `.md` file under the pages' folder, at any depth, that no entry lists is **unlisted** (the code says *orphan*). `list` returns it and the tab shows an **Unlisted pages** section. It is never listed or deleted by itself, and never written over. The person alone **adds** it (it gets the name of its first `# ` heading, or its file name; it is filed in its folder; the file stays where it is and as it is, byte for byte: CRLF, a BOM and trailing blank lines are kept) or **deletes** it (the file and the folders it leaves empty). A page that is not UTF-8 text is refused. It is not a tool: the agent tells the person.

## The agent's tools

Four tools, listed by `tools/list` and called with `tools/call` ([[Plugin SDK]]). The names are bare inside, `wiki.list` outside, `wiki__list` on the wire ([[Plugin manifest]]). A field the agent sends that the tool does not know is left out, not refused; a `null` counts as absent. A test compares the schemas to `backend/fixtures/tools.json`.

| Field | Schema | Description sent to the model |
|---|---|---|
| `id` | string | The page's id, as `list` gives it. |
| `name` | string | A short name, a few words; other pages link to it as `[[name]]`. |
| `description` | string | What the page covers, in one to three sentences. |
| `dir` | string | The folder the page is filed in, `/`-separated; `""` for the top level. |
| `sources` | array of `{ kind: "file"\|"url"\|"text", path?, url?, title?, text? }`, `kind` required | What the page is written from, in order. Given on update, it replaces the whole list. |
| `markdown` | string | The page, in Markdown. `[[Page name]]` links to another page. |

### `wiki.list`

No input. Lists the pages: for each its `id`, `name`, `description`, `dir`, `page` and `sources`, and the unlisted files. `page` is **relative to the workspace folder**, for `files.read`, `files.edit` and `files.write` ([[Files plugin]]). The index is read entry by entry: an entry that does not parse, has a `page` outside the wiki's folder, or an invalid `url` is skipped, kept in the index as written, and named under `problems` (left out when there is none). The skipped entry's page file then shows among the unlisted pages, and **Delete** there would delete it. The handler `list` also answers `rewriteLinks`.

```json
{ "docs": [ { "id": "24162050-…", "name": "Design principles", "description": "The aim of Papote…",
              "dir": "", "page": ".papote/wiki/design-principles.md",
              "sources": [ { "kind": "file", "path": "README.md" } ] } ],
  "orphans": [ { "page": ".papote/wiki/notes/draft.md", "path": "wiki/notes/draft.md", "title": "Draft" } ] }
```

### `wiki.create`

Required `name`, `description`, `markdown`; optional `dir`, `sources`. Adds a page at the end of the list under a new id, with its file. Returns `{ "id", "page" }`.

### `wiki.update`

Required `id`; every other field optional, **what is given changes, the rest is kept**. A new `name` carries the `[[links]]` to the page along, in every page, in the same write ([Links](#links)); a new `name` or `dir` moves the page's file; `sources` replaces the list. Returns `{ "id", "name", "page" }`. The page keeps its id and its place in the list.

### `wiki.delete`

Required `id`. Removes the entry and its file. Returns `{ "deleted": "<id>" }`. The tool is marked `hard-to-undo` in `confirm`, so each call is held on a confirmation card ([[Core tools and cards]]). `create` and `update` are not gated.

### Errors

A refusal is a tool result with `isError`, its text the message, so the model can correct the call and retry.

| When | Message |
|---|---|
| blank `name` | `doc name must not be empty` |
| over a limit | `a doc's name must be at most 200 characters` (likewise `description` 10000, `folder` 500, `documentation` 200000) |
| a bad source | `source 2 (url "example.com") is not valid: a URL must start with http:// or https:// and name a host`: its place counting from 1, its kind and the first 40 characters (`…` when cut), the reason |
| a source of no known kind | `source 1 is not a file ({"kind":"file","path":…}), a url ({"kind":"url","url":…}) or a text ({"kind":"text","text":…}): <what was wrong>` |
| a folder with `..` | `a doc's folder must be a path like backend/api, without .., got "a/../b"` |
| too many sources | `a doc may list at most 500 sources` |
| unknown id | `no doc has id <id>` |
| `id` missing or blank | `id is required: the page's id, as wiki.list gives it` |
| a name another page has (ignoring case and surrounding space) | `another page is already named "X"` |
| arguments of the wrong type | `invalid arguments: <what serde said>` |
| a name a link cannot name | `a doc's name must not hold #, |, [, ] or a line break, which a [[link]] to it would read as its heading, its label or its end: got "…"` |
| the lock is held | `another change to the wiki is in progress; try again` |
| a file changed since it was read | `<path> changed while the wiki was being written, so the change was not made; try again` |
| a write that would replace or move a page that is not UTF-8 | `<path> is not UTF-8 text, so the wiki does not write over it or move it: save it as UTF-8 text, then try again` |
| the Folder setting is outside `.papote` | `the Folder setting "docs/wiki" is outside .papote, the only folder the Wiki plugin may read and write; set Folder to a folder inside .papote, such as .papote/wiki` |
| the index is not JSON | `<path> is not a valid doc index` |
| a rename that overflows another page | the page's `documentation` limit message, and nothing is written: the links rewritten make that page longer |

### Where the tools write

The tools write in the workspace folder. The tab shows the workspace folder's wiki.

## Links

### Syntax

| Written | Means |
|---|---|
| `[[Page name]]` | the page of that name in this wiki |
| `[[Page name#Heading]]` | a heading of it. The slug rule (`links::heading_slug` in the backend and `views/slug.ts`, following the shell's `headingSlug` in `shell/src/state/markdownLinks.ts`): trim, lowercase, keep letters, marks, numbers, connector punctuation, spaces and `-`, turn each space into `-`, cut at 200 characters. So `[[Page#The Restart Button]]` and `[[Page#the-restart-button]]` reach the same heading. The backend approximates the mark and connector classes by their main Unicode blocks, so rare scripts may differ |
| `[[file:src/main.rs#16-17]]`, `[[run:dev]]`, `[[mockup:…]]` | links of other plugins, resolved by their owners ([[Core slot handlers]]) |

A page link is matched **by name, ignoring case and the spaces just inside the brackets**; by id too in the tab's address (`#/…/wiki/<id>`), which is what the tab writes, since an id survives a rename. A link with no scheme is a page of the wiki that owns the text; from anywhere else it is `wiki:Page name#Heading`.

### A rename carries the links along

When `update` changes the name, in the **same write** every page is relinked:

```mermaid
flowchart TD
    R[update with a new name] --> E{each page's text, line by line}
    E -->|inside a fenced block| K[kept as written]
    E -->|outside| I{inline code span?}
    I -->|yes| K
    I -->|no| M{"double-bracket link whose text, trimmed and lower-cased, equals the old name?"}
    M -->|yes| W["same link, new name"]
    M -->|no| K
```

- **Code is left as written:** a fenced block (three or more backticks or tildes, up to three spaces of indent) runs to a **bare** fence of the same character at least as long: a line with text after the run (an info string, ` ```rust `) never closes a block, so it is the block's text. The tab's heading scan (`views/model.ts`) follows the same rule; an inline code span runs to the next run of exactly as many backticks; with none, the backticks are plain text.
- **Left alone:** `[[Git tab extra]]`, `[[Git]]`, `[Git tab]`, `[[Git tab]` (a longer or shorter name, one bracket).
- `[[Old#Heading]]` and `[[Old|label]]` are relinked with the suffix or label kept.
- The relinked page is checked again like any edit: a longer name can take it past its size limit, and that refuses the rename.
- **The setting** **Rewrite links when a page is renamed** (`rewriteLinks`, default on) turns the rewrite off.

### The `wiki:` scheme

Fills `shell.link` for `wiki:` ([[Core slot handlers]]); the batched handler `resolveLink` answers each link:

| Link | Answer |
|---|---|
| `wiki:Runner#restarts` | `{ "route": "/w/<ws>/wiki/Runner", "target": { "heading": "restarts" }, "title": "Runner › restarts", "icon": "file-text" }` |
| a name no page has | `{ "error": "not-found", "message": "No page called Backlinks." }` |
| the workspace has no wiki folder | `{ "error": "unavailable" }` |

The route uses the page's **id** when it knows it, so a link survives a later rename. The tab accepts an id or a name, id first. A page the address names that no longer exists shows *No page is named “X” in <workspace>'s wiki*, with a way back. `resolveLink` reads without the write lock, as Ctrl K does, so a link on screen never fails as busy while an agent writes. Only when an entry waits for its id does it write the listing back, under the lock; if another writer holds the lock it answers from what it read, and routes a page whose id is not kept yet by its name. The plugin sends `linksChanged { "schemes": ["wiki"] }` after a write so links on screen resolve again.

## Diagrams and wireframes

Pages hold fenced `mermaid` blocks (flows, sequences, classes, ER) and `salt` blocks ([PlantUML Salt](https://plantuml.com/salt): a wireframe in rows, cells separated by `|`). The tab draws them when the Diagrams plugin is added to the workspace, and shows their text otherwise ([[Diagrams plugin]]). `ui-markdown` draws `[[links]]` as chips through `shell.link` ([[Remote rendering]]).

## The tab

### Layout

```salt
{+
{ [Search the wiki] | [Refresh] | [New page] }
{ All pages > Plugins }
{#
 Folders and pages
 [Plugins · 6 pages · 1 folder]
 [Design principles · "The aim of Papote…" · 3 sources · written]
 [Spec review · No description. · 0 sources · not written]
}
{+ Unlisted pages | "Pages in .papote/wiki/ that no entry lists…" | [Add to the wiki] | [Delete] }
}
```

The tab is the main page (`shell.tab` `wiki`); the **Pages** pane lent to the same tab (`bar: tab:wiki`) holds the folder tree and a search field.

| Where | What |
|---|---|
| **Listing** of a folder | a heading (the folder's name; *Wiki* at the top), a breadcrumb `All pages › plugin › specs`, a card for each subfolder (`N pages, M folders`), then a card for each page: its name (a link that opens it), description (*No description.* when empty), `N sources · written` or `not written` |
| header buttons | **Refresh** (reads the wiki again, for changes made outside the tab), **New page** |
| **New page** form | **Name** (required, 200), **Folder** (500, offers the folders in use, starts in the folder shown), **Description** (3 rows, 10,000), **Add page**, **Cancel**; Escape cancels; the page's text is written in the file editor, not here |
| **Settings** of a page | **Title** (200), **Excerpt** (the description, 10,000), **Folder** (500); a title another page has is refused; a rename hint shows when `rewriteLinks` is on |
| **Delete** | in place, no dialog: *Delete X? Its file, `<path>`, is deleted too.* |
| A page **open** | the Markdown, then **Sources** |
| **Edit** | opens the page's Markdown file in Files' editor (`file:` link). Always shown: a view cannot know which plugins the workspace has |
| **Sources (N)** | files (open in Files), URLs (open outside Papote), notes; **Remove**; **Add source** opens a dialog for one of the three kinds; **Edit sources** opens the index in the editor |
| **Unlisted pages** | the section above, with **Add to the wiki** and **Delete** for each, the delete confirmed in place |
| Right-click | a page card, an open page or a page in the Pages tree: **Edit**, **Settings…**, **Delete…**; a folder card or a folder in the tree: **Open**, **New page here**; an unlisted page: **Open file**, **Add to the wiki**, **Delete…** |
| States | *Loading the wiki…*; the error with **Try again**; *No pages yet. Add one, or have the agent write them from the code.*; no wiki folder; *No folder is named “X”* with **All pages**; a page that failed to load, with a way back |

**The address** (`/w/<ws>/wiki/…`, the part after the tab is the view's own, [[URL format]]): nothing = the top listing; `~folder/<a>/<b>` a folder (each part percent-encoded); `<id or name>[/<heading>]` a page and maybe a heading. A page named exactly `~folder` would be shadowed. `?new=1` opens the New page form (what the command `new` routes to). A heading in the address is scrolled to with `scrollTo { anchor }`; one the page does not have shows *<page> has no heading “X”*.

**Prepared conversations.** The plugin offers the place `wiki.page` (facts `id`, `name`, `dir`, `path`, `folder`) and ships **Update this page** (`update-page`) and **Write this page** (`write-page`), both with `choice: { agent: "wiki.writer" }`, and **Summarise this page** (`summarise-page`, no choice). A right-click on a page card or the open page, or the wand in the card's tool row, opens them ([[Prepared conversations]]).

### The Pages pane

**Pages** (`bar: tab:wiki`): the folder tree (folders open and close, the open page highlighted), a search field that lists matching pages as links, and **New page**. Its `when` is true only with a wiki folder.

### Search

Behaviour of `search.rs`, behind `search { q }` in the backend:

- A blank query matches nothing (the tab's route answers *the search needs a non-empty q*).
- A page matches when its **name, description, text, or a source's text, URL title or address** holds the query, ignoring case (one character folds to one character, so indexes into the folded text are indexes into the original). **File sources are not searched**.
- Ranked **name, then description, then text, then source**; pages of one rank stay in listing order. At most **50** hits are listed (`searchMaxResults`) and `total` counts them all.
- A hit is `{ id, name, dir, field, excerpt }`; the excerpt is one line, whitespace folded, 60 characters either side of the match, `…` where cut; for a name match, the start of the description.
- Ctrl K: a `shell.search` provider `pages` (group *Wiki*, handler `search.palette`, the page name and its folder as `detail`, `target` the `wiki:` link) ([[Core slot handlers]]). It takes no lock, and answers empty when the listing must be written back first.

## Guide and note

The manifest's `note` is a short line given to the model; `guide` is `GUIDE.md`, read by the core's `papote.guide` tool.

**`note`:**

> "Doc" or "wiki page" means a page of this workspace's Wiki: an index `wiki.json` and Markdown pages, made with the `wiki.*` tools. Call `guide` for `wiki` before creating or changing a page.

`GUIDE.md` says: "doc" means a wiki page; prefer the `wiki.*` tools; to change a long page read it with `files.read` and write it with `files.write` or `files.edit`, sending the version read; without the tools, add an entry to the `docs` array (`name`, `description`, `dir`, `sources`, `page`), leave out `id`, never change another entry's `id` or `page`; `sources` given to `update` replace the list; write only the index and the pages; hand wiki writing from the code to `wiki.writer`.

## The writer agent

`plugins/wiki/agents/writer.md`, listed under `agents` in the manifest, named `wiki.writer` outside ([[Agent protocol]]). It shows in the agent chip and Settings › Agents, and the **Update this page** and **Write this page** presets start it. It is a technical writer that documents what the code actually does.

- **Tools:** `wiki.*`, `files.read`, `files.search`, `files.edit`, `files.write`, `papote.guide`, `papote.run_trimmed`, `papote.read_output`, `papote.trim_log`, `papote.ask` (to ask the person when a name, a folder or a removal is theirs to choose), `papote.close`. No web tools exist, so a URL source is read only by what the person pasted.
- **The non-negotiable:** every command, path, flag, environment variable, port and endpoint it writes was verified in the repository, or is marked unconfirmed.
- **Scope:** it writes only the wiki's index and pages, and lists pages about things that no longer exist instead of deleting them. It reports unlisted files and neither adopts nor deletes them.

## Settings

Papote draws the form from the manifest ([[Plugin manifest]]); values live in `.papote/settings/wiki.json`, overrides only.

| Setting | Default | Meaning |
|---|---|---|
| **Folder** (`folder`) | `.papote/wiki` | `"format": "path"`, `"pathMode": "folder"`. Where the pages are; the index is beside it (`<folder>.json`). Relative to the workspace folder. Inside `.papote`, the granted root ([Permissions](#permissions)): a folder outside is refused by the plugin itself, with a message saying why ([Errors](#errors)). |
| **Rewrite links when a page is renamed** (`rewriteLinks`, advanced) | on | [Links](#a-rename-carries-the-links-along) |
| **Largest page** (`maxPageChars`, advanced) | 200,000 | characters; checked on write |
| **Most sources on a page** (`maxSources`, advanced) | 500 | checked on write |
| **Most search results** (`searchMaxResults`, advanced) | 50 | the pane and Ctrl K |

## Permissions

| Key | Content |
|---|---|
| `files.write` | `${workspace}/.papote`: the index, the pages, the lock and the temporary files. Read-write; `files.read` is not needed. A missing write root under `${workspace}` is created when the plugin starts ([[Plugin manifest]]), so `.papote/` appears in a workspace as soon as the plugin is added |
| `network`, `programs`, `secrets`, `embed`, `host` | none |

The grant is `.papote`, not `.papote/wiki`, because the index (`.papote/wiki.json`) and the lock (`.papote/wiki.lock`) sit outside the pages' folder and a root is a folder. **Folder must be inside `.papote`.** A path outside the component's granted folders never reaches Papote ([[Plugin sandbox]]), so no permission card could offer a grant for it: the plugin refuses a Folder outside `.papote` itself. Every handler and tool then answers *the Folder setting "docs/wiki" is outside .papote, the only folder the Wiki plugin may read and write; set Folder to a folder inside .papote, such as .papote/wiki* (reason `unavailable`); links answer `unavailable`, and the Ctrl K search answers nothing. The setting's description and `GUIDE.md` say so. Letting a Folder outside `.papote` work would need the host's help and is not built.

**No workspace folder:** the tab shows the core's text, the tools fail with *the workspace has no folder, so it has no wiki*.

## Backend

**A WebAssembly component written in Rust, `backend.kind: "wasm"`** ([[Plugin SDK]], [[Plugin anatomy]]). It lives in `plugins/wiki/backend/`, its own Cargo workspace, crate `papote-plugin-wiki`, built for `wasm32-wasip2` with `wit-bindgen` into `dist/backend/wiki.wasm` by `scripts/build-backend.mjs`; `cargo test` runs the logic natively.

| Module | Role |
|---|---|
| `doc.rs` | pure, no IO: `Doc::try_new`, `Source`, the normalisers, the name rule |
| `relink.rs` | pure: the `[[link]]` rewrite of a rename, code left as written |
| `search.rs` | pure; reads `searchMaxResults` |
| `store.rs` | create, update, delete and the errors, under the lock; `uuid` v4 from `wasi:random` |
| `listing.rs` | reads the index entry by entry and each page (a non-UTF-8 page as far as it reads), fingerprints every file read, gives a page to an entry that has none |
| `write.rs` | writes it back: pages, then the index, then the removals, each file checked to be as read |
| `layout.rs`, `fsio.rs` | where the files are and the page file names; `std::fs` reads, writes through a temporary file, the walk of the pages |
| `lock.rs` | the lock file, its token and the takeover of a stale one; the clock and the sleep are injected so the 5 s and 30 s rules are testable |
| `links.rs` | the `[[link]]` rewrite, `heading_slug`, `resolveLink`, `search.palette` |
| `orphans.rs` | unlisted pages; `adopt` and `deleteOrphan` refuse (`NotAnOrphan`) the page of a kept invalid index entry, which is not adoptable |
| `rpc.rs`-style handler in `plugin.rs` | the methods a view calls: `list`, `get { id }`, `create`, `update`, `delete { id }`, `search { q }`, `adopt { page }`, `deleteOrphan { page }`, `resolveLink`, `newPage`; a failure answers with `reason`: `not-found`, `invalid`, `busy` or `storage` |
| `tools.rs` | answers `tools/list` and `tools/call` |

`list` answers `{ docs, orphans, file }`, with each doc's `written` (its page is not empty) and no page text; `get` adds the Markdown.

**Views** are TypeScript bundled by esbuild into `dist/views/`: `tab.ts`, `pages.ts`, with `shared/types.ts` and `test/`. They call the backend with `call`, follow a write by the plugin's `pushEvent("changed")` and read again when the tab is shown; there is no file watcher.

## Tests

`cargo test` in `plugins/wiki/backend/`, `vitest` in `plugins/wiki/` (with a stand-in shell, `test/fakeShell.ts`).

- **Backend:** limits count characters, not bytes; a file source outside the project (`/etc/passwd`, `C:\Windows\win.ini`, `../secret`) is refused; a URL needs a host (`ftp://`, `example.com`, `javascript:alert(1)` are refused); 501 sources are refused; `relink` follows a rename, ignores case, leaves code as written; an edit changes only what it names; an entry without `id` or `page` gets them; unlisted pages at any depth, adopted byte for byte or deleted; a page outside the wiki folder is refused; two racing writers take turns; a lock held past 5 s is *busy*, one older than 30 s is taken over; the tools' names and schemas equal `fixtures/tools.json`; a duplicate name is refused; a limit lowered below an existing page stops a write, not a read; a create or a rename never writes over an unlisted page; a Folder other than `.papote/wiki` gives `F.json`, `F.lock` and `page` relative to its parent; a Folder outside `.papote` is refused by every call, saying why; a page that is not UTF-8 opens and is never written over or moved, and every other page still writes; a page an agent writes between the read and the write stops the write, as does an index edited by hand, a rename never carries off a page edited meanwhile, and a file made meanwhile at a new page's name is not written over; a page named while the index is read never takes an unlisted file, and the second entry naming a page gets an empty page of its own; a stale lock is taken over by one waiter only, and a writer whose lock was taken over leaves the new one; a name a link cannot name is refused when written but still read; a fence with an info string does not close a code block; links resolve while another writer holds the lock; 60,000 sources are de-duplicated in linear time.
- **Views** against the stand-in shell: Add and Remove of a source read the page again first, so a source an agent added since the page opened is kept; the Pages pane asks one search at a time, the keys typed meanwhile as one latest query; listing, folder and breadcrumb, New page, settings refusing a duplicate title, delete in place, sources, unlisted pages, the `~folder` and `<id>/<heading>` addresses, the states, the menus and `search.palette`.
