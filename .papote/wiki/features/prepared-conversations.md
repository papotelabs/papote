# Prepared conversations

A prepared conversation is a new conversation started from a menu or a wand button, with a preset setup and a prompt already written in the composer from what the person clicked (for example "Explain these lines" on a selection of code). The prompt is never sent for the person. Part of [[Features]].

The sections up to "Today's template syntax" describe how it works today. From "Decided 2026-12-30, not built" on is the design to build.

## What the person can do

- A **preset** has a title, an icon, one place where it is offered, a setup (agent, provider, model, effort, all optional) and a prompt template.
- In a right-click menu whose place has presets, they show as a block of items with a wand icon. A wand button next to a surface's menu button opens a list of the presets of that place.
- The new conversation opens in the panel with the prompt in the composer and the setup on its chip. The person edits it, then sends.
- Presets come from plugins and from the person. In Settings › Workspace › Prepared conversations the person adds their own, edits, hides or resets a plugin's, and turns the wand button on or off for each place.

## What to expect

- A preset's setup never carries an approval level.
- The person's presets and their changes to a plugin's belong to the workspace, not to its folder.
- An agent can also prepare a conversation for the person: it opens unsent for the person to read and send ([[Agent calls]]).

## Today's template syntax

The prompt is Markdown with `{fact}` placeholders: each names a fact of the place (`workspace` and `plugin` for every place, others per place, for example `message`, `role`, `title`, `folder`). `{{` and `}}` write a literal brace. At most 10,000 characters. The reader checks the template when the manifest or the person's preset is read (`crates/papote-core/src/plugin/prepared.rs`, `preparedSettings.ts`); the shell expands it at click time (`shell/src/state/prepared.ts`), and an item is greyed with "needs fact" when the place lacks one.

## Decided 2026-12-30, not built: starters inside prepared conversations

**One feature.** Starters are not a separate feature: prepared conversations gain variables, inputs and a Start dialog, and the conversation list's split **＋ New ▾** menu becomes one more place. One settings page stays: Settings › Workspace › Prepared conversations. The UI and code keep the name "Prepared conversations". "Starters" was weighed as a label and not adopted: it would rename the settings page, the wand menus, the strings (`preparedSettingsStrings.ts`, `preparedStrings.ts`), `PreparedEditor.tsx`, `PreparedPrompt.tsx`, `preparedMenu.ts`, `preparedSettings.ts` and the `prepared` manifest key, and `preparedBy` would still say "prepared". Rename only if a later pass finds the word confusing.

### Purpose

A person re-runs the same kind of conversation often ("review ticket PAP-482", "write today's standup"). A prepared conversation with inputs asks for the blanks, shows the message it will send, and sends it.

### What changes in a preset

| Field | Today | New |
|---|---|---|
| Title, icon | yes | unchanged |
| Places | one | **a list of places**, one or more, including the new place **New menu** (the ▾ part of ＋ New) |
| Setup | agent, provider, model, effort | unchanged. **No approval level**, as today. |
| Prompt | `{fact}` template | MiniJinja template (below) |
| Inputs | none | zero or more declared input variables |

**Places.** A preset holds a list of places and shows at each. The facts a place gives are checked per place: the template may name only facts that every chosen place gives to be offered everywhere, and a place that lacks a fact the template names greys the item there ("needs fact"), as today. The editor's Insert menu lists the facts common to the chosen places and marks the others. A plugin's preset keeps the places its manifest names (the person cannot change them, as today); a manifest's single `place` stays valid and reads as a list of one.

**Why no approval level.** A plugin can lend a preset, and a preset that set an approval level could loosen what the person allowed in the workspace by one click on a menu item. The level stays the workspace's, and the editor and the Start dialog do not show one.

A preset still belongs to the workspace (not to its folder), so there is no "all workspaces" scope and no new storage: it uses today's store of the person's presets.

An **input variable** has a name (letters, digits, `_`, not starting with a digit, unique; used as `input.<name>`), a label (defaults to the name), a type, choices (for `choice`), a default and a required switch.

| Type | Start dialog control | `input.<name>` in the template |
|---|---|---|
| text | one-line field | string |
| multi-line | text area | string |
| choice | select | string, one of the choices |
| yes/no | switch | boolean |
| list | text area, one item per line, blank lines dropped | list of strings |

An optional input left empty is never undefined: `""`, an empty list or `false`. Required: Start stays off while it is empty (a yes/no is never empty).

### Template language

MiniJinja (Jinja2 syntax), rendered by the Rust core, never by the shell: the preview, Test start and Start give the same text.

