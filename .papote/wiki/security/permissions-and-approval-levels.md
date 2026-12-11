# Permissions and approval levels

**Designed 2026-12-06; mostly built, checked against the code 2026-12-11 (see [Built](#built-and-where)).** One vocabulary says what may be done in Papote: **items** such as *run `cargo`*, *write in `.papote/runner`* or *open any page*. Two lists use it, and they belong to two different things:

- **A plugin's permissions** say what its **code** may reach: a **Granted** list and a **Blocked** list, per workspace (§3).
- **An agent's approval level** says what the **agent** may do without asking you: one ordered list of rules, each **Allow**, **Ask** or **Deny** (§4).

This replaces four mechanisms of today: the manifest's `permissions` block with the plugin's grant, the manifest's `confirm` map, the core's command grant, and the four fixed approval modes ([[Plugin manifest#7. Permissions]], [[Core tools and cards#The approval mode of the command tool]]).

**Decisions taken (2026-12-06):**
- Rules use Allow, Ask or Deny, and only in approval levels. A plugin's permissions are Granted and Blocked.
- A target is a value or a glob (`page:*` means "any page"). Never a category: risk is a **size** of the item, not a target.
- Approval levels are global, with workspace overrides. Presets keep today's behaviour, are editable, and you can create your own levels in Settings › Agents.
- Adding a permission to a plugin is itself an item, `plugin.grant`, judged by the agent's approval level. When a plugin needs something not listed during an agent's tool call, Allow adds it with no card, and Ask asks **once**, then uses the answer.
- An approval level is one list, first match wins. A plugin's lists are plain: a value beats a glob.

## Built, and where
Checked 2026-12-11 in the code. The sections below keep the design's words; where the code differs, the table says so.

| Part | State | Where |
|---|---|---|
| Items (`kind:target`, value or glob), matching and precision, sentences for the person (§1) | **Built** | `crates/papote-core/src/permission_items/` (`item.rs`, `target.rs`, `cover.rs`, `words.rs`) |
| Risk sizes table and `size_of` (§2) | **Built** | `permission_items/size.rs`; shell `state/riskSizes.ts`, `ui/settings/RiskSizes.tsx`; RPC `settings.riskSizes`, `settings.saveRiskSizes`, `settings.resetRiskSizes` (`crates/papote-server/src/levels_methods.rs`) |
| Granted and Blocked lists, which list answers (§3) | **Built** | `permission_items/list.rs` (`Permissions`, `Decision`); shipped to every agent as `crates/papote-core/src/permissions.md` |
| Approval levels: rules, size conditions, two locked rows, Everything else, the four presets, never-used detection (§4) | **Built** | `permission_items/level.rs` (`ApprovalLevel`, `Rule`, `Preset`, `locked_rules`) |
| Levels stored globally with workspace overrides, custom levels, delete and reset (§4) | **Built** | `crates/papote-core/src/approval_levels.rs` (`LevelStore`, `resolve`); RPC `settings.levels`, `settings.level`, `settings.saveLevel`, `settings.newLevel`, `settings.resetLevel`, `settings.levelUses`, `settings.deleteLevel` and the override methods |
| The engine judges a tool call, a command's program and a grant by the level (§4, §5 ①) | **Built** | `crates/papote-core/src/engine/levels.rs`, `gate.rs`, `command_run.rs`; `choice::ApprovalMode` is still the type that names a preset |
| Step ③: a plugin's unlisted access is held while the level judges `plugin.grant:<plugin>:<item>`; Allow adds to Granted, Ask raises one card, Deny refuses (§5) | **Built** | `crates/papote-core/src/engine/grant_hold.rs`, `plugin/grant_desk.rs`, `plugin/grant_items.rs`; the answers add to Granted or Blocked; a plugin's call is held with its clock paused |
| The *Add this permission?* card with **Add and continue**, **Only this time**, **Decline**, **Never** (§6) | **Built under another name** | The wire card kind is still `permission-refused` (`CardBody::PermissionRefused` in `crates/papote-core/src/card.rs`); no `plugin-grant` kind exists. The buttons map to *Always allow*, *Allow once*, *Keep refused* and *Never* in `Engine::answer_refused` |
| `papote.list_permissions` and `papote.request_permission` (§7) | **Built** | `crates/papote-core/src/permission_tools.rs` (schemas, parsing, `standing`), `permission_outcome.rs` (`outcome`, shared by the request and by every result that reports a missing grant), `engine/permission_tools.rs` |
| Manifest `permissions` as a list of items, and `tools` with a `size` (§3) | **Built** | `plugin/manifest.rs` (`tool_sizes`, and `confirm` derived from it); `plugins/monitor/plugin.json` uses the item strings and `"tools": { "processes": {} }`. Grammar: [[Plugin manifest#7. Permissions]] |
| Migration (§9): the old `permissions` object and `confirm` still read | **Partly built** | `permission_items/legacy.rs` converts both ways (`items_of`, `permissions_of`). The old block is still the shape the runner's start configuration, the RPCs and the cards read; an item it cannot express (a glob other than a folder's `/**` or a `*.` wildcard host) is left out there, so it fails closed. *Unconfirmed:* the warning on the details page and the move of every bundled plugin |
| Settings › Agents › Approval levels and Risk sizes; Settings › This workspace › Approval levels (overrides) (§8) | **Built** | `shell/src/ui/settings/ApprovalLevels.tsx`, `LevelRules.tsx`, `RiskSizes.tsx`, `WorkspaceLevels.tsx`, `Agents.tsx` |
| A plugin's page › What it may touch, and Settings › This workspace › Permissions (Papote's own lists) (§8) | **Built** | `PermissionLists.tsx` drawn by `PluginGrants.tsx` and `CoreGrant.tsx` (RPC `settings.corePermissions`, `settings.changeCoreGrant`). `ThisWorkspace.tsx` also keeps the separate `CommandSettings` card |
| Ask **once a turn** (§4) | **Partly built** | The rule carries a `once_a_turn` flag (`level.rs`); *unconfirmed:* that the engine's turn behaviour matches `ask-large` as described |
| The open questions (§11) | **Not decided** | Unchanged |

Docs step of the build order (§10, step 7): this page's rewrite is it; [[Plugin manifest]], [[Core tools and cards]], [[Agent protocol]] and [[Threat model]] were not re-read for this check.

## 1. Items

An item is a **kind** and a **target**, written `kind:target`. The target is **one value** or **a glob**: `*` matches any run of characters within a segment, and `**` matches whole folders in a file path.

| Kind | Value | Glob | Says to you |
|---|---|---|---|
| `program` | `program:cargo` | `program:*` | Runs `cargo` as you / any program |
| `files.read`, `files.write`, `files.cache` | `files.write:${workspace}/.papote/runner` | `files.write:${workspace}/**` | Writes in `.papote/runner` / anywhere in the workspace |
| `network` | `network:https://crates.io` | `network:https://*.github.com`, `network:*` | Connects to crates.io / any github.com host / anywhere |
| `page` | `page:https://github.com` | `page:*` | Opens pages of github.com / any page |
| `embed` | `embed:http://localhost:5173` | `embed:http://localhost:*` | Shows localhost:5173 in a frame / any localhost port |
| `secret` | `secret:git/token` | none | Uses your Git token |
| `capability` | `capability:terminal` | none | Opens terminals as you |
| `tool` | `tool:git.push` | `tool:git.*`, `tool:*` | Pushes your commits / any Git tool |
| `agent.call` | `agent.call:handoff:rust.writer` | `agent.call:nested:*` | Hands the conversation to rust.writer / calls any agent nested |
| `settings.change` | `settings.change:maxCostPerTurn` | `settings.change:*` | Changes the per-turn cost cap / any setting |
| `plugin.add` | `plugin.add:docker` | `plugin.add:*` | Adds Docker / any plugin |
| `plugin.grant` | `plugin.grant:docker:network:https://ghcr.io` | `plugin.grant:docker:network:*` | Lets Docker connect to ghcr.io / Docker be given any host |
| `workspace.delete` | `workspace.delete:diet-plan` | `workspace.delete:*` | Deletes diet-plan / any workspace |

- **The scheme is said when it matters:** the sentence leaves it out for `https` and for `http` on this computer (`localhost`, `127.x`, `[::1]`), as in the table's `embed:http://localhost:5173` row. Any other plain `http` shows it: `network:http://example.com` reads "Connects to http://example.com", so a connection that is not encrypted never reads like one that is.
- **What is checked is always a value:** the act happening now, such as `program:bash` or `network:https://ghcr.io`. Globs appear only in lists.
- **Normalising:** a program name is lower case on Windows, a host is lower case with its default port dropped, and a folder path is normalised. An item on a folder covers what lies inside it.
- **`plugin.grant`** wraps one item of a plugin (or of `papote`, for Papote's own permissions), value or glob.
- `capability` values are today's `host` values (`run`, `run.person`, `terminal`, `browser`, `capture.screen`…) ([[Plugin manifest#7. Permissions]]).

## 2. Risk sizes

Every item has a **size**: **small**, **medium** or **large**. A size is a property of the item, never a target. It replaces today's large permissions, the program classes and the `confirm` reasons. It is used in three places:
- a rule of an approval level may add a **size condition** (§4);
- every row and card shows it;
- it sets the **locks** (§4).

Sizes come from one explicit table, **Risk sizes**, which Papote ships and you see and edit in Settings › Agents › Risk sizes. The most specific row gives the size, a value beating a glob. Otherwise the item gets its kind's size.

| Kind | Rows shipped by Papote | Otherwise |
|---|---|---|
| `program` | **large:** `bash`, `sh`, `zsh`, `cmd`, `powershell`, `pwsh`, `node`, `deno`, `bun`, `python`, `python3`, `ruby`, `perl`, `docker`, `kubectl`, `ssh`, `sudo` | medium |
| `files.read`, `files.cache` | | small |
| `files.write` | **medium:** `${workspace}/**`, `${data}/**`, `${cache}/**` | large |
| `network`, `page`, `embed` | **large:** `*` | small |
| `secret` | | medium |
| `capability` | **small:** `clipboard.write`, `capture.window` | large |
| `tool` | the size the plugin's manifest declares (§3); a `tool:` row of this table overrides it. A tool of an MCP link has no manifest: the size is the one the person set on the link's page, **medium** until then, because the server's own annotations cannot be trusted ([[External MCP servers#Approval]]) | small |
| `agent.call`, `settings.change`, `plugin.add` | | medium |
| `plugin.grant` | the size of the item it wraps | |
| `workspace.delete` | | large |

- **A glob with no row** takes the largest size of the rows it covers, and at least its kind's size. So `program:*` is large, because it covers `bash`.
- **A kind's bare `*` row sizes only globs** (`size_of` in `permission_items/size.rs`): `network:*` large makes every network glob large, a wildcard host such as `network:https://*.githubusercontent.com` included, while one named host stays small.
- **Editing:** you may raise or lower any row and add rows. A row Papote ships as large shows "Papote rates this large" with **Reset** when lowered. A plugin declares sizes for its own tools only, and a `tool:` row you add (`tool:git.push`, or a glob) beats what its manifest declares, so a plugin that understates a tool cannot keep the lower size. A `plugin.grant:` row is refused: a grant takes the size of what it wraps.
- A workspace cannot change sizes, so a size means the same thing everywhere.

## 3. A plugin's permissions

Each plugin added to a workspace has two plain lists of items, stored in `workspace_plugins`:

- **Granted:** what its code may reach, with no card.
- **Blocked:** what you said **Never** to: refused at once, with no card.

Papote's own commands and core tools have the same two lists, called **Papote's permissions** (owner `papote`). `run_trimmed` runs only granted programs.

**Which list answers an act:** the item that covers it most precisely. A value beats a glob; between globs, the one with more literal characters wins, and the deepest folder wins for files. On a tie, **Blocked** wins. So Blocked `network:*` with Granted `network:https://quay.io` lets the plugin reach quay.io and nothing else. An act neither list covers is **not listed**: §5 says what happens then.

### Manifest
`permissions` becomes a list of items the plugin requests, values or globs. Tools carry a size:

```json
"permissions": [
  "capability:run",
  "capability:run.person",
  "files.write:${workspace}/.papote/runner",
  { "item": "program:git", "version": ">=2.40", "why": "Reads and writes your repository" },
  { "item": "program:cargo", "optional": true }
],
"tools": {
  "push": { "size": "large" },
  "commit": { "size": "medium" },
  "status": {}
}
```

- **A tool's size** replaces `confirm`; it defaults to small. A plugin can understate it, so the add card lists every tool with its size, and your Risk sizes table overrides it.
- **`optional`** replaces `programs.detect`: offered unticked, or ticked when the workspace already uses the program.
- **`programs.homes`** stays a separate key: it says how to run a program, not what is allowed.
- The reader refuses an unknown kind, a duplicate, a glob where the kind takes none (`secret`, `capability`), `..` in a file root, and `run.person` without `run`.
- **A network glob in a manifest** is only a wildcard host, `network:https://*.<domain>[:port]` or `network:http://*.<domain>[:port]`; `network:*` and any other network glob are refused there *(built 2026-12-10)*. Blocked lists, level rules and the Risk sizes table still take `network:*`. Grammar, matching and messages: [[Plugin manifest#Network wildcard hosts]].

### Adding and updating
- **The add card** lists the requested items with their size, each with a checkbox, all ticked but the `optional` ones. Ticked items become **Granted**. An unticked item stays not listed, so when an agent's tool call needs it, §5 applies. The manifest is never changed.
- **An update** that requests new items lists them on the update card, ticked the same way. Items you granted, removed or blocked stay as you left them.

## 4. Approval levels

A level is `{ id, name, description, rules: [ { item, size?, state } ] }`: **one list of rules, nothing else**. It judges what an agent does: its tool calls (`tool:`, `agent.call:`, `settings.change:`, `plugin.add:`, `workspace.delete:`), the program of a `run_trimmed` (`program:`), and adding a permission to a plugin (`plugin.grant:`).

| State | Meaning |
|---|---|
| **Allow** | Done without a card |
| **Ask** | A card first; the turn waits |
| **Deny** | Refused at once, with an error result; no card |

- **Read from the top; the first rule that matches answers**, like a firewall. Specific rules go above general ones.
- **A size condition** narrows a rule: *any size* (default), *medium or large*, or *large*. `program:*` · large → Ask reads "ask before any large program".
- **Two locked rows always come first:** `plugin.grant:*` · large → Ask, and `workspace.delete:*` → Ask. No rule can make them Allow, so an agent can never give a plugin a large permission, or delete a workspace, without you.
- **Everything else always comes last.** It is set to Allow, Ask or Deny, but cannot be removed or moved, so every act gets an answer.
- **Example:** to let an agent run `cargo` but ask before any other large program, the list reads `program:cargo` → Allow, then `program:*` · large → Ask. The other way round, `cargo` would never reach its rule, and the editor says so.

### Presets
The four built-in levels keep today's behaviour. After the two locked rows:

| Level | Rules, top to bottom |
|---|---|
| **Ask every** | Everything else → Ask |
| **Ask for shells** | `program:*` · large → Ask (once a turn) · `tool:*` · medium or large → Ask · `agent.call:*` → Ask · `settings.change:*` → Ask · `plugin.add:*` → Ask · `plugin.grant:*` → Ask · Everything else → Allow |
| **Only most important** (default) | `tool:*` · medium or large → Ask · `agent.call:*` → Ask · `settings.change:*` → Ask · `plugin.add:*` → Ask · `plugin.grant:*` → Ask · `page:*` → Ask · Everything else → Allow |
| **Never ask** | `plugin.grant:*` → Ask · Everything else → Allow |

- **Ask once a turn** is a modifier of Ask for programs: a confirmed card covers later runs of the **same program** in that turn, as `ask-large` does today.
- Every preset asks before `plugin.grant`, so by default an agent never adds a permission without one card.
- **Presets are editable**, with **Reset to Papote's**, which puts back the preset's own rows and keeps the workspaces' overrides of it. They cannot be renamed or deleted.

### Custom levels
**New level** copies a chosen level. A custom level has a name, a description and its list. It may be renamed, duplicated and deleted. Deleting a level that a default or a conversation uses (Home's conversations too) moves them to **Only most important**, after a card that says how many; it drops every workspace's overrides of that level.

### Global, with workspace overrides
- Levels live in the app's settings, the same in every workspace. A level is the person's whole, so `settings.levelUses`, `settings.resetLevel` and `settings.deleteLevel` take a `level` and nothing else: a `workspace` among their params is refused (`-32602`).
- A workspace may **add rows** to a level (marked **Added here**) and **change a row's state** (marked **Overridden**, with **Revert**). It cannot move or remove inherited rows, and cannot create levels. **Add** refuses an item the workspace has added to that level already ("<item> is added here already: change its state above"), and the typed value stays until the save has succeeded.

### Where a level is chosen
As today: the agent chip's panel, the agent's default, the workspace's general default, then **Only most important** ([[Agent protocol#Which model runs an agent]]). A conversation stores the level's **id**. If that level has been deleted, the conversation loads with the default.

## 5. How an act is checked

**The rule:** the agent's approval level judges what the agent does, and the plugin's permissions judge what the code reaches. When the code needs something not listed during an agent's tool call, adding it is an act of that agent, judged by its approval level.

1. **① The agent's approval level, for the tool call**, before the plugin runs: `tool:docker.pull` → Allow, Ask (one card) or Deny.
2. **② The plugin's permissions, at each thing its code reaches:** Granted → goes through; Blocked → refused, no card.
3. **③ Not listed, during an agent's tool call:** the access **waits**, and the agent's approval level judges `plugin.grant:<plugin>:<the exact value>`:
   - **Allow:** added to Granted (origin: the level and the conversation), and the access goes on. No card, and the tool never sees a refusal.
   - **Ask:** **one** *Add this permission?* card (§6). Its answer is used at once: the access goes on or is refused.
   - **Deny:** refused, no card; Activity logs it.
4. **Not listed, with no agent** (a timer, a view acting alone, outside a turn): refused, with a `notice` naming the plugin and the item. You add it on the plugin's page.

```mermaid
flowchart TD
  A["The agent calls a tool<br/>(e.g. docker.pull)"] --> L{"① The AGENT's approval level:<br/>may the agent CALL THIS TOOL?<br/>item tool:docker.pull"}
  L -- Deny --> D[Refused]
  L -- Ask --> C["Card"] -- confirmed --> RUN
  L -- Allow --> RUN["The plugin's code runs"]
  RUN --> X["It reaches something<br/>(e.g. quay.io)"]
  X --> P{"② The PLUGIN's permissions:<br/>may this code REACH IT?<br/>item network:https://quay.io"}
  P -- granted --> OK[Done]
  P -- blocked --> D2[Refused]
  P -- "not listed" --> G{"③ The AGENT's approval level:<br/>may the agent ADD THIS PERMISSION TO THE PLUGIN?<br/>item plugin.grant:docker:network:https://quay.io"}
  G -- Allow --> ADD["Added to Granted"] --> OK
  G -- Ask --> AC["One card: Add this permission?"]
  AC -- "Add and continue" --> ADD
  AC -- "Only this time" --> OK
  AC -- Decline --> D2
  AC -- Never --> BL["Added to Blocked"] --> D2
  G -- Deny --> D2
```

### Step by step
The agent calls `docker.pull`. The pull reaches `ghcr.io`, which is granted, then `quay.io`, which is not listed.

```mermaid
sequenceDiagram
  autonumber
  actor You
  participant Agent
  participant Core as Papote core
  participant Plugin as Docker plugin
  participant Net as ghcr.io / quay.io

  Agent->>Core: tool call docker.pull
  Note over Core: ① the AGENT's approval level:<br/>may the agent call this tool?<br/>item tool:docker.pull
  alt Deny
    Core-->>Agent: error: refused, not run
  else Ask
    Core->>You: confirmation card
    You-->>Core: Confirm (or Decline: error to the agent, not run)
  else Allow
    Note over Core: no card
  end
  Core->>Plugin: run docker.pull
  Plugin->>Core: connect to ghcr.io
  Note over Core: ② the PLUGIN's permissions:<br/>may this code reach it?<br/>network:https://ghcr.io is Granted
  Core->>Net: connection allowed
  Plugin->>Core: connect to quay.io
  Note over Core: ② quay.io not listed: the connection waits
  Note over Core: ③ the AGENT's approval level:<br/>may the agent add this permission to Docker?<br/>item plugin.grant:docker:network:https://quay.io
  alt Allow
    Core->>Core: add quay.io to Docker's Granted
    Core->>Net: connection allowed
  else Ask
    Core->>You: one card: let Docker connect to quay.io?
    alt Add and continue
      You-->>Core: added to Granted
      Core->>Net: connection allowed
    else Only this time
      You-->>Core: allowed for this turn, nothing written
      Core->>Net: connection allowed
    else Decline or Never
      You-->>Core: refused (Never: added to Blocked)
      Core-->>Plugin: connection refused
    end
  else Deny
    Core-->>Plugin: connection refused, no card
  end
  Plugin-->>Core: tool result
  Core-->>Agent: tool result (an error if quay.io was refused)
```

### Every combination

| ① Agent's level: may it call the tool? (`tool:`) | ② Plugin's permissions: may the code reach it? | ③ Agent's level: may it add the permission to the plugin? (`plugin.grant:`) | Result |
|---|---|---|---|
| Deny | — | — | Refused before the plugin runs |
| Allow, or Ask confirmed | Granted | — | Done |
| Allow, or Ask confirmed | Blocked | — | That access is refused; the tool reports the error |
| Allow, or Ask confirmed | not listed | Allow | Added to Granted; done, no card |
| Allow, or Ask confirmed | not listed | Ask | One card; **Add and continue** or **Only this time**: done |
| Allow, or Ask confirmed | not listed | Deny | That access is refused, no card |
| no agent | not listed | — | Refused, with a `notice` |

Neither list overrules the other: no approval level can reach what is Blocked, and a plugin's permissions never decide whether you are asked.

### Details
- **Waiting:** while ③ waits on a card, the plugin's call is held and its timeout paused ([[Plugin runtime]]). **Stop** on the conversation refuses the access and ends the tool.
- **Files are the exception:** a running plugin's folders are fixed when it starts ([[Plugin sandbox]]). After Allow or **Add and continue** on a `files.*` item, the item is written to Granted, that access is refused this once, and the core reloads the plugin when the tool call ends. The result says `<item> was added; the plugin was reloaded: retry.`
- **Commands:** `run_trimmed [cargo …]` is the act `program:cargo` (①). If `cargo` is not listed in Papote's permissions, ③ judges `plugin.grant:papote:program:cargo` before it runs.
- **Your own clicks** in a view marked `actsForPerson` are not judged by an approval level, as today.
- **A plugin's own question is never answered by a level** *(built 2026-12-10)*: a `confirm.ask` during a plugin's tool call always shows its card, **Never ask** included, and only the person answers it ([[Plugin runtime#Asking the person]]). The level still judges the tool call itself by its size.

## 6. The *Add this permission?* card

One card kind, `plugin-grant`, used both by ③ and by `papote.request_permission` (§7). It replaces today's `permission-refused` card.

- **Shows:**
  - "<plugin> needs to <item's words>", with the size chip and what a glob covers;
  - the cause: the tool call during which the access waits, or the agent's `reason` quoted as untrusted text.
- **Buttons:**
  - **Add and continue:** adds the item to Granted;
  - **Only this time:** allowed for the rest of the turn, nothing written;
  - **Decline:** refused, nothing written, so it asks again next time;
  - **Never:** adds the item to Blocked, so there is no card next time.
- A `files.*` item says "Applies once the plugin reloads" (§5).
- Hidden characters are shown escaped, as on every confirmation card ([[Core tools and cards]]).

## 7. MCP tools

| Tool | Parameters | Result | Card |
|---|---|---|---|
| `papote.list_permissions` | `plugin?` (an id or `papote`) | Granted items with size and origin, Blocked items; and the conversation's approval level with its rules | none |
| `papote.request_permission` | `plugin`, `item` (value or glob), `reason` | `Granted: <item> for <plugin>.`, or the decline's error | `plugin-grant`, by the level |

- **What it is for:** asking **ahead**, before calling a tool, or for a glob (`network:https://*.docker.io`) that one access would not ask for. What a tool needs while it runs is handled by ③ without this tool.
- **A network glob is checked as in a manifest** *(built 2026-12-10)*: for a plugin, only a wildcard host passes; `network:*`, `network:https://*`, `*.com`, `*.co.uk` and a `tcp://` wildcard are refused with `invalid params: item: <item>: permissions.network: …` (`permission_tools.rs`). For `papote`, Papote's own permissions, no glob passes.
- **The call is the act `plugin.grant:<plugin>:<item>`**, judged by the agent's approval level like ③: Allow grants without a card (the result says `(Not asked: …)`), Ask shows the card, Deny refuses.
- **Checked before any card:** the item parses; the plugin is added to this workspace; the item is not already granted (`already granted`); and it is not blocked (`blocked by the person: <item>`, with no card, since only you unblock, on the plugin's page).
- **One item per call.** What it grants applies at once, except files (§5).

## 8. Settings

### Settings › Agents › Approval levels (global)
- **Left:** the four presets, the custom levels, and **New level**. The shell reads which levels are Papote's own (`builtIn`) and the locked rows (`locked`) from the server's `settings.levels` (`LevelEntry`); it keeps no list of its own.
- **Right:** the chosen level's name, description and **its list of rules, one table**:
  - each row: a drag handle, the item, its words, the size condition (*any size*, *medium or large*, *large*), Allow · Ask · Deny, and **Remove**;
  - the two locked rows on top and **Everything else** at the bottom, without handles;
  - a row that can never match says "Never used: <rule above> covers it first";
  - **Add rule:** a kind, then a value or glob. Suggestions come from granted programs, the tools of added plugins, hosts and origins seen in Activity, settings and agents. The field shows what a glob covers. The new row goes above the first rule that would hide it.
- **Try it:** type an act (`program:bash`) to highlight the row that answers it.
- Changes save at once. Mockup: `settings/Approval levels`.

### Settings › Agents › Risk sizes (global)
The table of §2, grouped by kind, each row with small · medium · large. Papote's rows have **Reset** when changed. Plugin tools show "declared by <plugin id>" (the plugin's id, not its name); you may add a `tool:` row to size one yourself, and it overrides the declared size.

### Settings › This workspace › Approval levels
Each level's list as inherited, with **Added here** and **Overridden** (with **Revert**) rows (§4). The **Level** select is off while a save runs, so the rows shown always belong to the level named above them.

### A plugin's page › What it may touch
- **Granted:** each item with its size and origin (*requested*, *added by you*, *added by <level> in <conversation>*, linked), **Block** and **Remove**.
- **Blocked:** each item with **Unblock**.
- Under them: "Anything else: added or asked by the agent's approval level when a tool needs it; refused otherwise."

### Settings › This workspace › Permissions
Papote's permissions, with the same two sections plus each program's recorded path. It replaces **Commands**.

## 9. Migration

| Today | Becomes |
|---|---|
| `permissions.files.*`, `network`, `embed`, `secrets`, `host` | one item each |
| `programs.always` / `programs.detect` | `program:` items / with `optional` |
| `confirm: { tool: why }` | `tools: { tool: { size } }`: `changes-workspace` → medium; `hard-to-undo`, `outside-workspace`, `grants-reach` → large |
| `LargePermission` and program classes | rows of Risk sizes |
| a workspace's plugin grant | the plugin's Granted list; Blocked empty |
| the core grant (`core_grants`) | Papote's Granted list |
| `approvalMode` `ask-every` … `never` | the presets' ids |
| `permission-refused` card | ③ and the `plugin-grant` card; with no agent, a `notice` |

The manifest reader accepts the old `permissions` object and `confirm` for a while, converting them with a warning on the details page. The bundled plugins move at once.

## 10. Build order
1. **Items** in `papote-core`: parser (values and globs), normalising, words, matching, the Risk sizes table, and tests.
2. **Permissions:** Granted and Blocked in place of grants. This covers the store, the runner and host checks, holding a not-listed access while ③ answers (with the timeout paused), the `plugin-grant` card, and the reload after a file grant.
3. **Levels:** the store (global, workspace overrides), first-match reading, size conditions, the locked rows and Everything else, the presets, and the engine reading them in place of `ApprovalMode`.
4. **Manifest:** the new `permissions` and tool sizes; convert the bundled plugins.
5. **MCP:** `papote.list_permissions` and `papote.request_permission`.
6. **Shell:** Approval levels, Risk sizes, workspace overrides, the plugin page, Papote's permissions, and the add and update cards.
7. **Docs:** update [[Plugin manifest]], [[Core tools and cards]], [[Agent protocol]], [[Plugin sandbox]] and [[Threat model]].

## 11. Open questions
- **A fourth size?** A "critical" size could hold `workspace.delete` and large grants, so the two locked rows become one.
- **Browser sites:** should the Browser plugin's own per-site list become `page:` items in its permissions?
- **What is a page?** One **origin**, as written here, or one **URL**?
- **"Once a turn":** is it worth keeping as a modifier, or should it become plain Ask?
- **Sharing:** should a custom level, or the Risk sizes table, be shareable as a file in `.papote/`? The cost is that a `git pull` could change what an agent may do without asking.
