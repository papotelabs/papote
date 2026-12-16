# Approval levels per workspace

Design note and spec for the Rust and shell work. Decisions taken with the person, 2026-12-16. It describes the model as the code has it today, then what changes. Names marked *proposal* are the engineer's to settle; the rules are not.

## Why

Today a conversation's permissions come from three layers that overlap:

1. **Approval levels**, kept once for the computer (`approval_levels`), plus a per-workspace overlay, `LevelOverride` (`level_overrides`: rows added first, state changes, `everythingElse`).
2. **Papote's own permissions**: the core grant (`core_grants`, `CoreGrant`), per workspace: Granted programs (pinned to the path found when granted) and hosts, and Blocked items. It spares the "not granted" card of `papote.run_trimmed` and refuses Blocked items with no card.
3. **Plugin permissions** (`workspace_plugins`), per workspace and plugin.

A person has to know which layer answered. The overlay cannot move or remove a row, and the core grant never decided anything the level did not also decide. The new model: **a workspace owns its levels**, there is **no core grant**, and what the person refuses for good is one list, **Always deny**, per workspace.

## Model

**Per workspace**: its whole set of levels (Papote's four, *Ask every*, *Ask for shells*, *Only most important*, *Never ask*, plus the person's own) and its **Always deny** list. A level is the same `ApprovalLevel` as today (`id`, `name`, `description`, `rules`, `everything_else`), now stored per workspace. `LevelOverride`, `StateOverride` and `ApprovalLevel::with_overrides` go.

**Global**: only the **Risk sizes** table (`risk_sizes`, one row), and the **template** (next section). Risk sizes stay global because a size says how risky an item is (a shell, docker, a wildcard host): a fact about the item, the same in every workspace. What a workspace allows is already per workspace, through its levels and Always deny.