- Variables `{{ env.GITHUB_USER }}`, `{{ papote.branch }}`, `{{ input.ticket }}`, `{{ fact.message }}`.
- Conditions `{% if %}…{% elif %}…{% else %}…{% endif %}`, loops `{% for f in input.files %}…{% endfor %}`, comments `{# … #}`.
- Filters: every MiniJinja built-in works (`{{ input.title | upper }}`, `{{ env.X | default("none") }}`). The editor's Insert menu lists only the common ones: `default`, `upper`, `lower`, `trim`, `join`, `length`.
- Literal text: `{% raw %}{{ … }}{% endraw %}`.
- **Whitespace is Jinja's default**: no `trim_blocks` and no `lstrip_blocks`. A tag on its own line leaves its newline in the output. Authors write `{%- … -%}` where they want the whitespace around a tag removed; the Insert menu mentions it.
- **Undefined is an error** (strict), in every namespace. Only `default` turns it into a value. A missing env variable is never an empty string.
- Only `env`, `papote`, `fact` and `input` exist. `include`, `extends` and `import` are off. The 10,000-character cap stays.
- A syntax error carries its line and message and turns Save, Test start and Start off.

**`fact.*`: the place's facts.** The facts a place gives today, under one namespace: `fact.workspace` and `fact.plugin` (every place), and those of the place (`fact.message`, `fact.role`, `fact.conversation`, `fact.title`, `fact.workPlace`, `fact.folder`, `fact.tab`, `fact.pane`, and a plugin's own). The New menu place gives only the two every place has. A fact the place does not give is undefined, which keeps today's "needs fact" greying (the core finds the `fact.name` references in the template).

**`papote.*`: what Papote knows anywhere**, whatever the place.

| Variable | Meaning |
|---|---|
| `papote.workspace` | The workspace's name. |
| `papote.folder` | The workspace's folder, absolute path. |
| `papote.branch` | The current Git branch of the workspace folder. Undefined outside a repository or on a detached HEAD. |
| `papote.date` | Today, `YYYY-MM-DD`, local time. |
| `papote.time` | Now, `HH:MM`, local time. |
| `papote.selection` | The text selected in the open tab when started. Undefined when nothing is selected. |
| `papote.file` | Path, relative to the workspace folder, of the file open in the focused tab. Undefined when there is none. |

A `papote.*` value without a value is undefined, so an error unless the template uses `default`, like `env.*`. The clipboard is not offered. `fact.workspace` and `papote.workspace` are the same value; `fact.*` is what the place says, `papote.*` is what Papote says, and plugin presets keep to `fact.*` so they stay valid in any place.

**`env.*`: the environment of the Papote process on the person's machine.** The core finds the names the template spells out (`env.NAME`) and reads only those. A dynamic lookup such as `env[input.x]` is a syntax error. Only the person's own presets may use it (see Security).

### Migration from `{fact}` to MiniJinja

The core converts, it does not make people rewrite:
- A stored template carries no version today. The new reader treats a template as legacy until it is saved from the new editor (which writes a `syntax: "jinja"` marker beside it) and converts it mechanically on read: `{name}` becomes `{{ fact.name }}`, `{{` becomes `{{ "{{" }}`, `}}` stays (a lone `}}` is literal text in Jinja), and any `{%` or `{#` in legacy text is escaped so it stays literal.
- An existing preset's `place` becomes a list of one place. A manifest's `place` keeps working and reads the same way.
- A plugin manifest's `prepared.prompt` follows the same rule: no marker, legacy; a plugin that wants variables or blocks sets the marker. Plugins keep working untouched. Legacy templates cannot name `env`, so no existing plugin is affected by the env rule.
- The person's presets are converted once, at the first start after the upgrade, and saved in the new syntax; the editor then shows the converted template. The conversion is idempotent and covered by tests on every placeholder, escaped brace and `{%` case.
- The editor's live check, `check_template` and `placeholders()` in `prepared.rs`, and `expandPrompt` in the shell move to the core's renderer; the shell asks the core to render.

### Sending

- A preset that has inputs, or uses an `env.*` variable, shows the **Start dialog**. When the person presses **Start**, the rendered message is **sent at once**: a new conversation is created with the setup and the message is its first message. Start sends exactly the rendered preview.
- **Test start** in the editor opens the same dialog with real values (env, Papote, inputs to fill) and sends nothing.
- A preset with no inputs and no `env.*`, such as a plugin's "Explain these lines", has no Start dialog and keeps today's behaviour: it opens **unsent** in the composer, wherever it is started from, the New menu included. Only the Start dialog sends at once.

### Security

- Only env **names** are stored, never values.
- **Only the person's own presets may name `env.*`.** A plugin's preset that names one is refused when its manifest is read, with an error that names the preset and the variable ("prepared conversation X of plugin Y uses env.NAME: only your own prepared conversations may read your machine's variables"). The person can copy a plugin's preset into their own to add one.
- The editor lists the env variables the template uses. A name containing TOKEN, KEY, SECRET or PASSWORD (any case) asks for a confirmation when saving.
- The Start dialog says which env values go to which model, and shows the rendered message exactly as it is sent.
- A missing env variable can be filled in for one start only; that value is not stored.
- The preview, Test start and the menus send nothing.

### Screens

#### 1A. Conversation list: split New menu

