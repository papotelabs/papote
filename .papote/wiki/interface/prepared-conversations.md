# Prepared conversations

A **prepared conversation** is a new conversation started from a place in the app, with a preset **setup** (agent, provider, model, effort) and a preset **prompt** filled from what the person clicked on. It is offered by a **magic wand** (a button and right-click items). The conversation opens with the prompt in its composer, **not sent**: the person edits it and presses Send. It is for people who use Papote, and for plugin authors who want to ship "Explain these lines" or "Update this page" without writing a view call.

The rules: setup is the conversation's own choice; presets come from plugins and from the person; the prompt is a template; the shell always prefills and never sends. Mockups: [papote/generic#prepared-conversations](../../../.papote/design/papote/generic/prepared-conversations.html), and for the `start` wand [papote/generic#prepared-conversations-start](../../../.papote/design/papote/generic/prepared-conversations-start.html).

## What the person sees

| Where | What |
|---|---|
| A right-click menu whose place has presets | A block of items with a wand icon, one per preset, e.g. **Explain these lines** |
| A **wand button** next to a surface's `⋯` button, or in a view's tool row | Opens a small list of the presets of that place; one click on a preset starts it |
| The new conversation | Opens in the conversation panel with the prompt in the composer and the setup on the choice chip, cursor at the end of the text |
| **Settings › Prepared conversations** | Every preset, from plugins and the person's own; add, edit, hide, reset, and a "Show the wand button" switch per place |

## Concepts