**Unchanged**: plugin permissions (`workspace_plugins`, each plugin's page). They limit what a plugin's code reaches by itself, which a level does not decide. The locked rows (`locked_rules()`: `plugin.grant:*` · large → ask, `workspace.delete:*` → ask, `tool.add:*` · large → ask) stay above everything and are not stored.

### The order a decision is answered in

For an act (`program:git`, `network:https://crates.io`, `tool:...`) of a conversation in workspace W running on level L (the level of W with that id):

| Step | Source | Result |
|---|---|---|
| 1 | The locked rows | ask (as today; no level or deny row can make them allow) |
| 2 | W's **Always deny** | deny, with no card; no level overrides it |
| 3 | L's rules, first match wins (size conditions as today) | allow, ask (with the *once a turn* modifier) or deny |
| 4 | L's `everythingElse` | allow, ask or deny |

`ApprovalLevel::decide`/`decide_item` take the Always deny list as a second input (`Matched` gains an `AlwaysDeny(usize)` variant, *proposal*), so the editor's "Try it" and never-used detection (`never_used`) show it. A deny row on an item a locked row covers is allowed but unreachable (the locked row answers first); the editor flags it like any covered rule.

A level id the workspace no longer has (a deleted custom level) reads as the default level, as `resolve` does today. A conversation outside any workspace has no workspace levels: it reads the template, with the template's Always deny.

## Template and new workspaces

- The **template** is Papote's defaults as the person edits them: the four built-in levels (as edited), their own levels, and an Always deny list. It is the current `approval_levels` table, kept as it is, plus one Always deny list (*proposal*: table `template_always_deny`).
- When a workspace is created (`Engine::create_workspace`, and the agent tool `create_workspace_tool` through it) the template is **copied** into it: every level whole (an unedited built-in is written with Papote's rows, so the workspace owns all four) and the Always deny list. One transaction with the workspace row.
- Later edits of the template do **not** touch existing workspaces. There is no sync and no inherit.
- **Reset** of a built-in level, in a workspace or in the template, restores **Papote's own rows** (`Preset`'s, from code), not the template's. Deleting a custom level is per workspace (or in the template).
- Deleting a workspace deletes its levels and Always deny list (as `level_overrides` went with it).

Storage (*proposal*): `workspace_levels(workspace, id, position, body)` PK `(workspace, id)`; `workspace_always_deny(workspace, position, item)`; `template_always_deny(position, item)`. `LevelStore` takes a scope (`Template` or `Workspace(slug)`) on `levels`, `save_level`, `delete_level`, and gains `always_deny` / `save_always_deny`, `seed_workspace(slug)` and `delete_workspace(slug)`. `overrides`, `save_override`, `delete_override`, `delete_overrides_of` go. `risk_sizes`/`save_risk_sizes` are unchanged.

## Cards (Allow once / Always allow / Never)

There is no "not granted" refusal for the core. A program or host is simply available; the conversation's level alone answers allow, ask or deny for `program:<name>` and `network:<origin>`:

- **allow**: runs, no card (this is also all *Never ask* did through lending; `lend_when_never_asking` goes).
- **deny** (level or Always deny): the call fails with no card. The text names the row that answered (the level, or Always deny) and where to change it (Settings › Approval levels).
- **ask**: the gate card (`ConfirmSource::Gate`, `gate_card`) shows with three answers, which is what the core's `permission-refused` card had:

| Answer | Effect |
|---|---|
| **Allow once** | The call runs. The item is lent for the rest of the turn (`CoreLent`, `Permits`), as today; the level's *once a turn* modifier covers later runs of the same program. No row is written. |
| **Always allow** | Adds an **allow row** (`item`, any size) at **index 0** of the rules of the level the conversation runs on, **in that workspace only**. Nothing is added when an identical allow row is already first. Editing a built-in level this way makes it differ from Papote's; **Reset** puts it back. It sits above the level's other rules (so above an ask or deny row for a covered item), but below the locked rows and Always deny. |
| **Never** | Adds the item to the workspace's **Always deny** (once); the call is refused with the text above. |

Unlisted hosts ask: Papote's levels whose `everythingElse` allows (*Ask for shells*, *Only most important*, *Never ask*) end with `network:*` → ask (any size), after their other rules. So a host no row names raises the card, as it did when the core grant lacked it, and the allow row **Always allow** writes at index 0 wins over it. *Ask every* asks anyway. *Never ask* has the row too: before, its lending covered programs only, and a host it lacked raised the card.

Host acts: the proxy cannot ask in mid-run. Keep today's mechanism: a host the level answers *ask* is refused for this run, reported in `CommandFinished::refused_hosts` (written as the origin, `https://host`), and a card follows with the same three answers; the model retries. A host the level allows passes; a host denied is refused. The proxy therefore receives, per call, a judge of the level (or the list of allowed origins computed from it) instead of `CommandRequest::network` and `blocked` from a grant (*the Rust engineer decides how*).

Programs are **found on `PATH` at run time** (`gateway.locate_program`), as *Never ask*'s lending already does; `program_paths` and the pinned path go. The clean environment's `PATH` holds the folder of the program called and of those already run in the conversation (the memory `core_conversation_programs` keeps). A program found nowhere fails with `program not found: <name>`, as today.

Not in scope, unchanged: the first-use card of a plugin tool (`gate.rs`), the page-host card (`origin_gate.rs`, `allowedHosts`), and the plugin `permission-refused` / *Add this permission?* cards (`refused.rs`, `grant_hold.rs`): their **Always allow** and **Never** still write the plugin's own Granted and Blocked lists. See Open points.

## Migration

One schema migration (next number after 29 in `schema.rs`: 30), in one transaction. Nothing the person set is lost. For each existing workspace `W`:

1. **Levels**. Take the shared levels: Papote's four (the stored row where the person edited one, else Papote's shipped rows) and the person's own, in their order. Apply `W`'s `LevelOverride` of each level (`level_overrides`): `added` rows first, then the inherited rows with `states` applied (found by item and size, a change naming a row the level no longer has does nothing), and `everythingElse` if set (exactly `with_overrides`). An override of a level that no longer exists is dropped. Write the result as `W`'s own levels.
2. **Always deny**. `W`'s core grant `blocked` items, in order, each once, become `W`'s Always deny.
3. **Core grant Granted programs and hosts are not turned into rules.** Under the old model a grant never stopped a level from asking: the gate still asked per the level. A grant only spared the "not granted" card, which no longer exists. Turning them into allow rows would loosen the person's levels. They are dropped.
4. **Unlisted hosts keep asking.** Every copied level (a built-in as edited, or the person's own) that would let a host it names in no rule through (its answer for `network:*` itself, at any size, is allow) gets `network:*` → ask (any size) appended after its rules, unless it has a `network:*` row already. The template's stored levels get it too. Before, a host the grant lacked raised a card whatever the level said; this row keeps that.
5. The shared levels stay as the **template**, and the template's Always deny starts empty.
6. Drop `core_grants` and `level_overrides` after migrating (preferred over leaving them unread). `workspace_plugins` is untouched.

A workspace created later gets the template (see above). A database with no workspace needs no copy.

## Settings pages and redirects

- **Settings › Security › Permissions** (`security/permissions`, `SecurityPages.tsx` `PermissionsPage`, `CoreGrant.tsx`) is removed from `SETTINGS_TREE`.
- **Approval levels** (`security/approval-levels`) becomes a **This workspace** page (scope chip `workspace`, as `SettingsHead scope=` already supports), with the workspace switcher (`?ws=`). From top to bottom: the **locked rows** (read only), the **Always deny** section (add by item, remove; anchor `always-deny`), then the **levels** of that workspace (edit, new, copy, reset, delete, Try it). The editor works directly on the workspace's levels; the "workspace changes" overlay (`WorkspaceLevels.tsx`, `state/workspaceLevels.ts`, `overrideOf`/`withStateHere` in `state/levelRules.ts`) goes.
- A way to **edit the template for new workspaces**: a second mode of the same page (*proposal*: a `Template for new workspaces` entry in the switcher, `?ws=` replaced by `?template=1`), same sections, with the lead text saying it changes only workspaces created later.
- **Risk sizes** (`security/risk-sizes`) stays, global (scope `all`).
- Redirects: `/settings/security/permissions` and the old anchor `/settings/this-workspace#core-grant` lead to `security/approval-levels`. Today `MOVED_ANCHORS["this-workspace"]["core-grant"]` is `security/permissions`: point it at the Approval levels page; and add a small table of removed sub-pages (`security/permissions` → `security/approval-levels`) next to `MOVED_PAGES`, since `MOVED_PAGES` only maps the flat ids.
- Where the pages live: the decision text says they "stay under Agents & models". **The code has them under the Security category** (`SETTINGS_TREE`: `security: [approval-levels, risk-sizes, permissions, secrets]`; `places.json` says Settings › Security; `/settings/agents#approval-levels` is only an old redirect). They stay there (see Settled points).

## Tools and texts

- `papote.get_security_settings` / `papote.set_security_settings` (`security_settings_tool.rs`, `_read.rs`, `_parse.rs`, `_plan.rs`, `_reach.rs`): lose the `papotePermissions` section (and `Area::PapotePermissions`, the `PERMISSIONS_NOTE`, and its entry in the section list in `permission_items/size.rs`). `approvalLevels` reads and changes **the conversation's workspace's** levels and its **`alwaysDeny`**; a target selects the template instead (*proposal*: `approvalLevels.target: "template"`, default `"workspace"`). `workspaceChanges` goes. The reach/hold analysis (`judged`, `security_hold.rs`) compares the workspace's levels before and after, and treats removing an Always deny row as widening.
- `papote.list_permissions` with plugin `papote` and `papote.request_permission` with plugin `papote` (`engine/permission_tools.rs`, `CORE_ID` branches) answer that Papote's own tools are judged by the approval level alone, pointing to Settings › Approval levels. Other plugins unchanged.
- `papote.run_trimmed`'s refusals (`engine/command.rs`): `refused by the agent's approval level: program:<name> is not allowed here` becomes `refused by the approval level <name> of this workspace: …` and names Always deny when that answered; both say to change it in Settings › Approval levels. The "blocked by the person … Settings › This workspace" text and the `not granted to papote.run_trimmed` Activity line (`Activity::not_granted`) go.
- `crates/papote-core/src/places.json`: remove `shell.settings-this-workspace.core-grant`; update `shell.settings-agents.approval-levels` (description: the workspace's levels, Always deny, the template) and add an Always deny place (route `/settings/security/approval-levels?ws={ws}`, anchor `always-deny`).
- Built-in agent texts under `crates/papote-core/src/`: `agents/settings.md` (description and line 14 name "Papote's own permissions"), `agents/mod.rs` (the permissions system text near line 57 and the one near 394), `agents/assistant.md` (line 22 mentions a permission), `plugin_authoring.md`, and the `confirm.rs`/`card_answer.rs` card texts. They say levels are per workspace, there is no Papote grant, and Always deny exists.
- Shell strings: `permissionStrings.ts`, `settingsViewStrings.ts` (`lead.security/permissions` goes, `lead.security/approval-levels` changes), `look.ts`, `categories.ts`. Stale comments naming "Settings › Agents › Approval levels" (`schema.rs`, `engine/levels.rs`) are fixed.

## What changes in which files

**`papote-core`**
- `permission_items/level.rs`, `mod.rs`: remove `LevelOverride`, `StateOverride`, `with_overrides`; add the Always deny input to `decide*`, `Matched::AlwaysDeny`, `never_used`. `locked_rules()` unchanged.
- `approval_levels.rs`, `engine/levels.rs`: `LevelStore` scoped as above; `level_for(workspace, mode)` reads the workspace's levels (template when no workspace); `level_in`, `try_level`, `ensure_level`, reset/delete/save helpers per scope; `save_level_override_held` / `delete_level_override_held` removed; `security_hold.rs` follows.
- `engine/workspaces.rs` (`create_workspace`), `create_workspace.rs`: seed from the template; workspace delete removes levels.
- `command/grant.rs`: remove `CoreGrant`, `CoreGrantChange`, `CoreGrantView`, `granted_items`, `block_item`, `add_program`, `add_host`, `apply`; `command/mod.rs`, `command/fake.rs`, `command/runner.rs` (`CommandRequest.network`, `blocked`, `path` pinned, `program_dirs`; `CommandError::ProgramMissing` about a recorded path).
- `engine/command.rs`: `check_command` (no grant read, `refuse_by_policy` by level and Always deny, no `lend_when_never_asking`, no `refuse_program`), `program_dirs`, `CommandPlan.never_ask`, `gate_card` (three answers).
- `engine/command_grant.rs`: remove `allow_core_always`, `block_core`, `core_grant`, `core_permissions`, `change_core_grant`; keep `CoreLent`, `core_lent`, `read_output`, `OutputPage`.
- `engine/answer.rs`, `engine/gate.rs`, `engine/lending.rs`, `engine/refused.rs`: the gate card's answers write the allow row / Always deny; `Addition::Program`/`Network` and `GrantOwner::core()` stop being a card owner.
- `engine/permission_tools.rs`, `plugin/permissions_view.rs` (`of_lists` used by the core only), `plugin/gateway_programs.rs` (`locate_program(s)` stay).
- `security_settings*.rs`, `settings_tool.rs`, `places.json`, `agents/*.md`, `agents/mod.rs`, `plugin_authoring.md`.
- Tests: `engine/tests/{levels,command,command_gate,command_output,grant_hold,refused,permission_tools,security_settings_tool,security_settings_hold}.rs`, `security_settings_*_tests.rs`.

**`papote-store-sqlite`**
- `schema.rs`: migration 30; tables as above; drop `core_grants`, `level_overrides`. `levels.rs`: scoped store, template seeding, deletion with the workspace. `commands.rs`, `workspaces.rs`: core grant code removed, workspace create/delete hooks.

**`papote-server`**
- `levels_methods.rs`: `settings.levels`, `settings.level`, `settings.saveLevel`, `settings.newLevel`, `settings.resetLevel`, `settings.levelUses`, `settings.deleteLevel`, `settings.tryLevel` take `workspace` (or the template). Remove `settings.saveLevelOverride`, `settings.revertLevelOverride`. Add `settings.alwaysDeny` / `settings.saveAlwaysDeny` (*proposal*). `core_methods.rs`, `command_methods.rs`, `stores.rs`, `lib.rs`: remove `settings.coreGrant`, `settings.changeCoreGrant` and the grant store. The command runner implementation over `papote-process` and `papote-proxy` takes the new network judge.
- Regenerate `bindings/` (ts-rs): delete `LevelOverride`, `StateOverride`, `SettingsSaveLevelOverride*`, `SettingsRevertLevelOverride*` and the `CoreGrant*` types. Tests: `tests/levels_ws.rs`, `tests/command_ws.rs`, `tests/security_settings_ws.rs`.

**Shell**
- `ui/settings/ApprovalLevels.tsx`: workspace-scoped, plus locked rows and the Always deny section; template mode. `WorkspaceLevels.tsx`, `state/workspaceLevels.ts`, `CoreGrant.tsx`, `state/coreGrant.ts`: removed.
- `ui/settings/SecurityPages.tsx` (`ApprovalLevelsPage`: scope chip, switcher; `PermissionsPage` removed), `state/settingsCategories.ts` (tree, redirects), `state/levelRules.ts`, `api/levelWire.ts`, `api/rpc.ts`.
- `ui/cards/PermissionRefusedCard.tsx` (core branch removed); the confirmation card that draws `source: gate` (three answers, from `ConfirmationData.choices`).
- Tests: `shell/test/levelPagesDrawn.test.ts` and the settings categories tests.

## Settled points

1. **Category.** Approval levels and Risk sizes stay in the Security category, where the code has them; only Permissions leaves it. Moving them is a separate change.
2. **Never on plugin cards.** A plugin's *Add this permission?* card and its held questions (`grant_hold.rs`) are plugin permissions: their **Never** still goes to the plugin's Blocked list. Only the program and host cards of `papote.run_trimmed` use Always deny.
3. **Other gate cards** (first-use of a plugin tool, page host, `tool.add`, `settings.change`, `agent.call`): their **Always allow** keep their current meaning. Decision 4 applies to program and network cards only.
4. **Host asks mid-run.** The retry mechanism above is kept.
5. **Default approval mode** names a level id; an id the workspace lacks falls back to the default level.
6. **No re-copy.** There is no "copy from template" into an existing workspace; the person edits it by hand.