The ▾ part of **＋ New** opens the presets that list the New menu among their places, with "Configure prepared conversations…". The ＋ part keeps its meaning. With no preset at this place, the ▾ part is absent. A conversation started from one says "prepared: name" in its row. A preset with a Start dialog says "asks N things"; the others say "opens in the composer".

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

#### 2. Start dialog

Left: one control per input, by type. Right: the template rendered, values coloured by source (your machine, Papote or the place, your input). A warning names the env values that go to the model. **Start and send ↵** is on when every required input has a value and the render succeeds.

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

#### 2b. Start dialog: missing env variable

`GITHUB_USER` is not set. The preview shows the error where the value would be and Start is off. The person can type a value for this start only, or set the variable and restart Papote; the author can allow it to be unset with `default`.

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

#### 3. Prepared conversation editor

Today's editor (name, icon, where it shows, starts with, prompt) extended with: **Where it shows** as a list of places (chips: pick one or more, "More places" adds), the Insert menu (facts common to the chosen places, Papote variables, env, inputs, blocks, filters), the list of input variables with an editor for each, and a warning listing the env variables used. **Test start** opens the Start dialog with real values and sends nothing. There is no approval level.

```mockup-ui
{"width":1000,"root":{"tag":"ui-stack","props":{"gap":3,"pad":3},"children":[
{"tag":"ui-row","props":{"gap":2,"justify":"between"},"children":[{"tag":"ui-stack","props":{"gap":1},"children":[{"tag":"ui-heading","props":{"level":1},"children":["Review ticket"]},{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["Prepared conversation of Papote only. Settings › Workspace › Prepared conversations › Review ticket"]}]},{"tag":"ui-row","props":{"gap":2},"children":[{"tag":"ui-button","props":{"emphasis":"low"},"children":["Cancel"]},{"tag":"ui-button","props":{"emphasis":"low","icon":"play"},"children":["Test start"]},{"tag":"ui-button","props":{"tone":"primary"},"children":["Save"]}]}]},
{"tag":"ui-grid","props":{"columns":2,"gap":3},"children":[
{"tag":"ui-text-field","props":{"label":"Name","value":"Review ticket","hint":"in menus and the conversation's title"}},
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
{"tag":"ui-segmented","props":{"label":"Type","value":"list","options":[{"value":"text","label":"Text"},{"value":"multi","label":"Multi-line"},{"value":"choice","label":"Choice"},{"value":"bool","label":"Yes/no"},{"value":"list","label":"List"}]}},
{"tag":"ui-text","props":{"size":"small","emphasis":"low"},"children":["List: one item per line in the dialog; the template gets a list to loop over."]},
{"tag":"ui-row","props":{"gap":3},"children":[{"tag":"ui-text-field","props":{"label":"Default (one per line)","value":""}},{"tag":"ui-switch","props":{"label":"Required","checked":false}}]}]}]},
{"tag":"ui-panel","props":{"tone":"warning"},"children":[{"tag":"ui-stack","props":{"gap":1,"pad":3},"children":[
{"tag":"ui-text","props":{"emphasis":"high"},"children":["Uses 1 environment variable: GITHUB_USER"]},
{"tag":"ui-text","props":{"size":"small"},"children":["Its value is sent to the model on every start. Only your own prepared conversations may use env variables; a plugin's is refused. Names like TOKEN, KEY or PASSWORD ask for a confirmation."]}]}]}]}]}
]}}
```

[3 Prepared conversation editor](mockup:prepared-convos/3%20Prepared%20conversation%20editor)

#### 3b. Editor: template error

The template is checked as the person types, as today's brace check is, with the line and message. Save and Test start are off until the template renders with sample values (inputs at their defaults, `papote.*`, `fact.*` and `env.*` at placeholder values).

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

#### 4. Settings › Workspace › Prepared conversations

The existing page, with what it already has (filter chips, "Yours" and "Lent by the plugins" groups, changed and hidden badges, Reset, Show switch, the wand switches per place) plus: the Where it shows column now holds one badge per place, a Variables column (env in warning tone; only the person's own rows can have it), the New menu as a place with its own switch, and a changed intro line saying which presets open a dialog and send. The plugins' note says a plugin's prepared conversation cannot use the machine's variables. The empty state keeps its text and adds "Start from an example". The mockup draws the list and the empty state in one picture; the build draws one at a time.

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

### Out of scope

- Starting a prepared conversation from a shortcut, a command or an automation.
- Sharing presets between workspaces or people, import and export. A preset belongs to its workspace, as today.
- Attachments or images in the first message; several messages or follow-up steps.
- Custom filters, functions or macros beyond MiniJinja's built-ins.
- Reading anything else from the machine (files, the clipboard, command output).
- An approval level in a preset.

### Open questions

- **Secret-looking names.** Is the fixed list (TOKEN, KEY, SECRET, PASSWORD) enough, or should the person extend it?
- **Name.** Keep "Prepared conversations", or rename to "Starters" later, with the list of what it touches above?