| Term | Meaning |
|---|---|
| **Preset** | One prepared conversation: a `title`, an `icon`, the **one place** it is offered at (never several), a **setup** and a **prompt template**. Shipped by a plugin or written by the person |
| **Setup** | A `ChoicePatch`: `agent`, `provider`, `model`, `effort` (`low`, `medium`, `high`, `max`, or `null` for the provider's default). All optional: an absent field takes the default, as in `conversation.create`. `approvalMode` is not part of a setup |
| **Place** | Where a preset is offered, named as `shell.menu` names it (`files.tree-row`, `pane:git:changes/item`). A place carries **facts** (its `context`) |
| **Placeholder** | `{name}` in the template, replaced by a fact of the place when the preset is clicked |
| **Wand** | The two-tone wand icon ([The wand icon](#the-wand-icon)): the button, and the icon of the menu items |

## Building blocks it uses

| Fact | Where |
|---|---|
| `conversation.create { workspace?, choice?: ChoicePatch }`; `choice` is checked as `conversation.choose` is: an unknown agent, a provider not configured or a model the provider does not offer is refused with `-32602`, and the message lists what is available | `crates/papote-server/src/rpc.rs` (`ConversationCreateParams`), `crates/papote-core/src/engine/choose.rs` |
| `ChoicePatch` has `agent`, `provider`, `model`, `effort` (`Option<Option<Effort>>`: `null` goes back to the default), `approvalMode`; unknown fields are refused (`deny_unknown_fields`) | `crates/papote-core/src/choice.rs` |
| A draft is a shell-side store: `draftOf(conversation)` / `setDraft(conversation, text)`, keyed by conversation id, read by the composer. There is no backend method for a prefill: create, then `setDraft`, then navigate | `shell/src/state/drafts.ts`, `shell/src/ui/dock/Composer.tsx` |
| A list row's `menuContext` over **1,024 bytes of JSON is dropped whole**, not cut: the menu opens with no facts | `shell/src/ui/plugins/RemoteList.tsx` (`MAX_MENU_CONTEXT`) |
| The code editor's `selection` event gives `{ anchor, head, lines, chars }` and **no text**: the buffer is the shell's | `shell/src/editor/EditorSurface.tsx`, [[Code editor widget]] |
| A `file:` link carries a line range (`file:server/src/runner/restart.rs#16-17`); Files' agent tool `files.read` takes a range | [[Files plugin]] |
| `shell.widget` is declared but not served, so the wand is drawn by the shell, never by a plugin | [[Plugin manifest]] |
| The icon set is a fixed table (`ICONS`, in `shell/src/ui/lib/Icon.tsx`); the logo's orange is the CSS variable `--logo-acc: #ff7043` (`shell/src/styles/theme.css`) | |
| `workspace.delete` removes the rows of every per-workspace table in one transaction (`ROWS_OF_A_WORKSPACE`) | `crates/papote-store-sqlite/src/workspaces.rs` |

The agent's own tool for the same hand-off, `propose_conversation`, is specified in [[Learning from conversations]] and [[Core tools and cards]].

## The contribution

A preset is a fourth alternative of the `shell.menu` entry, not a new slot. It has what a menu entry has: a `place`, a `title`, an `icon`, a `group`, a `priority` and a `when` with `context`. Reusing the entry gives the right-click item for free, and the places that exist (`files.tree-row`, `files.editor-tab`, `pane:<id>/item`…) offer presets as they are.

A `shell.menu` entry with `prepared` has **exactly one** of `command`, `handler`, `submenu` or `prepared`. Its value:

| Field | Meaning |
|---|---|
| `prompt` | The template (Markdown text, up to 10,000 characters), with `{placeholders}`; `{{` and `}}` write a literal brace |
| `choice` | The setup, a `ChoicePatch` subset: `agent`, `provider`, `model`, `effort`. Optional |
| `title` (the entry's) | The label, in the menu and in Settings |
| `icon` (the entry's) | The icon in the menu; **default `wand`**. A preset may name another |

`id`, `place`, `title`, `icon`, `group`, `priority`, `when` are the entry's own ([[Plugin manifest]]). `keys` and `danger` are refused: a preset has no keyboard shortcut; it is reached by the wand and the right-click menu only.

### Example: Files, on a selection of code

```json
{
  "offer": {
    "editor-selection": {
      "kind": "menu",
      "context": { "path": "string", "from": "integer", "to": "integer", "lines": "string", "link": "string", "selection": "string" }
    }
  },
  "contribute": {
    "shell.menu": [
      {
        "id": "explain-lines",
        "place": "files.editor-selection",
        "title": "Explain these lines",
        "group": "ask",
        "prepared": {
          "prompt": "Explain what these lines of {path} ({lines}) do and why:\n\n{selection}",
          "choice": { "effort": "medium" }
        }
      }
    ]
  }
}
```

### Example: Wiki, on a page

```json
{
  "offer": {
    "page": { "kind": "menu", "context": { "id": "string", "name": "string", "dir": "string", "path": "string" } }
  },
  "contribute": {
    "shell.menu": [
      {
        "id": "update-page",
        "place": "wiki.page",
        "title": "Update this page",
        "group": "ask",
        "prepared": {
          "prompt": "Update the wiki page “{name}” ({path}) from the code it lists as sources. Keep its name, folder and sources, correct what is out of date, add what is missing.",
          "choice": { "agent": "wiki.writer" }
        }
      }
    ]
  }
}
```

`wiki.writer` is the Wiki plugin's agent ([[Wiki plugin]]). When the workspace lacks the agent, the preset opens with the workspace's default agent and a note, as in [Errors](#errors).

### Places

| Place | Offered by | Facts | How it is drawn |
|---|---|---|---|
| `files.editor-selection` | Files | `path`, `from`, `to` (file line numbers), `lines` (`"16-17"`, `"16"` for one line), `link` (`file:<path>#16-17`), `selection` (the selected text) | The code editor widget has a `menu` prop naming the place. The **shell** computes the facts from its buffer and opens the menu on right-click with a non-empty selection |
| `files.editor` | Files | `path`, `link` (`file:<path>`) | The open file's header row (the breadcrumb row) names the place; its wand sits at the row's end. Preset: **Explain this file** |
| `wiki.page` | Wiki | `id`, `name`, `dir`, `path` (the page's Markdown file, relative to the workspace) | A page card and the open page set `menu="wiki.page"` and `menuContext`; a right-click anywhere on them opens the presets, and their tool row has `wandSlot` |
| `start` | The shell | `workspace` only | The New-conversation form's wand and Home's prompt (none with No workspace); only `{workspace}` and `{plugin}` can be placeholders. A place that takes only presets: any other kind of entry there is refused |
| `files.tree-row`, `files.editor-tab`, `pane:<pane>/item`, `tab:<tab>/title`, `conversation/message` | Existing | as in [[Plugin manifest]] | A preset may name them |

## Placeholders

**The facts are the place's `context`, plus facts the shell always adds.** A placeholder names one fact.

| Fact | Source | Always there |
|---|---|---|
| `{workspace}` | The workspace's slug | yes |
| `{plugin}` | The id of the plugin that shipped the preset (`own` for the person's) | yes |
| `{path}`, `{dir}`, `{link}`, `{lines}`, `{from}`, `{to}`, `{name}`, `{id}` … | The place's `context` | only those the place declares |

The set per place is the `context` its owner declared with `offer` (Files' `tree-row` declares `path`, `dir`, `link`; `editor-tab` declares `path`, `dirty`, `others`, `right`; both are in `plugins/files/plugin.json`). A boolean fact prints `true` or `false`. Placeholder names are lowercase letters, digits, `-` and `_`.

**What a selection gives the prompt is the plugin's choice.** A plugin may provide the selected text as a fact (`{selection}`), or only a reference (`{path}`, `{lines}`, `{link}`), which the agent reads with `files.read`. Files provides the text for `files.editor-selection`.

The text does not travel through a view's `menuContext` (capped at 1,024 bytes, and the plugin's worker never has the text). The **shell fills `selection` itself** from the editor's buffer when the menu or the wand opens, and adds it to the request's facts in memory (the `MenuRequest` of `shell/src/state/shellMenu.ts`) with `path`, `from`, `to`, `lines` and `link`. Nothing is sent to the plugin. The text is that of the buffer, unsaved edits included.

**Limits** (fixed, not settings): 2,000 characters per fact, 4,000 for `selection` (with a final line "(cut: N more characters)"), 10,000 per prompt. A long selection is better named by reference (`{link}`): a preset may use both.

### When a fact is missing, too large, or unknown

| Case | What happens |
|---|---|
| A placeholder names a fact the place does not declare | The manifest reader refuses a plugin's preset at a place whose facts it knows (`check_place_facts`: `start`, `conversation/message`, a tab's or pane's title, and the plugin's own `offer` entry of kind `menu`), with the unknown name in the message. **Not checked**: a preset on another plugin's menu, and a plugin's own place the reader cannot know (a pane's `/item`, whose view sets the row's `menuContext`). In Settings, a person's preset shows the error under the field and cannot be saved |
| A declared fact is **absent at click time** (the row's `menuContext` was dropped over 1 KB, or the fact is optional) | The item is shown **disabled** with `detail` "needs `path`"; nothing starts. The wand list greys it the same way. A wiki page with a very long folder and path may push its `menuContext` over the cap, and its presets then show disabled |
| A fact is longer than its limit | Cut with `…`; the whole prompt is cut at 10,000 and the person is told by a line at the end of the composer text |
| A fact holds `{` or a placeholder-looking text | Printed as is: the template is expanded once, left to right, never again |
| A lone `{` or `}` in the template | Refused; write `{{` or `}}` |

## The manifest reader (`crates/papote-core/src/plugin/prepared.rs`)

- `choice` is a `ChoicePatch`; the reader refuses an `approvalMode` in it (`check_setup`), and an unknown field of `prepared`.
- `keys` and `danger` on a preset are refused ("a `prepared` item has no `keys`", "is never `danger`").
- `start` takes only presets ("takes only `prepared` items").

## The person's presets

### What can be changed

| Change | How |
|---|---|
| **Hide** a preset (a plugin's or their own) | A switch; a hidden preset is in Settings, not in the menu or the wand |
| **Override** a plugin preset's title, icon, prompt, setup | Edit it; only the fields that differ are kept, and a **Reset** drops the override. A plugin update that changes the shipped prompt does not move an overridden one (as with a keymap) |
| **Add** their own | A preset with **one** place chosen from the places known in the workspace, a title, an icon, a prompt and a setup. To use a prompt at another place the person copies the preset |
| **Which places show the wand button** | Per place: a switch **Show the wand button** (default on for a place with at least one visible preset); the right-click items follow the preset, not this switch. There is no per-preset switch |

Presets are not reordered in Settings; the order of `group` and `priority` applies, and the stored `order` is honoured when set.

### Storage and scope

**Each workspace has its own list** of the person's presets and overrides; a preset of one workspace is never offered in another. A prompt and a model are a person's taste, kept in Papote's database, not in a folder the team shares: what the team shares is what a plugin ships. A person who wants the same preset in two workspaces adds it in each. Plugin presets are listed for the plugins added to the workspace.

**Table** `prepared_presets (workspace, id, body)` (migration 19, `WITHOUT ROWID`; `crates/papote-store-sqlite/src/prepared_presets.rs`), listed in `ROWS_OF_A_WORKSPACE`: a deleted workspace's presets go with it and cannot come back. `body` is the `PresetChange` JSON.

| Field | Meaning |
|---|---|
| `workspace` | The slug, the table's key |
| `id` | `<plugin>.<entry id>` for an override; `own.<n>` for a preset of their own, numbered within the workspace |
| `place`, `title`, `icon`, `prompt`, `choice` | Present for their own; for an override only the fields that differ. An override's `choice`, when set, replaces the shipped setup whole (`{}` means the workspace's defaults) |
| `hidden`, `order` | Kept for any preset |
| `wandHidden` | On a row `place:<place>` (not a preset): the place's "Show the wand button" switch is off |

A preset whose plugin is gone is kept and shown dimmed in Settings (the plugin may return), as a binding is.

### Methods (`crates/papote-core/src/presets/`, `engine/presets.rs`, `crates/papote-server/src/prepared_methods.rs`)

- `prepared.list`, `prepared.set`, `prepared.reset`, `prepared.delete`. **Each answers the whole merged list** `{ presets, gone, added, wandHidden }` (the shell replaces its copy). `added` holds the ids given to the presets a `set` created, and is empty for the other methods. A malformed change is `-32602` and changes nothing; an unknown workspace is `-32001`.
- **`PreparedPreset`** carries `id`, `plugin`, `place`, `title`, `icon`, `prompt`, `choice`, `group`, `priority`, `when`, `hidden`, `order`, `edited` and `missing[]`: the setup fields the workspace lacks (`{ field, value }`, field `agent`, `provider` or `model`), for Settings to flag. `gone` lists the changes of presets no plugin of the workspace ships now. `wandHidden` is the list of places whose switch is off.
- **`delete`** on a plugin preset drops all the person's changes to it (hidden and order too); on an own preset it removes it. **`reset`** drops title, icon, prompt and setup and keeps `hidden` and `order`; on an own preset it is refused ("delete it instead").
- **Limits:** 200 presets per call (`MAX_CHANGE`), 200 own per workspace (`MAX_OWN`), a title of at most 120 characters.
- The model is checked against the named provider, else the workspace's default provider; without any provider it is not judged.
- **Topic:** each change is published at `["prepared", id]` of the `workspace/<slug>` topic (`null` when a row goes); the snapshot holds the person's raw changes there, the merged list is `prepared.list`'s.
- **Plugin places for Settings:** `PluginView.menuPlaces: { place, context: string[] }[]` (`crates/papote-core/src/plugin/view.rs`; `bindings/MenuPlace.ts`): each place a plugin offers, with the names of its facts (`workspace` and `plugin` are not listed).

## Settings › Prepared conversations

A category at `/settings/prepared-conversations`, label **Prepared conversations**, icon `wand`, group **Papote**, after **Keyboard shortcuts**. **It lists the presets of the workspace the Settings window is open on**, as **Agents** lists that workspace's agent defaults, and says so in its heading ("Presets of *<workspace name>*"). Code: `shell/src/ui/settings/PreparedConversations.tsx`, `PreparedRow.tsx`, `PreparedEditor.tsx`, `PreparedPrompt.tsx`, `shell/src/state/preparedSettings.ts`.

```salt
{+
{ [Add a preset] | "Search presets" }
{#
 Place | Preset | Setup | Shown
 "files.editor-selection" | "Explain these lines" · Files | "medium effort" | [X]
 "wiki.page" | "Update this page" · Wiki | "wiki.writer" | [X]
 "files.tree-row" | "Review this folder" · you | "Assistant · balanced" | [ ]
}
{+ Edit "Explain these lines" | Title | Icon | Prompt | Agent | Provider | Model | Effort | [Save] | [Reset] }
}
```

- **Rows** are grouped by place, plugin presets and the person's own together, each marked with its source (**Files**, **you**) and **Edited** when an override exists. Each place has its **Show the wand button** switch (a card under the list). The editor replaces the list on the same page (no address of its own).
- **The editor** has Title, Icon (the shell's icon set), Prompt (a text area; the placeholders of the place are listed under it as chips that insert `{name}`), and the four setup fields as the choice chip's panel offers them ([[Providers]]): Agent, Provider, Model, Effort, each defaulting to "Default". The places a person can pick, and their facts, come from `PluginView.menuPlaces`.
- **Validation** is live: an unknown placeholder, an agent or model the choice options do not list, a prompt over 10,000 characters. A kept value the workspace no longer offers can be saved: the row is **flagged** ("agent `x` not in this workspace", also for a provider or model) and the preset still opens at click time with the workspace's defaults ([Errors](#errors)). A newly chosen value that is not offered is refused.
- **Reset** drops an override; **Delete** removes the person's own, with no confirmation; a plugin's preset can only be hidden.

## The wand button and the menu items

### Menu items

- A preset is an ordinary `shell.menu` entry, so it is drawn in the **block of the plugin that shipped it**, after the plugin's own items, under a separator. The person's own presets go in a block headed **Papote**, last.
- Inside a block, presets come in the order the person set, else `group` then `priority`. Each has the wand icon unless it names another.
- A preset alone is enough for a place to have a menu. A preset lacking a fact is greyed with the detail "needs lines" (the missing facts, comma-separated).
- **Keyboard:** the items are reached as every menu item is: right-click, the **Menu** key or **Shift+F10** opens the menu, arrow keys move, Enter picks ([[UI component guidelines]]). A preset has no key of its own.
- The items carry a `data-menu-item` id `prepared.<plugin>.<entry id>`.

Code: `shell/src/state/preparedMenu.ts`, `preparedPresets.ts`, `api/preparedWire.ts`, `ui/plugins/ShellMenu.tsx`.

### The wand icon

The **two-tone wand**: a **stick in the text colour** (`currentColor`), a **filled four-point star** and **two sparks** in the logo's orange, `#ff7043`. It is the wand on every button and the default `icon` of a preset (name `wand`). It is drawn by `shell/src/ui/lib/wandIcon.tsx`; the star and sparks use `var(--logo-acc)`, so the orange follows the theme's logo colour. It is the one icon with a second colour. Settings' category icon and the New-conversation form's button use the same name.

### The wand button

The wand is **drawn by the shell, never by a plugin**, so every plugin's presets look and behave alike and no view needs a new slot.

| Surface | Where the wand is | How it knows its presets |
|---|---|---|
| A **list row** with a `⋯` button (Files' tree rows, a pane's rows) | Beside the `⋯` button, shown on hover and focus, out of the Tab order (the row's Menu key offers the same presets) | The row's `menu` place and `menuContext` |
| A **pane's head** | In the head's tools, beside `⋯` | `pane:<id>/title` |
| The **code editor** | A wand at the edge of the visible part of the selection, while any of it is on screen; plus the right-click items | The editor's `menu` prop |
| The code editor's **header** (the breadcrumb row) | A wand at the end of the row for the whole file: place `files.editor`; preset **Explain this file** | The row's `menu` and `menuContext`, set by the Files view (`views/headMenu.ts`) |
| **Any plugin view** | **The shell adds the wand to any `ui-stack`, `ui-row` or list row that has a `menu` place offering at least one visible preset**, at the end of the node's children. **No `wand` prop on `ui-button`**: a view names a place with `menu` and `menuContext` | The node's `menu` place and `menuContext` |
| The **New-conversation form** and Home's prompt | A wand beside the Start button listing the presets of the place `start` (facts: `{ workspace }` only), e.g. **Plan a feature**, **Review my changes** | The place `start`, offered by the shell |

- **No wand** on header tabs or `ui-tabs` tabs: their right-click menus carry the presets. A place whose switch is off, or whose presets are all hidden, draws no wand.
- **One press, one preset:** a wand with exactly one startable preset starts it on press; otherwise it opens a list of the place's visible presets (origin and setup on a second line) that ends with **Configure…**, which opens Settings › Prepared conversations. A press on a disabled item does nothing and says why in its `detail`.
- The button has the accessible name **Start a prepared conversation** and a tooltip with the preset's title when there is one preset.
- **`wandSlot`** (boolean on `ui-stack` and `ui-row`; [[Remote rendering]]): a node with `wandSlot` draws the wand of the **nearest enclosing node that names a `menu` place**, at the end of its children; that node then draws no wand of its own, and its right-click covers the whole node (`wandSlots.ts`: each stack, row and list row is a host linked to the host it sits in; a slot claims the nearest named one). A lent view starts afresh: a slot never reaches a host of the page around it.
- **In the code editor** the right-click menu holds the editor's own items, then the presets, then **Configure…**. Keyboard: Menu key or Shift+F10 (Tab indents). A selection that ends at the start of a line leaves that line out. Code: `shell/src/editor/selectionFacts.ts`, `selectionPresets.ts`, `placePresets.ts`, `SelectionWand.tsx`; SDK `CodeEditorProps.menu`.

Code: `ui/plugins/WandButton.tsx`, `NodeWand.tsx`, `wandSlots.ts`, `ui/dock/StartForm.tsx`, `HomePrompt.tsx`.

## From click to a prefilled conversation

```salt
{+
{ "1 click on a preset" }
{ "2 the shell expands {placeholders} from the place's facts" }
{ "3 conversation.create { workspace, choice }" }
{ "4 setDraft(id, prompt)" }
{ "5 navigate to the conversation: the prompt is in the composer" }
}
```

Code: `shell/src/state/prepared.ts`, `preparedFlow.ts`, `preparedStart.ts`, `preparedNotes.ts`, `shell/src/ui/dock/PreparedNote.tsx`.

1. **Click.** The preset, the place and its facts are known (the menu request holds `workspace`, `place`, `context`: `MenuRequest` in `shell/src/state/shellMenu.ts`).
2. **Expand** the template in the shell (no backend call). A fact that is missing was already shown as a disabled item; if it vanished since, the click stops with a danger toast and creates nothing.
3. **`conversation.create { workspace, choice }`** with the preset's setup, **after dropping from it what the workspace lacks**: the shell checks `agent`, `provider` and `model` against the workspace's options (`conversation.choices { workspace }`, the lists the new-conversation form uses) and leaves out each field the workspace does not offer, so `create` takes the workspace's default for it. If that request fails, the shell uses what it holds (the workspace's agents if listed, the providers); an unknown list is not checked. **Effort is not checked.** If `create` still answers `-32602`, nothing is created and the call is retried once with an empty `choice`; the note then lists everything the preset named.
4. **Prefill:** `setDraft(id, prompt)` on the shell's draft store, which the composer reads. When step 3 replaced something, the conversation opens with a **note** above the composer ("Agent wiki.writer is not in this workspace: the default, Assistant, was used."). The note can be dismissed, is dropped when a message is sent, and is kept in `localStorage` under `papote.prepared-note.<conversation id>`. Once a session, when Home’s conversation list first loads, the notes of conversations no longer in it (deleted) are removed (`pruneNotes`, with the same pass as the drafts of [[Conversations and agents]]), and a note is never stored empty.
5. **Open:** the current address with `?c=<id>` added when the window shows that workspace, Home or the conversations view; otherwise `/w/<ws>?c=<id>` ([[URL format]]). It does not use `conversationHref`, whose answer for the frame's own workspace drops the tab and its path. The composer takes the focus with the cursor at the end of the text; the **choice chip** shows the setup.

### Where it opens

In the **conversation panel** of the window the click happened in (the dock), over whatever the person was looking at: the file, the page and the tab stay where they are, so the editor selection is still on screen while the prompt is read. No new tab and no new window.

### Keeping the draft (`shell/src/state/drafts.ts`)

- The draft is kept in `localStorage`, key `papote.draft.<conversation id>`, through `shell/src/state/browserStorage.ts`. It is written after a **300 ms** debounce and flushed on `pagehide`; an empty text removes the key at once. A refused or full storage falls back to memory only.
- It survives a reload and a restart, for every unsent draft, not only prepared ones. It is **per machine and per webview origin**: another device, or the dev copy on another Vite port, does not see it.
- Dropped on send and when the conversation is deleted (`dropDraft` in `client.ts`). A conversation restored by undo comes back **without** its draft. Images are not kept.
- **A prepared conversation is never sent for the person.** It has no message until the person presses Send, and **is kept in the list** like any other, with its draft; nothing removes it, not a reload, a restart or a time limit.

## Errors

| Case | What the person sees |
|---|---|
| The setup names an agent, provider or model the workspace lacks | **It opens anyway**: the missing fields are dropped from the `choice`, the workspace's default is used for each, and the new conversation shows a note saying what was replaced. No toast, no refusal. In Settings the preset's row is flagged |
| The workspace has no provider configured | The usual toast with the core's message from `create`; nothing is created |
| A placeholder the preset names is unknown | Cannot reach a click: refused when the manifest is read or the preset saved. A preset that slipped through (a plugin update dropped a fact) is disabled with `detail` "needs `<fact>`" |
| A missing fact, a malformed brace or a failed `create` | A danger toast; nothing is created and no partial prompt is made |
| `create` fails because the server is away | The usual connection toast; no conversation, no draft |
| `create` succeeds and the navigation fails | The conversation exists with its draft; it opens from the list with the prompt in place |

## Shipped presets

- **Files** (`plugins/files/`): `explain-lines` (`choice: { effort: "medium" }`) and `write-tests` on `files.editor-selection`; `explain-file` on `files.editor` (facts `path`, `link`). The plugin sets the full place name (`menu: "files.editor-selection"`, in `views/filePane.ts`) and no `menuContext`. Its `offer` declares `from` and `to` as `integer`.
- **Wiki** (`plugins/wiki/`): place `wiki.page`, facts `id`, `name`, `dir`, `path`. Presets `update-page` and `write-page` (`choice: { agent: "wiki.writer" }`) and `summarise-page` (no choice). The page card and the open page name the place; their tool row has `wandSlot` (`views/listing.ts`).
