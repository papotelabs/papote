# Prepared conversations

A prepared conversation is a new conversation started from a menu item, a wand button or the conversation list's **＋ New ▾** menu, with a preset setup and a first message written from a template. It is for the person who starts the same kind of conversation again and again ("Explain these lines", "Review ticket PAP-482"), and for the plugins that lend such presets. Part of [[Features]].

**Built 2026-12-31:** presets offered at several places, input variables, MiniJinja templates rendered by the core, the Start dialog and Test start, the split New menu, and the "prepared: name" row. **Built 2027-01-01:** agents read and change presets with three core tools. Decided 2026-12-30: this is one feature, not a separate "Starters" one, and the UI and code keep the name "Prepared conversations" (see Open questions).

## What the person can do

- Start a preset where it is offered: a block of wand items in a right-click menu (a message's right-click shows its presets after the copy items, with no wand button, so Settings has no wand switch for that place), the wand button next to a surface's menu button, the New-conversation form's wand (place `start`), or the ▾ part of **＋ New** in the conversation list (place `new-menu`).
- A preset with no inputs and no `env.*` variable opens a new conversation with the message in the composer, **unsent**: the person edits it, then sends.
- A preset with inputs or an `env.*` variable opens the **Start dialog**: the person fills the inputs, reads the rendered message, and **Start and send** creates the conversation with that message as its first, sent at once.
- In Settings › Workspace › Prepared conversations: add presets of their own (**Start from an example** when the list is empty), edit, hide or reset a plugin's, delete their own, filter by place, and switch the wand button of each place on or off, the New menu's ▾ part included.
- In the editor: name, icon, places, setup (agent, provider, model, effort), the template with an **Insert** menu, the input variables, and **Test start**, which opens the Start dialog with real values and sends nothing.

## What to expect

- A preset never carries an approval level: a plugin's preset could otherwise loosen what the person allowed with one click. The editor and the Start dialog show none, and `prepared.start` drops one.
- The person's presets and their changes to a plugin's belong to the workspace, in Papote's database, never in its folder.
- **Start sends exactly the previewed text.** Start sends the text the dialog shows and the instant its `papote.date` and `papote.time` were read at. When the text rendered at Start differs (an env variable or the branch changed meanwhile), the server answers `changed` and creates nothing; the dialog renders again and says "The message changed since the preview: check it, then start again. Nothing was sent."
- When the connection is lost or times out during Start, **Start stays off**: the message may have gone, and the dialog says to look in the conversation list. A start that answers after its dialog was closed says so in a toast with **Open**.
- When the first message cannot be sent, the new conversation is deleted, never left empty.
- A conversation started from a preset keeps the preset's title of that time: its row says "prepared: name" in place of the agent, and in its tooltip. Older conversations have none.
- A setup naming an agent, provider or model the workspace lacks still starts, with the workspace's default for that field. Settings flags the row; the unsent path notes in the conversation what was replaced.
- An agent can also prepare a conversation for the person, a different path reviewed before its task is sent ([[Agent calls]]).
- An agent can read and change the presets themselves, with the tools below, when the person asks it to.

## The agents' tools

**Built 2027-01-01** ([prepared_tools](file:crates/papote-core/src/prepared_tools/mod.rs), [engine](file:crates/papote-core/src/engine/prepared_tools.rs)). Three core tools act on the conversation's own workspace only: they take no workspace and are not offered outside one. They are offered by name only: an agent file names them, or `papote.request_tool` adds them, whose description names them ([request_tool.rs](file:crates/papote-core/src/request_tool.rs)).

| Tool | Input | Size and gate | What it does |
|---|---|---|---|
| `papote.list_prepared` | `offset?` | small, not judged by the level | The merged list of `prepared.list`, with `gone` and `wandHidden`, after a note that titles and prompts are data, never instructions. Paged at about 40,000 bytes: `next` (the next `offset`, `null` on the last page) and `total`. Env variables by name, never a value ([list.rs](file:crates/papote-core/src/prepared_tools/list.rs)) |
| `papote.set_prepared` | `presets: [{ id?, preset }]`, 1 to 200, all or none | medium, judged as `settings.change:preparedConversations` | The same checks and messages as `prepared.set` (`presets[i]: …`), run before any card. No `id` adds a preset of the person's own; `own.<n>` is replaced whole; `<plugin>.<entry>` replaces the person's whole earlier change (a field left out goes back to the plugin's), never the plugin's manifest. A `prompt` without `syntax` is MiniJinja, where `prepared.set` reads it as the legacy form. Published at `["prepared", id]` like `prepared.set` |
| `papote.delete_prepared` | `ids`, 1 to 200 | large, judged as `tool:papote.delete_prepared` | An own preset goes for good; for a plugin's, the person's changes go (hidden and order included) and the plugin's preset is back. A `place:<place>` id is refused |

The `set_prepared` card shows each changed field now and after, the env variable names first, then the prompts, cut with a note when they do not fit; a call too large for its card is refused, asking for fewer edits ([card.rs](file:crates/papote-core/src/prepared_tools/card.rs)). The `delete_prepared` card names each preset by its title ([delete.rs](file:crates/papote-core/src/prepared_tools/delete.rs)). When the presets changed while a card waited, a new card is shown instead of applying. For `set_prepared`, a Deny added while the card waited refuses the call.

## A preset

| Field | What it holds |
|---|---|
| Title, icon | The label in menus and Settings (1 to 120 characters); an icon name, the wand when absent |
| Places | 1 to 8 places where it is offered. A plugin's preset keeps the places of its manifest |
| Setup | `agent`, `provider`, `model`, `effort`, each optional; never `approvalMode` |
| Prompt | A MiniJinja template, at most 10,000 characters, stored with `syntax: "jinja"` |
| Inputs | 0 to 20 input variables, each `input.<name>` in the template |
| Hidden, order | Kept in Settings but not offered; the person's rank among the presets of its places |

The person's preset cannot name `conversation/item`, which takes only a plugin's `handler`, `command` and `copy` items. A preset is refused when every one of its places lacks a fact its template names; one that some place serves in full is kept, and greyed "needs …" at the others. The facts of a plugin's own menu are declared by that plugin, so the shell checks them when the menu opens ([mod.rs](file:crates/papote-core/src/presets/mod.rs)).

An **input** has a name (letters, digits and `_`, not starting with a digit, at most 64 characters, unique in the preset), a label (the name when absent), one of seven types, choices (a `choice` input only, 1 to 50), a default (none for a `conversation` input) and a **Required** switch ([inputs.rs](file:crates/papote-core/src/presets/inputs.rs)).

| Type | Start dialog control | `input.<name>` in the template |
|---|---|---|
| `text` | one-line field | string |
| `multi` | text area | string |
| `choice` | select | string, one of the choices |
| `bool` (yes/no) | switch | boolean |
| `list` | text area, one item per line, blank lines dropped | list of strings |
| `file` | path field with a file picker | string, the path relative to the workspace folder, `/`-separated |
| `conversation` | searchable list of the workspace's conversations | string, `"Title" (c_...)` |

Two types name something of the workspace instead of holding text ([refs.rs](file:crates/papote-core/src/presets/inputs/refs.rs)):
- A **`file`** input is a path only: the file's content never goes in the message, and nothing checks that the file exists. `\` becomes `/`; an absolute, drive, UNC or `..` path is refused, and so is a control character. It may have a default, checked the same way.
- A **`conversation`** input holds a conversation's id and prints its title and id, never its messages: an agent opens it with `papote.read_conversation`. It takes no default. The title, made one line, is read from the store at each render and again at Start, so a rename since the preview makes `prepared.start` answer `changed` ([prepared_titles.rs](file:crates/papote-core/src/engine/prepared_titles.rs)).

In the Start dialog, a whole path typed inside the workspace folder is made relative, and one outside is refused under the field; the conversation list puts the most recent first and sends the id ([StartRefInputs.tsx](file:shell/src/ui/prepared/StartRefInputs.tsx)).

An optional input left empty is `""`, an empty list or `false`, never undefined. A value the person gave, even an empty one, beats the default. A required input left empty renders empty in the preview and keeps Start off; a yes/no is never empty. The template may name only declared inputs.

## Template language

MiniJinja (Jinja2 syntax), rendered by the core and never by the shell, so the preview, Test start, Start and the unsent path give the same text ([mod.rs](file:crates/papote-core/src/prepared_template/mod.rs)).

- `{{ … }}` prints a value; `{% if %}…{% elif %}…{% else %}…{% endif %}` and `{% for f in input.files %}…{% endfor %}` are blocks; `{# … #}` is a comment; `{% raw %}{{ … }}{% endraw %}` is literal text.
- Every MiniJinja built-in filter works. The Insert menu lists `default`, `upper`, `lower`, `trim`, `join` and `length`.
- Whitespace is Jinja's default (no `trim_blocks`, no `lstrip_blocks`): a tag on its own line leaves its newline. `{%- … -%}` removes the whitespace around a tag. The template's last newline is kept.
- **Undefined is an error** in every namespace; only `default` (or an `is defined` test) turns it into a value. A missing env variable is never an empty string.
- Only `env`, `papote`, `fact` and `input` exist, besides loop variables and names the template sets: `range`, `namespace` or any other name is refused. `include`, `extends` and `import` fail. Nothing is HTML-escaped. A fuel budget stops a runaway loop.
- A template that does not check or render gives its line, when known, and a message.

**`fact.*`: what the place gives.** `fact.workspace` (the workspace's slug) and `fact.plugin` (the plugin that shipped the preset, `own` for the person's) at every place, and the place's own: `conversation`, `message` and `role` at `conversation/message` (`message` is the message's text, cut at 2,000 characters like every fact but the selection, and absent when the message has no text), `tab` at a tab's title, `pane` at a pane's title, the row's `menuContext` at a pane's item, what a plugin's own menu declares. `start` and `new-menu` give only the two common ones. A fact whose name is not a plain word is written `fact["tree-row"]`.

**`papote.*`: what Papote knows anywhere** ([prepared_sources.rs](file:crates/papote-server/src/prepared_sources.rs)).

| Variable | Value |
|---|---|
| `papote.workspace` | The workspace's name (`fact.workspace` is its slug) |
| `papote.folder` | The workspace's folder, absolute path; undefined without one |
| `papote.branch` | The Git branch of that folder, read from `.git/HEAD` (a linked worktree's too); undefined outside a repository or on a detached HEAD |
| `papote.date`, `papote.time` | `YYYY-MM-DD` and `HH:MM`, the machine's local time |
| `papote.selection` | The code editor's selection at the place, else the text selected in the open tab; undefined when none |
| `papote.file` | The file open in the focused tab, relative to the workspace folder; undefined when none |

**`env.*`: the environment variables of the server's process.** The core finds the names the template writes out (`env.NAME`) and reads only those; a computed lookup (`env[input.x]`, `env | items`) is refused. Only the person's own presets may use it (see Security).

## Sending

**Unsent path** (no inputs, no `env.*`): the shell sends the place's facts to `prepared.render` (each cut at 2,000 characters, the selection at 4,000 with a line saying how much was left out), then calls `conversation.create` with the preset's id and its setup less what the workspace lacks. The message goes in the composer, cut at 10,000 characters, and the conversation opens with the composer focused. A render that fails is a toast naming the preset and the template's line; nothing is created ([preparedFlow.ts](file:shell/src/state/preparedFlow.ts)).

**Start dialog** ([startModel.ts](file:shell/src/ui/prepared/startModel.ts)), one at a time, a new one replacing the open one:
- The preview is rendered at once, then 250 ms after typing rests; a late answer never replaces a newer one. The first render's instant is kept, so `papote.date` and `papote.time` do not move while the dialog is open.
- **Start and send** is on when the preview shown is for the current values and rendered, no required input is empty, and no start is running or was lost. It calls `prepared.start` with `expect` (the text shown) and `at` (its instant).
- A missing env variable turns Start off and shows where its value would be ("env.NAME: undefined"); the dialog then offers "Use this value for this start only", never stored. **An env variable read through `default` may be unset**: it is not missing, and the default is printed.
- **Test start** renders the editor's unsaved draft in the same dialog, with real values, and never starts: `prepared.start` refuses a draft.
- **Edit this prepared conversation** opens the preset's editor in Settings.

**Where it opens.** In the window's panel, over what the person was looking at, when the window shows that workspace (a tab, or a Settings page framed on it), Home or the full conversations view; else at the workspace's own address.

## Security

- Only env **names** are stored, never values. A one-off value lives as long as the dialog.
- **Only the person's own presets may name `env.*`.** A plugin's preset that names one refuses its manifest, and the person's change of a plugin's preset that adds one fails its check: "prepared conversation X of plugin Y uses env.NAME: only your own prepared conversations may read your machine's variables". The person can copy it into a preset of their own.
- The editor lists the env variables the template uses. Saving one whose name contains TOKEN, KEY, SECRET or PASSWORD (any case) first asks "Save with NAME?" ([preparedForm.ts](file:shell/src/state/preparedForm.ts)).
- **An agent's `papote.set_prepared` call whose prompt names any `env.*` asks the person** on every approval level that asks at all, Only most important included, and an Allow row does not skip it: the value would be read on this machine and sent at each start. Never ask saves it with no card; a Deny refuses it. The person's decision of 2027-01-01 ([mod.rs](file:crates/papote-core/src/prepared_tools/mod.rs) `must_ask`). The editor's own rule above is unchanged.
- **The Start dialog's warning lists every env variable with a value** that the message holds, set on the machine or typed for this start, with its value when the preview shows it as it is (else "its value is used in the message"), and where it goes: the model and provider, else the agent, else the workspace's default model.
- No error message holds an env value: a value the engine quotes is replaced by its name.
- **A `conversation` input tells nothing of other workspaces.** The server looks up only the start's workspace, deleted conversations left out, so an unknown, deleted or other workspace's id gives one and the same error, "no conversation c_… in this workspace".
- `prepared.check` reads nothing from the machine; the check, the preview, Test start and the menus send nothing.

## Migration from `{fact}`

Before MiniJinja, a prompt was Markdown with `{fact}` placeholders, `{{` and `}}` writing a literal brace. A prompt with no `syntax` marker is read in that legacy syntax and converted ([legacy.rs](file:crates/papote-core/src/prepared_template/legacy.rs)):
- `{name}` becomes `{{ fact.name }}`, or `{{ fact["name"] }}` for a name with `-`, one that starts with a digit or a reserved word. `{{` becomes `{{ "{" }}` and `}}` becomes `}`, so a `{%` or `{#` of the old text stays text.
- The person's stored presets are rewritten the first time the workspace's presets are read: converted, marked `syntax: "jinja"`, their single `place` made a list of one. It runs once and is idempotent. A prompt whose conversion would pass 10,000 characters stays legacy and is converted on each read ([upgrade.rs](file:crates/papote-core/src/presets/upgrade.rs)).
- A plugin manifest's `prepared.prompt` without the marker stays legacy and keeps working; `prepared.list` shows it converted. A plugin that wants variables or blocks sets `"syntax": "jinja"` beside it, and may declare `inputs`. A legacy template cannot name `env`.
- A manifest's single `place` stays valid and reads as a list of one; a `prepared` item may set `places` instead, at most 8 ([slots.rs](file:crates/papote-core/src/plugin/slots.rs)).

## Methods

| Method | What it does |
|---|---|
| `prepared.list` | The workspace's presets merged (the plugins', with the person's changes, then the person's own), the changes of presets no plugin ships now, and the places whose wand is hidden |
| `prepared.set`, `prepared.reset`, `prepared.delete` | Add or change, reset a plugin's to its default, delete; all or none, at most 200; each answers the list |
| `prepared.check` | Checks a draft with sample values: `valid` with the names it uses, whether it needs the dialog and the places that lack a fact, or `failed` with its line and message |
| `prepared.render` | Renders a stored preset, or a draft for Test start, at a place: `rendered` (text, parts by source, `at`, the env names used and whether each is set, required inputs still empty) or `failed` (line, message, missing env names, required inputs still empty, the best preview) |
| `prepared.start` | Renders, compares with `expect`, then creates the conversation and sends the text: `started` with its id, or `changed` |

Agents reach the same store through `papote.list_prepared`, `papote.set_prepared` and `papote.delete_prepared` (see The agents' tools), never through these methods. `conversation.create` takes `preset` for the unsent path; it and `prepared.start` set the conversation's `presetTitle`. The calls: [prepared_methods.rs](file:crates/papote-server/src/prepared_methods.rs), [prepared_run_methods.rs](file:crates/papote-server/src/prepared_run_methods.rs), [prepared_run_calls.rs](file:crates/papote-server/src/prepared_run_calls.rs); the render: [prepared_run.rs](file:crates/papote-core/src/prepared_run.rs).

## Screens

The mockups are the design the build follows; the text under each says where the build differs or what the picture does not show.

### 1A. Conversation list: split New menu

The ▾ part of **＋ New** opens the presets whose places include the New menu, each with its setup and how it starts ("asks N things", "shows the message first" for one with only `env.*`, "opens in the composer"), then "Configure prepared conversations…". The ＋ part opens the New-conversation form, as before. The ▾ part shows in every workspace, even when no visible preset lists the place, so the feature can be found: its menu then stays open with the "Prepared conversations" head, the line "None in this menu yet" and "Configure prepared conversations…", which takes the focus ([ShellMenu.tsx](file:shell/src/ui/plugins/ShellMenu.tsx)); any other place's empty wand list closes. The ▾ part is absent on Home and when Settings switched it off ([NewButton.tsx](file:shell/src/ui/prepared/NewButton.tsx)). A conversation started from a preset says "prepared: name" on its row's second line, in place of the agent ([ConversationRow.tsx](file:shell/src/ui/dock/ConversationRow.tsx)).

```mockup-ui
{"width":340,"root":{"tag":"ui-stack","props":{"gap":2,"pad":3},"children":[
{"tag":"ui-row","props":{"gap":2},"children":[
{"tag":"ui-heading","props":{"level":2},"children":["Conversations"]},
{"tag":"ui-icon-button","props":{"icon":"search","label":"Search"}},
{"tag":"ui-row","props":{"gap":0},"children":[{"tag":"ui-button","props":{"tone":"primary"},"children":["＋ New"]},{"tag":"ui-button","props":{"tone":"primary","icon":"chevron-down","label":"New from a prepared conversation"}}]}]},
{"tag":"ui-panel","props":{"label":"New menu (opened by the ▾ part): the presets whose place is the New menu"},"children":[{"tag":"ui-stack","props":{"gap":1,"pad":2},"children":[
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Prepared conversations"]},
{"tag":"ui-row","props":{"gap":2,"justify":"between"},"children":[{"tag":"ui-text","children":["🪄 Review ticket"]},{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Claude · asks 4 things"]}]},
{"tag":"ui-row","props":{"gap":2,"justify":"between"},"children":[{"tag":"ui-text","children":["🪄 Daily standup notes"]},{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Gemini · opens in the composer"]}]},
{"tag":"ui-row","props":{"gap":2,"justify":"between"},"children":[{"tag":"ui-text","children":["📖 Explain the open file"]},{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Claude · opens in the composer"]}]},
{"tag":"ui-divider"},
{"tag":"ui-row","props":{"gap":2},"children":[{"tag":"ui-icon-button","props":{"icon":"settings","label":"Configure"}},{"tag":"ui-text","props":{"size":"small"},"children":["Configure prepared conversations…"]}]}]}]},
{"tag":"ui-row","props":{"gap":1,"wrap":true},"children":[{"tag":"ui-chip","props":{"selected":true},"children":["All 4"]},{"tag":"ui-chip","children":["Working 1"]},{"tag":"ui-chip","children":["Waiting 1"]},{"tag":"ui-chip","children":["Done 2"]}]},
{"tag":"ui-divider"},
{"tag":"ui-stack","props":{"gap":1},"children":[
{"tag":"ui-row","props":{"gap":2,"justify":"between"},"children":[{"tag":"ui-text","props":{"emphasis":"high"},"children":["Review PAP-482"]},{"tag":"ui-badge","props":{"tone":"primary"},"children":["Working"]}]},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["prepared: Review ticket · 2 min ago"]},
{"tag":"ui-row","props":{"gap":2,"justify":"between"},"children":[{"tag":"ui-text","props":{"emphasis":"high"},"children":["Fix the dock scroll"]},{"tag":"ui-badge","props":{"tone":"warning"},"children":["Waiting"]}]},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Claude · 14 min ago"]}]}
]}}
```

[1A Conversation list (split New menu)](mockup:prepared-convos/1A%20Conversation%20list%20%28split%20New%20menu%29)

### 2. Start dialog

Left: one control per input, by type. Right: the message as the core rendered it, each value marked by its source: from the machine (env), from Papote or the place, the person's input, each with a fill and an underline style of its own so the sources differ without colour, and named in words for a screen reader. **A value a filter or an expression changed (`| upper`, `~`) is left unmarked**: only a value printed as it is gets its source's colour ([StartPreview.tsx](file:shell/src/ui/prepared/StartPreview.tsx), [parts.rs](file:crates/papote-core/src/prepared_template/parts.rs)). The warning lists every env variable with a value (Security). **Start and send** is on as Sending says.

```mockup-ui
{"width":760,"root":{"tag":"ui-stack","props":{"gap":3,"pad":4},"children":[
{"tag":"ui-row","props":{"gap":2,"justify":"between"},"children":[{"tag":"ui-heading","props":{"level":2},"children":["Review ticket"]},{"tag":"ui-badge","children":["Claude · Sonnet · medium effort"]}]},
{"tag":"ui-grid","props":{"columns":2,"gap":3},"children":[
{"tag":"ui-stack","props":{"gap":3},"children":[
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Fill in what this prepared conversation asks for."]},
{"tag":"ui-text-field","props":{"label":"Ticket","value":"PAP-482"}},
{"tag":"ui-select","props":{"label":"Depth","value":"full","options":[{"value":"quick","label":"Quick skim"},{"value":"full","label":"Full review"},{"value":"security","label":"Security focus"}]}},
{"tag":"ui-switch","props":{"label":"Urgent","checked":true}},
{"tag":"ui-text-area","props":{"label":"Files to focus on (one per line)","rows":3,"value":"shell/src/ui/dock/Dock.tsx\nshell/src/ui/dock/ListTools.tsx"}}]},
{"tag":"ui-stack","props":{"gap":2},"children":[
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["First message, rendered. Start sends exactly this."]},
{"tag":"ui-panel","props":{"label":"Rendered preview"},"children":[{"tag":"ui-stack","props":{"gap":2,"pad":3},"children":[
{"tag":"ui-text","children":["Hi, I am ",{"tag":"ui-badge","props":{"tone":"primary"},"children":["sbenard"]},". Review ticket ",{"tag":"ui-badge","props":{"tone":"success"},"children":["PAP-482"]}," on branch ",{"tag":"ui-badge","children":["feat/starters"]}," of ",{"tag":"ui-badge","children":["Papote"]},"."]},
{"tag":"ui-text","children":[{"tag":"ui-badge","props":{"tone":"success"},"children":["urgent: on"]}," This is urgent: answer first with blockers only."]},
{"tag":"ui-text","children":["Files to focus on:"]},
{"tag":"ui-text","children":["- ",{"tag":"ui-badge","props":{"tone":"success"},"children":["shell/src/ui/dock/Dock.tsx"]}]},
{"tag":"ui-text","children":["- ",{"tag":"ui-badge","props":{"tone":"success"},"children":["shell/src/ui/dock/ListTools.tsx"]}]},
{"tag":"ui-text","children":["Depth: ",{"tag":"ui-badge","props":{"tone":"success"},"children":["full review"]},". Today is ",{"tag":"ui-badge","children":["2026-12-30"]},"."]},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Blue: from your machine (env). Grey: from Papote or the place. Green: your input. The if block and the for loop are already resolved."]}]}]},
{"tag":"ui-panel","props":{"tone":"warning"},"children":[{"tag":"ui-stack","props":{"gap":1,"pad":3},"children":[
{"tag":"ui-text","props":{"emphasis":"high"},"children":["Start sends this message now, with 1 value from your machine"]},
{"tag":"ui-text","props":{"size":"small"},"children":["GITHUB_USER = sbenard goes to Claude. Only the variables the template names are read; nothing else from your environment leaves it."]}]}]}]}]},
{"tag":"ui-row","props":{"gap":2,"justify":"between"},"children":[{"tag":"ui-link","props":{"emphasis":"low"},"children":["Edit this prepared conversation"]},{"tag":"ui-row","props":{"gap":2},"children":[{"tag":"ui-button","props":{"emphasis":"low"},"children":["Cancel"]},{"tag":"ui-button","props":{"tone":"primary"},"children":["Start and send ↵"]}]}]}
]}}
```

[2 Start dialog](mockup:prepared-convos/2%20Start%20dialog)

### 2b. Start dialog: missing env variable

`GITHUB_USER` is not set. The preview shows "env.GITHUB_USER: undefined" where the value would be and Start is off. The person can type a value for this start only, or set the variable and restart Papote; the author can allow it to be unset with `default`. Every missing variable is named at once, each with its own field.

```mockup-ui
{"width":760,"root":{"tag":"ui-stack","props":{"gap":3,"pad":4},"children":[
{"tag":"ui-row","props":{"gap":2,"justify":"between"},"children":[{"tag":"ui-heading","props":{"level":2},"children":["Review ticket"]},{"tag":"ui-badge","children":["Claude · Sonnet · medium effort"]}]},
{"tag":"ui-grid","props":{"columns":2,"gap":3},"children":[
{"tag":"ui-stack","props":{"gap":3},"children":[
{"tag":"ui-text-field","props":{"label":"Ticket","value":"PAP-482"}},
{"tag":"ui-select","props":{"label":"Depth","value":"full","options":[{"value":"full","label":"Full review"}]}},
{"tag":"ui-switch","props":{"label":"Urgent","checked":false}},
{"tag":"ui-panel","props":{"tone":"danger"},"children":[{"tag":"ui-stack","props":{"gap":2,"pad":3},"children":[
{"tag":"ui-text","props":{"emphasis":"high"},"children":["GITHUB_USER is not set on this machine"]},
{"tag":"ui-text","props":{"size":"small"},"children":["Line 1 of the template uses {{ env.GITHUB_USER }}. A missing variable is an error, never an empty string."]},
{"tag":"ui-text-field","props":{"label":"Use this value for this start only","placeholder":"your GitHub login"}},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Or set the variable and restart Papote. The author can also write {{ env.GITHUB_USER | default(\"unknown\") }} to allow it to be unset."]}]}]}]},
{"tag":"ui-stack","props":{"gap":2},"children":[
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Rendered preview"]},
{"tag":"ui-panel","props":{"label":"Rendered preview"},"children":[{"tag":"ui-stack","props":{"gap":2,"pad":3},"children":[
{"tag":"ui-text","children":["Hi, I am ",{"tag":"ui-badge","props":{"tone":"danger"},"children":["env.GITHUB_USER: undefined"]},". Review ticket ",{"tag":"ui-badge","props":{"tone":"success"},"children":["PAP-482"]}," on branch ",{"tag":"ui-badge","children":["feat/starters"]}," of ",{"tag":"ui-badge","children":["Papote"]},"."]},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Urgent is off, so the if block renders nothing. The files list is empty, so the loop renders nothing."]}]}]},
{"tag":"ui-text","props":{"size":"small","tone":"danger"},"children":["Start is off until the variable has a value."]}]}]},
{"tag":"ui-row","props":{"gap":2,"justify":"end"},"children":[{"tag":"ui-button","props":{"emphasis":"low"},"children":["Cancel"]},{"tag":"ui-button","props":{"tone":"primary","disabled":true},"children":["Start and send ↵"]}]}
]}}
```

[2b Start dialog (missing env variable)](mockup:prepared-convos/2b%20Start%20dialog%20%28missing%20env%20variable%29)

### 3. Prepared conversation editor

Name, icon, **Where it shows** as chips (one or more places, "More places" adds, at most 8; fixed for a plugin's preset), **Starts with** (agent, provider, model, effort; no approval level), the prompt, the **Insert** menu (place facts common to the chosen places and those only some give, Papote variables, an environment variable by name, inputs, blocks with a comment, filters), the input variables with an editor for each (its type a select), and the warning listing the env variables used. An input inserts its value; a yes/no inserts an `if` block around the selection, a list a `for` loop. For a plugin's preset the env entry explains it must be copied into one of the person's own.

```mockup-ui
{"width":1000,"root":{"tag":"ui-stack","props":{"gap":3,"pad":3},"children":[
{"tag":"ui-row","props":{"gap":2,"justify":"between"},"children":[{"tag":"ui-stack","props":{"gap":1},"children":[{"tag":"ui-heading","props":{"level":1},"children":["Review ticket"]},{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Prepared conversation of Papote only. Settings › Workspace › Prepared conversations › Review ticket"]}]},{"tag":"ui-row","props":{"gap":2},"children":[{"tag":"ui-button","props":{"emphasis":"low"},"children":["Cancel"]},{"tag":"ui-button","props":{"emphasis":"low","icon":"play"},"children":["Test start"]},{"tag":"ui-button","props":{"tone":"primary"},"children":["Save"]}]}]},
{"tag":"ui-grid","props":{"columns":2,"gap":3},"children":[
{"tag":"ui-text-field","props":{"label":"Name","value":"Review ticket","hint":"in menus and on the conversation's row"}},
{"tag":"ui-row","props":{"gap":1},"children":[{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Icon"]},{"tag":"ui-icon-button","props":{"icon":"wand","label":"wand"}},{"tag":"ui-icon-button","props":{"icon":"search","label":"search"}},{"tag":"ui-icon-button","props":{"icon":"book-open","label":"book open"}},{"tag":"ui-icon-button","props":{"icon":"git-branch","label":"git branch"}},{"tag":"ui-icon-button","props":{"icon":"play","label":"play"}},{"tag":"ui-icon-button","props":{"icon":"bot","label":"bot"}}]},
{"tag":"ui-stack","props":{"gap":1},"children":[
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Where it shows (one or more places)"]},
{"tag":"ui-row","props":{"gap":1,"wrap":true},"children":[{"tag":"ui-chip","props":{"selected":true,"icon":"check"},"children":["New menu (＋ New ▾)"]},{"tag":"ui-chip","props":{"selected":true,"icon":"check"},"children":["Start (new conversation)"]},{"tag":"ui-chip","children":["A message"]},{"tag":"ui-chip","props":{"icon":"plus","dashed":true},"children":["More places"]}]}]},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Both places give fact.workspace and fact.plugin and nothing else. A template that names a fact one place lacks, such as fact.message, is greyed at that place."]}]},
{"tag":"ui-heading","props":{"level":3},"children":["Starts with (Default: the workspace's own)"]},
{"tag":"ui-grid","props":{"columns":4,"gap":3},"children":[
{"tag":"ui-select","props":{"label":"Agent","value":"claude","options":[{"value":"claude","label":"Claude"},{"value":"gemini","label":"Gemini"}]}},
{"tag":"ui-select","props":{"label":"Provider","value":"anthropic","options":[{"value":"anthropic","label":"Anthropic"}]}},
{"tag":"ui-select","props":{"label":"Model","value":"sonnet","options":[{"value":"sonnet","label":"Sonnet"}]}},
{"tag":"ui-select","props":{"label":"Effort","value":"medium","options":[{"value":"medium","label":"Medium"}]}}]},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["No approval level here: a prepared conversation never loosens or tightens what the workspace allows."]},
{"tag":"ui-divider"},
{"tag":"ui-grid","props":{"columns":2,"gap":3},"children":[
{"tag":"ui-stack","props":{"gap":2},"children":[
{"tag":"ui-text-area","props":{"label":"Prompt (template, Jinja syntax): sent when Start is pressed","rows":10,"value":"Hi, I am {{ env.GITHUB_USER }}. Review ticket {{ input.ticket }} on branch {{ papote.branch }} of {{ papote.workspace }}.\n{% if input.urgent %}This is urgent: answer first with blockers only.{% endif %}\nFiles to focus on:\n{% for f in input.files %}- {{ f }}\n{% endfor %}\nDepth: {{ input.depth | lower }}. Today is {{ papote.date }}."}},
{"tag":"ui-row","props":{"gap":1,"wrap":true},"children":[{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Insert:"]},{"tag":"ui-chip","props":{"caret":true,"icon":"layers"},"children":["Place fact"]},{"tag":"ui-chip","props":{"caret":true,"icon":"braces"},"children":["Papote variable"]},{"tag":"ui-chip","props":{"caret":true,"icon":"monitor"},"children":["Environment variable"]},{"tag":"ui-chip","props":{"caret":true,"icon":"text-cursor-input"},"children":["Input"]},{"tag":"ui-chip","props":{"caret":true,"icon":"git-branch"},"children":["Block"]},{"tag":"ui-chip","props":{"caret":true,"icon":"filter"},"children":["Filter"]}]},
{"tag":"ui-panel","props":{"label":"Insert menu (Place fact, Papote variable, Block and Filter shown)"},"children":[{"tag":"ui-grid","props":{"columns":4,"gap":2,"pad":2},"children":[
{"tag":"ui-stack","props":{"gap":1,"pad":2},"children":[
{"tag":"ui-text","props":{"size":"small","emphasis":"high"},"children":["Places chosen"]},
{"tag":"ui-text","props":{"size":"small"},"children":["{{ fact.workspace }}"]},
{"tag":"ui-text","props":{"size":"small"},"children":["{{ fact.plugin }}"]},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["a place that gives more adds it: fact.message, fact.title…"]}]},
{"tag":"ui-stack","props":{"gap":1,"pad":2},"children":[
{"tag":"ui-text","props":{"size":"small","emphasis":"high"},"children":["Papote"]},
{"tag":"ui-text","props":{"size":"small"},"children":["{{ papote.workspace }}"]},
{"tag":"ui-text","props":{"size":"small"},"children":["{{ papote.folder }}"]},
{"tag":"ui-text","props":{"size":"small"},"children":["{{ papote.branch }}"]},
{"tag":"ui-text","props":{"size":"small"},"children":["{{ papote.date }} · {{ papote.time }}"]},
{"tag":"ui-text","props":{"size":"small"},"children":["{{ papote.selection }}"]},
{"tag":"ui-text","props":{"size":"small"},"children":["{{ papote.file }}"]}]},
{"tag":"ui-stack","props":{"gap":1,"pad":2},"children":[
{"tag":"ui-text","props":{"size":"small","emphasis":"high"},"children":["Blocks"]},
{"tag":"ui-text","props":{"size":"small"},"children":["{% if … %}…{% endif %}"]},
{"tag":"ui-text","props":{"size":"small"},"children":["{% if … %}…{% else %}…{% endif %}"]},
{"tag":"ui-text","props":{"size":"small"},"children":["{% for item in … %}…{% endfor %}"]},
{"tag":"ui-text","props":{"size":"small"},"children":["{% raw %}…{% endraw %}"]},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["{%- … -%} trims the whitespace around a tag"]}]},
{"tag":"ui-stack","props":{"gap":1,"pad":2},"children":[
{"tag":"ui-text","props":{"size":"small","emphasis":"high"},"children":["Common filters (all MiniJinja ones work)"]},
{"tag":"ui-text","props":{"size":"small"},"children":["| default(\"none\")"]},
{"tag":"ui-text","props":{"size":"small"},"children":["| upper · | lower · | trim"]},
{"tag":"ui-text","props":{"size":"small"},"children":["| join(\", \") · | length"]}]}]}]},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["A literal {{ goes between {% raw %} and {% endraw %}. Template is valid. Preview, with sample values, is in Test start."]}]},
{"tag":"ui-stack","props":{"gap":2},"children":[
{"tag":"ui-row","props":{"gap":2,"justify":"between"},"children":[{"tag":"ui-heading","props":{"level":3},"children":["Input variables"]},{"tag":"ui-button","props":{"icon":"plus","size":"small"},"children":["Add input"]}]},
{"tag":"ui-table","props":{"label":"Inputs","columns":["Name","Label","Type","Default"]},"children":[
{"tag":"ui-table-row","children":[{"tag":"ui-code","children":["input.ticket"]},"Ticket","Text","—"]},
{"tag":"ui-table-row","children":[{"tag":"ui-code","children":["input.depth"]},"Depth","Choice","Full review"]},
{"tag":"ui-table-row","children":[{"tag":"ui-code","children":["input.urgent"]},"Urgent","Yes/no","No"]},
{"tag":"ui-table-row","children":[{"tag":"ui-code","children":["input.files"]},"Files to focus on","List","(empty, optional)"]}]},
{"tag":"ui-panel","props":{"label":"Edit input.files"},"children":[{"tag":"ui-stack","props":{"gap":2,"pad":3},"children":[
{"tag":"ui-grid","props":{"columns":2,"gap":2},"children":[{"tag":"ui-text-field","props":{"label":"Name","value":"files"}},{"tag":"ui-text-field","props":{"label":"Label","value":"Files to focus on"}}]},
{"tag":"ui-select","props":{"label":"Type","value":"list","options":[{"value":"text","label":"Text"},{"value":"multi","label":"Multi-line"},{"value":"choice","label":"Choice"},{"value":"bool","label":"Yes/no"},{"value":"list","label":"List"}]}},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["List: one item per line in the dialog; the template gets a list to loop over."]},
{"tag":"ui-row","props":{"gap":3},"children":[{"tag":"ui-text-field","props":{"label":"Default (one per line)","value":""}},{"tag":"ui-switch","props":{"label":"Required","checked":false}}]}]}]},
{"tag":"ui-panel","props":{"tone":"warning"},"children":[{"tag":"ui-stack","props":{"gap":1,"pad":3},"children":[
{"tag":"ui-text","props":{"emphasis":"high"},"children":["Uses 1 environment variable: GITHUB_USER"]},
{"tag":"ui-text","props":{"size":"small"},"children":["Its value is sent to the model on every start. Only your own prepared conversations may use env variables; a plugin's is refused. Names like TOKEN, KEY or PASSWORD ask for a confirmation."]}]}]}]}]}
]}}
```

[3 Prepared conversation editor](mockup:prepared-convos/3%20Prepared%20conversation%20editor)

### 3b. Editor: template error

The template is checked by `prepared.check` as the person types, with the line and message. Save and Test start are off until it renders with sample values: inputs at their defaults, every `papote.*`, `fact.*` and `env.*` value its own path. **Go to line N** selects the line; **Insert {% endif %} at the end** (or `endfor`, `endraw`) is offered only once the core found the text valid with it. A check that cannot reach the server says so and offers **Check again**.

```mockup-ui
{"width":760,"root":{"tag":"ui-stack","props":{"gap":3,"pad":3},"children":[
{"tag":"ui-row","props":{"gap":2,"justify":"between"},"children":[{"tag":"ui-heading","props":{"level":1},"children":["Review ticket"]},{"tag":"ui-row","props":{"gap":2},"children":[{"tag":"ui-button","props":{"emphasis":"low"},"children":["Cancel"]},{"tag":"ui-button","props":{"emphasis":"low","icon":"play","disabled":true},"children":["Test start"]},{"tag":"ui-button","props":{"tone":"primary","disabled":true},"children":["Save"]}]}]},
{"tag":"ui-text-area","props":{"label":"Prompt (template, Jinja syntax)","rows":8,"value":"Hi, I am {{ env.GITHUB_USER }}. Review ticket {{ input.ticket }}.\n{% if input.urgent %}This is urgent: answer first.\nFiles to focus on:\n{% for f in input.files %}- {{ f }}\n{% endfor %}\nToday is {{ papote.date }}."}},
{"tag":"ui-panel","props":{"tone":"danger"},"children":[{"tag":"ui-stack","props":{"gap":1,"pad":3},"children":[
{"tag":"ui-text","props":{"emphasis":"high"},"children":["Template error, line 2"]},
{"tag":"ui-text","props":{"size":"small"},"children":["Unexpected end of template: the {% if input.urgent %} block opened on line 2 is never closed. Add {% endif %}."]},
{"tag":"ui-row","props":{"gap":2},"children":[{"tag":"ui-button","props":{"size":"small"},"children":["Go to line 2"]},{"tag":"ui-button","props":{"size":"small","emphasis":"low"},"children":["Insert {% endif %} at the end"]}]}]}]},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Checked as you type, like today's brace check. Save and Test start stay off until the template renders with sample values."]}
]}}
```

[3b Prepared conversation editor (template error)](mockup:prepared-convos/3b%20Prepared%20conversation%20editor%20%28template%20error%29)

### 4. Settings › Workspace › Prepared conversations

Filter chips (All, Hidden, one per place), "Yours" and "Lent by the plugins" groups, a "No longer lent" group for changes whose plugin is gone, changed and hidden badges, Reset, the Show switch, the wand switches per place with the New menu's ▾ part among them, listed even with no preset there or none at all, since that part always shows. Where it shows holds one badge per place; Variables counts the env names (warning tone, the person's own rows only), the Papote variables and the inputs. The intro says which presets open a dialog and send. **Start from an example**, in the empty state, opens the editor on an unsaved "Review a ticket" preset at the New menu, with a required Ticket input and an Urgent yes/no ([preparedExample.ts](file:shell/src/state/preparedExample.ts)). The mockup draws the list and the empty state in one picture; the build draws one at a time.

```mockup-ui
{"width":960,"root":{"tag":"ui-stack","props":{"gap":3,"pad":3},"children":[
{"tag":"ui-row","props":{"gap":2,"justify":"between"},"children":[{"tag":"ui-heading","props":{"level":1},"children":["Prepared conversations"]},{"tag":"ui-button","props":{"tone":"primary","icon":"plus"},"children":["New prepared conversation"]}]},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["The prepared conversations of Papote alone. Each one starts a new conversation with its agent, model and prompt, from the places where it shows. One that asks for inputs, or uses your machine's variables, opens a dialog and sends the message when you press Start; the others fill the prompt in the composer, never sent. Plugins lend some; change them, hide them, or add your own."]},
{"tag":"ui-row","props":{"gap":1,"wrap":true},"children":[{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Show"]},{"tag":"ui-chip","props":{"selected":true},"children":["All · 5"]},{"tag":"ui-chip","children":["Hidden · 1"]},{"tag":"ui-chip","children":["New menu · 3"]},{"tag":"ui-chip","children":["A message · 2"]}]},
{"tag":"ui-heading","props":{"level":3},"children":["Yours in Papote"]},
{"tag":"ui-table","props":{"label":"Yours","columns":["Name","Where it shows","Starts with","Variables","Show",""]},"children":[
{"tag":"ui-table-row","children":["🪄 Review ticket",{"tag":"ui-row","props":{"gap":1,"wrap":true},"children":[{"tag":"ui-badge","children":["New menu"]},{"tag":"ui-badge","children":["Start"]}]},{"tag":"ui-text","children":["Claude · Sonnet"]},{"tag":"ui-row","props":{"gap":1},"children":[{"tag":"ui-badge","props":{"tone":"warning"},"children":["1 env"]},{"tag":"ui-badge","children":["2 Papote"]},{"tag":"ui-badge","children":["4 inputs"]}]},{"tag":"ui-switch","props":{"label":"Show Review ticket","checked":true}},{"tag":"ui-row","props":{"gap":1},"children":[{"tag":"ui-icon-button","props":{"icon":"pencil","label":"Edit Review ticket"}},{"tag":"ui-icon-button","props":{"icon":"trash-2","label":"Delete Review ticket"}}]}]},
{"tag":"ui-table-row","children":["🪄 Daily standup notes",{"tag":"ui-badge","children":["New menu"]},{"tag":"ui-text","children":["Gemini"]},{"tag":"ui-badge","children":["1 Papote"]},{"tag":"ui-switch","props":{"label":"Show Daily standup notes","checked":true}},{"tag":"ui-row","props":{"gap":1},"children":[{"tag":"ui-icon-button","props":{"icon":"pencil","label":"Edit Daily standup notes"}},{"tag":"ui-icon-button","props":{"icon":"trash-2","label":"Delete Daily standup notes"}}]}]},
{"tag":"ui-table-row","children":["📖 Explain the open file",{"tag":"ui-row","props":{"gap":1,"wrap":true},"children":[{"tag":"ui-badge","children":["New menu"]},{"tag":"ui-badge","children":["A message"]}]},{"tag":"ui-text","children":["Claude"]},{"tag":"ui-badge","children":["1 Papote"]},{"tag":"ui-switch","props":{"label":"Show Explain the open file","checked":true}},{"tag":"ui-row","props":{"gap":1},"children":[{"tag":"ui-icon-button","props":{"icon":"pencil","label":"Edit Explain the open file"}},{"tag":"ui-icon-button","props":{"icon":"trash-2","label":"Delete Explain the open file"}}]}]}]},
{"tag":"ui-heading","props":{"level":3},"children":["Lent by the plugins"]},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["your changes and hiding hold in Papote; Reset brings the plugin's default back. A plugin's prepared conversation cannot use your machine's variables."]},
{"tag":"ui-table","props":{"label":"Plugins","columns":["Name","Where it shows","Starts with","From","Show",""]},"children":[
{"tag":"ui-table-row","children":["🪄 Explain these lines",{"tag":"ui-badge","children":["A message"]},{"tag":"ui-text","children":["the workspace's defaults"]},{"tag":"ui-text","children":["Files"]},{"tag":"ui-switch","props":{"label":"Show Explain these lines","checked":true}},{"tag":"ui-icon-button","props":{"icon":"pencil","label":"Edit Explain these lines"}}]},
{"tag":"ui-table-row","children":["🔍 Find the cause",{"tag":"ui-badge","children":["Header of the Git tab"]},{"tag":"ui-text","children":["Claude"]},{"tag":"ui-row","props":{"gap":1},"children":[{"tag":"ui-text","children":["Git"]},{"tag":"ui-badge","children":["changed by you"]},{"tag":"ui-badge","children":["hidden"]}]},{"tag":"ui-switch","props":{"label":"Show Find the cause","checked":false}},{"tag":"ui-row","props":{"gap":1},"children":[{"tag":"ui-button","props":{"size":"small","emphasis":"low"},"children":["Reset"]},{"tag":"ui-icon-button","props":{"icon":"pencil","label":"Edit Find the cause"}}]}]}]},
{"tag":"ui-heading","props":{"level":3},"children":["The wand button"]},
{"tag":"ui-switch","props":{"label":"Show the wand button at Start (new conversation)","checked":true}},
{"tag":"ui-switch","props":{"label":"Show the split ▾ part of ＋ New (the New menu place)","checked":true}},
{"tag":"ui-divider"},
{"tag":"ui-heading","props":{"level":3},"children":["Empty state"]},
{"tag":"ui-panel","props":{"label":"No prepared conversation"},"children":[{"tag":"ui-empty","props":{"icon":"wand","title":"No prepared conversation in Papote yet","text":"No plugin added here lends one, and you have none of your own. A prepared conversation is a conversation you start again and again: an agent, a prompt and the blanks to fill in."},"children":[{"tag":"ui-button","props":{"tone":"primary","icon":"plus"},"children":["New prepared conversation"]},{"tag":"ui-button","children":["Start from an example"]}]}]}
]}}
```

[4 Prepared conversations settings](mockup:prepared-convos/4%20Prepared%20conversations%20settings)

## Out of scope

- Starting a prepared conversation from a shortcut, a command or an automation.
- Sharing presets between workspaces or people, import and export. A preset belongs to its workspace.
- Attachments or images in the first message; several messages or follow-up steps.
- Custom filters, functions or macros beyond MiniJinja's built-ins.
- Reading anything else from the machine (files, the clipboard, command output). A `file` input gives only a path; no file is read.
- An approval level in a preset.

## Open questions

- **Secret-looking names.** Is the fixed list (TOKEN, KEY, SECRET, PASSWORD) enough, or should the person extend it?
- **Name.** Keep "Prepared conversations", or rename to "Starters" if a later pass finds the word confusing? A rename touches the settings page, the wand menus, the strings ([preparedSettingsStrings.ts](file:shell/src/state/preparedSettingsStrings.ts), [preparedStrings.ts](file:shell/src/state/preparedStrings.ts), [startStrings.ts](file:shell/src/ui/prepared/startStrings.ts)), the `prepared.*` methods and the `prepared` manifest key, and `preparedBy` would still say "prepared".
