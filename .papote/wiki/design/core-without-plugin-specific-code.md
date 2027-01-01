# Core without plugin-specific code

**Status: proposed on 2027-01-01. Not decided, not built.** Written after an audit of the code that found the core holds code made for single plugins. The person who owns Papote asked for guards, a rule in the agents' instructions and a plan of the fixes; this page is the plan. Nothing here changes how Papote behaves today.

It is for the person, who decides, and for the agents that will build each fix in a pull request of its own. Each group below says what the core does today and where, the mechanism proposed, what changes in the manifest, the core, the shell and the plugins, and what is still to decide.

How it was checked: the places below were searched again by name in the code on 2027-01-01 (the audit's line numbers were for commit 2ab9929, and `dev` has moved). What could not be found again is said so, and what was not read again is listed under [Not verified](#not-verified). The section on the guards was checked against their files the same day.

## The rule

The core (`crates/`, `shell/`, `packages/`) holds no code made for one plugin: it never names a shipped plugin (its id, tools, slots, handlers, settings or files) and never behaves differently for one. The core may change for a plugin's need, but in a general way that any plugin can use through its manifest: a field, a slot, a host capability, a contract component.

The same rule is in `.papote/instructions.md`, under "Papote's own code". A shipped plugin is then a user of the core like any plugin a person writes; removing it, or replacing it by another that declares the same things, changes nothing in the core.

What the rule does not forbid:

- A provider crate (`papote-provider-*`) is a core adapter and may name its own provider. The fault is the core naming a *plugin*, and the shell branching per provider id.
- A general capability with one user today (the browser, terminal and run capabilities; the contract components `ui-terminal`, `ui-browser`, `ui-commit-list`, `ui-blame`, `ui-conflict`, `ui-capture`, `ui-code-editor`, `ui-video`, `ui-chart`) is fine while it names no id. These are acceptable as they are.
- The Markdown `wiki` node type serves any plugin's `shell.link` scheme; only its name is the Wiki's. Acceptable.
- Tests may use shipped ids as sample data, and a few read real manifests. The guards leave tests alone.

Already clean, as the audit found (not re-checked one by one on 2027-01-01, and no guard keeps them so): no crate under `crates/` depends on `plugins/`; the shell imports nothing from `plugins/`; no core code reads a plugin's data folder under `.papote/`. Plugins depending on crates (`plugins/rust` on `papote-plugin-common`) is the right way round.

## The guards

Two tests, one per side, both run in CI (`.github/workflows/ci.yml`: `cargo test` for the workspace, and the shell's Vitest):

- [plugin_names.rs](file:crates/papote-guards/tests/guards/plugin_names.rs), run by `cargo test -p papote-guards`, for the Rust crates under `crates/`. Its scanner is [plugin_names_scan.rs](file:crates/papote-guards/tests/guards/plugin_names_scan.rs) and its tables are in [plugin_names_known.rs](file:crates/papote-guards/tests/guards/plugin_names_known.rs).
- [pluginNames.test.ts](file:shell/test/pluginNames.test.ts), run by Vitest, for `shell/src`, `packages/plugin/src` and `packages/plugin-common/src`. Its scanner is [pluginNamesScan.ts](file:shell/test/pluginNamesScan.ts) and its tables are in [pluginNamesKnown.ts](file:shell/test/pluginNamesKnown.ts).

Both work the same way. A string literal in core production code names a shipped plugin when it is exactly a plugin's id, or starts with the id followed by `.` or `__` (`files.read`, `git__push`). The ids are read from `plugins/*/plugin.json`, so a new plugin is covered at once. Tests and comments are not read. The shell's guard also reads a table keyed by plugins: an object literal whose property names include two or more plugin ids, quoted or not.

Each guard has two tables of its own, one row per file, that hold today's cases:

| Table | Holds | Effect |
|---|---|---|
| `OTHER_SENSE` | The word is not the plugin there: a program name (`docker`, `git`), a host capability (`browser`, `terminal`), an OAuth scope, a language (`rust`, `typescript`), a key. Short ids such as `map`, `qa`, `email` end here too. | Each row says why. |
| `KNOWN` | Plugin-specific code still to make general: the cases of the groups below. | Each row is removed by the pull request that fixes it. |

A case in no table fails, and the message says what to do: make the code general or, when the word means something else there, add a row to `OTHER_SENSE` with why. A row that no longer applies fails too: the pull request that removes a case must delete its row, and cannot forget to. So `KNOWN` only shrinks; no new case is added to it to pass.

What the guards do not see, and the rule still covers:

- Code built for one plugin that names no id: a module, a component, a type, an enum variant (`Picked::Anthropic`). The Ollama cases of group 3 are partly such code.
- A name in another shape: `GIT_PLUGIN_TOKEN`, `secret:anthropic/apiKey`, "the Browser plugin's setting" inside a sentence.
- A name built at run time (`format!("{id}.status")`, a template with `${…}`).
- In TypeScript, a single unquoted property name (`{ files: … }`): unquoted names are read only in a table, as said above.
- Text in prompts and in Markdown (`agents/*.md`, `plugin_authoring.md`, `workspace_recipes.md`, `permissions.md`), and JSON and CSS files.
- Names of files and types.

In Rust, a file that is test code only because its parent declares it under `#[cfg(test)]` is read as production code; the two such files have a row that says so.

Review and the rule in the agents' instructions cover what the guards do not see; see the open questions.

See [[Backend › Crates and responsibilities]] for the other architecture checks in `guards.rs`.

## How the manifest and the shell work today

Proposals below build on what exists. Checked in `plugin_authoring.md` section 2 and 6, `manifest_raw.rs` (`deny_unknown_fields`) and `plugin/offer.rs`:

- The manifest's top-level keys are fixed and an unknown key is refused. There is **no field that says a plugin provides a role**, nor one that says it stands for a provider. The existing `requires` is a map of Papote version ranges, not of roles.
- `offer` lets a plugin own a slot (`<owner id>.<name>`); other plugins lend entries to it, and the entry's own fields are declared by the owner (`entry`). A slot has a `kind` (`view` or `data`), `accepts`, a `context`, `by`.
- `shell.tab` takes `id`, `title`, `view`, and optional `icon`, `after`, `when`, `actsForPerson`, `places`. `after` names another plugin's id: the tab follows that plugin's tabs (ignored when it is absent, or when only one of the two is `experimental`). There is no rank and no group.
- `shell.link` (`scheme`, `handler`) declares the owner of a link scheme; the core answers `link.resolve` with the owner. `shell/src/state/agentList.ts` `openWorkspaceFile` already asks `link.resolve` for a `file:` link and throws `no-owner` without naming a plugin. That is the model for the other cases of group 1.
- `shell.fence` (`id`, `langs`, `frame`, `title`, `priority`) declares a code-block drawing.
- `settings` is a typed form (`boolean`, `integer`, `number`, `string`, `array`, `secret`); `permissions` may hold `secret:<id>` and `capability:<name>`.
- `conversation.workingFolder` (`handler`, `end`) gives a conversation a folder of its own; `<handler>.resolve` answers `{ path, label }`.

## Group 1: roles a plugin declares

### Today

The core reaches "the plugin that does X" by its id.

Back:

- [filter.rs](file:crates/papote-core/src/agent_file/filter.rs): `CLAUDE_CODE` maps Claude Code's tool names to `files.read` (Read), `files.search` (Grep, Glob), `files.edit` (Edit, MultiEdit), `files.write` (Write).
- [learn/mod.rs](file:crates/papote-core/src/learn/mod.rs): the teacher's tool list names `files.read` and `files.search`.
- [agent-writer.md](file:crates/papote-core/src/agents/agent-writer.md): `tools: [files.*, git.status, git.diff, git.log, git.show, …]`, and its text "You need the Files plugin…". `agents/teacher.md` is the same kind of text (not re-read).

Front (each found again by name):

- `shell/src/state/workspaceImages.ts`: `FILES_PLUGIN = "files"` and handler `file.image` fetch the images of a Markdown text, through `plugin.call`.
- `shell/src/state/promptText.ts`: Files' `sent.keep` handler, then the Files tab with `?sent=`. Its own comment says it is "the plugin `sent.keep` is called on, whoever owns `file:`".
- `shell/src/editor/DiffView.tsx` and `editor/sideClient.ts`: a `ui-diff` asks Files' backend for the `files.editor.*` contributions, even in a diff another plugin placed (`callPlugin(workspace, FILES_PLUGIN, …)`).
- `shell/src/editor/askAboutStart.ts`: `GIT_PLUGIN = "git"`, handler `owners`, for "Ask about these lines".
- `packages/plugin/src/view/util.ts` `fileLink()`: writes the `files` tab segment of a link (`workspaceLink(["files", …])`).

### Proposed

A manifest field declares roles, for instance `provides: ["workspace-files", "line-owners"]`. The core resolves a role to whichever added plugin declares it, as it resolves a link scheme to its owner. Where a mechanism already exists it is used instead:

- `file:` links: the owner of the scheme is already the answer (`agentList.ts`). `promptText.ts` and the link built by `fileLink()` should ask that owner, not name `files`.
- Image bytes: **alternative** to a role, a core method that reads a workspace file's bytes (`workspace.readFile`, the name is a proposal), since the image handler is a file read with a type. It needs the same checks a plugin's file access has (inside the workspace folder, no `..`). This is simpler than a role and removes `FILES_PLUGIN` from `workspaceImages.ts` without a new manifest field.
- Tool names in `CLAUDE_CODE`: Claude Code's `Read` maps to "the tool of the role that reads workspace files". The map holds roles, and the core finds the tool's dotted name from the provider of the role. Without a provider, the mapping is left out, as it is when Files is absent today.
- `agent-writer.md` and `teacher.md`: `tools:` is a list of dotted names read by the agent-file filter. Proposed: the same role syntax in the front matter (`tools: [role:workspace-files, …]`), and neutral wording in the text ("the plugin that reads the workspace's files"). To decide.
- Diffs and the editor's slots: see group 5, which decides who owns the editor's extension points; once the slots are named without `files.`, the diff can ask the owner of the slot instead of a plugin id.

### What changes

| Part | Change |
|---|---|
| Manifest | New optional `provides` (list of role ids); a role is declared by the core's contract (a short fixed list: `workspace-files`, `line-owners`) or free text. Only one provider per role is used; the rule for two is undecided. |
| Core | A role table built from the added plugins; a request that answers "who provides this role" to the shell; the agent filter reads roles. |
| Shell | Replace `FILES_PLUGIN` and `GIT_PLUGIN` by a role lookup; keep `link.resolve` where it exists. |
| Plugins | Files declares `workspace-files`; Git declares `line-owners`. |

### To decide

- Are roles free text (anyone can add one) or a fixed list in the contract?
- What happens with two providers of one role: the first by id (as tab ids do today), or the person chooses?
- Is `owners` a role with a handler contract (a method name and its shape), documented in `plugin_authoring.md`?
- Does an agent file name a role or a tool? Agent files are read by people.

## Group 2: presentation the manifest should carry

### Today

- [slots.ts](file:shell/src/plugins/slots.ts): `CORE_TAB_PLUGINS` is the order of the stable tabs (`dashboard`, `files`, `git`, `runner`, `terminal`, `wiki`, `mockups`, `diagrams`, `security`, `monitor`); `PROVIDER_PLUGINS` (`claude`, `gemini`, `mammouth`, `mistral`, `openai`) keeps the provider plugins' tabs together. Its comment: "Known by id, for no manifest field says a plugin is one".
- `shell/src/state/starters.ts`: `STARTERS = ["dashboard", "files", "git", "terminal"]`, with `newWorkspaceFlow.ts` and `starterStrings.ts`: the New workspace dialog's "Start with" list.
- `shell/src/state/slotWords.ts`: words and icons for slots a plugin offers (`dashboard.panel`, `security.container`, `files.symbols`, `files.tree.decorations`, `files.save.transform`, and 17 `files.editor.*`) beside the shell's own. **Its fallback already exists**: "a slot not listed is another plugin's, named by that plugin" (`slotOwner`: the id before the first dot, from `pluginCountStrings.ts`). So an entry may be deleted once the offering plugin declares its words.
- `shell/src/ui/lib/diagrams/diagramStrings.ts`: `fenceNoun` returns `mockup` for `mockup-*` and `wireframe` for `salt`.
- `shell/src/ui/lib/pluginViewIcons.tsx` and the monitor and plugin icon tables: Lucide drawings kept in a table because a shipped plugin names them; `shell/test/pluginIconsUsed.test.ts` checks that every icon a shipped plugin uses is drawn.

### Proposed

| Need | Field | Where |
|---|---|---|
| Tab order | `rank` (a number) on `shell.tab`, beside `after`; default last | replaces `CORE_TAB_PLUGINS` |
| Provider tabs together | `group` on `shell.tab` (a string; tabs of one group sit together, at the first one's place) | replaces `PROVIDER_PLUGINS` |
| Starter plugins | `starter: true` in the manifest, **or** a setting of Papote that lists them | replaces `STARTERS` |
| Words and icon of an offered slot | `words: { one, many, icon }` on the `offer` entry | replaces the plugin-owned rows of `SLOT_WORDS`; the shell's own slots stay |
| A fence's noun | `noun` on `shell.fence` (`diagram`, `wireframe`, `mockup`, or text) | replaces `fenceNoun`'s prefixes |
| Icons | every Lucide icon loaded on demand, **or** a plugin ships its own `.svg` (`icon` already takes a relative `.svg`) | replaces the drawn tables and the test |

Alternatives:

- Tab rank: keep `after` and fix the order by data (`after` chains). It needs no field, but the chain breaks when a plugin is absent, which is why a rank is proposed.
- `starter`: a manifest flag makes a third party's plugin a starter by its own say; a setting of Papote (the list of ids, edited by the person) keeps that decision with the person, but then the list names ids again, as data. Recommended: the flag, since the starters are also a catalogue decision. To decide.
- Icons: loading every Lucide icon on demand grows the bundle's chunk count; a shipped `.svg` per plugin costs the plugin a file. Check the size of an on-demand load before choosing.

### What changes

| Part | Change |
|---|---|
| Manifest | `rank` and `group` on `shell.tab`; `starter`; `words` on an `offer` entry; `noun` on `shell.fence`. Each is optional and unknown to older Papote (the manifest is strict, so `requires` must name the new version). |
| Core | Carry the fields in the plugin's view of the manifest and in `workspace/<slug>/plugins`. |
| Shell | `tabPluginOrder` sorts by `rank` then id; `providersTogether` groups by `group`; `starters.ts` reads the flag; `slotWords` falls back to the offer's words; `fenceNoun` reads the fence's noun. |
| Plugins | Each shipped plugin declares what the tables held. |

### To decide

- The tab rank of a tab whose plugin is experimental: today they come after all the stable ones; keep that rule.
- Whether the starters' order is the tab order (today's comment says so) or its own.

## Group 3: providers described by data

### Today

Back. A key-based provider's key is the secret `secret:<provider id>/apiKey`, so the plugin that holds it must have the provider's id:

- [provider_keyed.rs](file:crates/papote-server/src/provider_keyed.rs) `secret_key`: `PluginId::parse(self.picked.id())` then `SecretKey::plugin(&plugin, self.secret)`.
- [key.rs](file:crates/papote-provider-anthropic/src/key.rs): `SECRET_PLUGIN = "anthropic"`.
- `crates/papote-server/src/anthropic_key_watch.rs` watches that secret.
- Two core requests exist, one plugin each, both ungated: `claude.status` and `anthropic.status` (`crates/papote-core/src/plugin/claude_status.rs`, `anthropic_status.rs`; relayed in `crates/papote-plugin-host/src/requests.rs`; answered by `crates/papote-server/src/claude_status.rs`). A third, `provider.status`, is general in its name but answers only the plugin whose id is the provider's (`plugin/provider_status.rs`, [requests_provider.rs](file:crates/papote-plugin-host/src/requests_provider.rs) `own_provider(plugin.as_str(), …)`; `crates/papote-server/src/provider_status.rs`).
- Provider ids are an enum and tables in the core: `crates/papote-core/src/provider_pick.rs` (`Picked`), `provider_list/`, `crates/papote-server/src/config.rs`, `provider_factory.rs`, `provider_detect.rs`, `crates/papote-core/src/tiers.rs`. The provider crates run the conversations; the provider plugins only hold the key's secret and show status (a tab and a Dashboard panel: see `plugins/openai/plugin.json`, whose only permission is `secret:apiKey`, and `plugins/claude/plugin.json`).

Front:

- `shell/src/state/noProvider.ts`: `NP_PROVIDERS = ["claude-code", "anthropic", "gemini-cli"]` with guides and words per id; `ui/frame/NoProviderDialog.tsx`; `state/providerStrings.ts`.
- Ollama cases in `state/providerProblem.ts`, `providerRows.ts`, `providers.ts`.
- `state/providers.ts` `rowFix`: returns `{ kind: "key"; plugin }` from the row, taking the plugin's id to be the provider's and its secret `secret:<id>/apiKey`.
- `state/pame.ts` `PROVIDER_NAMES` and `ui/dock/look.ts`: names and colour dots per id; `state/outside.ts`.
- The Claude Code limits card (`ui/settings/ClaudeSettings.tsx`, `state/claudeSettings.ts`); `packages/plugin/src/contract.ts` exports `ClaudeStatus` and `ClaudeCli`.

`ProviderStatus` (`bindings/ProviderStatus.ts`) today carries `id`, `label`, `kind`, `state`, `detail`, `models`, `detectedModels`, `isDefault`, `defaultReason` and `problem`. It has no colour, no setup lines, no guide link, no "recommended" and no fix (plugin and secret), which is why the shell holds them per id.

### Proposed

1. The manifest says which provider a plugin stands for and which secret holds its key: a `provider` field, `{ "id": "openai", "secret": "apiKey" }`. The secret key becomes `secret:<plugin id>/<secret>` from the declaration, so a plugin's id need not be the provider's.
2. One `provider.status` request, gated on that declaration (a plugin with no `provider` field is refused), replaces `claude.status` and `anthropic.status`. The answer is today's `ProviderStatus`, plus what the plugin's own status needs (the quota and CLI of Claude Code as an optional typed block).
3. `ProviderStatus` carries what the shell now holds per id: `label`, a colour, setup lines, a guide link, whether it is recommended, and the plugin and secret that fix a missing key. The shell's `NP_PROVIDERS`, `PROVIDER_NAMES`, `look.ts` dots and `rowFix` read it.
4. A provider's limits (Claude Code's plan limits card) become settings the plugin declares (`settings`, drawn by the settings page), not a card drawn by the shell.
5. Boundary, to write in the rule and in [[Backend › Crates and responsibilities]]: a provider crate is a core adapter and may name its own provider (`papote-provider-anthropic` naming `anthropic`); the fault is the core naming a plugin and the shell branching per provider id.

**Alternative** to (1): keep the id rule (plugin id = provider id) and document it as the contract of a provider plugin. Cheaper, but then any third-party provider plugin must take the provider's id, and the core's tables still name the provider ids. The declared field removes the id coupling; the enum stays for providers the core runs.

### What changes

| Part | Change |
|---|---|
| Manifest | `provider: { id, secret }`. |
| Core | `PROVIDER_STATUS` gated on the declaration; `claude.status` and `anthropic.status` removed (or kept one release as aliases); the secret key from the declaration; `ProviderStatus` gains fields (`bindings/ProviderStatus.ts` is generated by ts-rs). |
| Shell | Delete the per-id tables and branches; draw rows from the answer. |
| Plugins | Each provider plugin declares `provider` and moves to the one request. `plugins/claude` and `plugins/anthropic` lose their own request. |

The change touches the wasm plugins' WIT (`crates/papote-plugin-runner/wit/plugin.wit` defines `claude`, `provider` and `anthropic` interfaces), so it is a contract change for installed plugins: see "To decide".

### To decide

- Does `claude.status` stay for plugins already released, and for how long?
- Where the quota (plan limits) goes in a general answer: a typed optional block or a list of meters.
- Colour: a token of the design system (`fig`, `lagoon`, …, as agents' `color`) rather than a hex, so the dots follow the theme.
- Whether the guide link and setup lines are text in the plugin (translated by the plugin) or in the catalogue. The shell's rule is that no visible text is in a component; this moves it to the plugin.

## Group 4: host capabilities and their settings

### Today

The browser, terminal and run capabilities are general: any plugin granted the capability may use them. They are `crates/papote-browser`, `papote-terminal`, `papote-runs`; `crates/papote-core/src/plugin/browser/`, `plugin/terminal.rs`, `plugin/run.rs`; `crates/papote-plugin-host/src/requests_browser*.rs`, `requests_terminal*.rs`, `requests_run.rs`; and the capabilities `browser`, `browser.person`, `terminal`, `terminal.person`, `run`, `run.person` in `crates/papote-core/src/plugin/host.rs`. Each has one user today.

What ties them to one plugin:

- The host reads the granted plugin's settings under fixed keys: `allowedHosts`, `tellSites` and `browser` (browser: `plugin/browser/origin.rs`, `check.rs`, `crates/papote-browser/src/choose.rs`, `disclose.rs`, `requests_browser.rs`); `maxSessions`, `shareNewSessions`, `defaultProfile` (terminal: `crates/papote-terminal/src/session/`, `profiles/default.rs`, `requests_terminal*.rs`).
- Texts name the plugin: "the Browser plugin's setting {ALLOWED_HOSTS}" in `plugin/browser/origin.rs` and `check.rs`, "the Browser plugin's `browser` setting" in `crates/papote-browser/src/lib.rs`; "Runner tab" in `plugin/host.rs` (`RunPerson`) and `plugin/working_folder_runs.rs`; and the shell's confirmation card, `shell/src/state/conversationStrings.ts` `card.hostChoices` ("added to the Browser plugin's allowed hosts").
- `browser.check` and `terminal.sessions_changed` (`crates/papote-plugin-host/src/terminal_counts.rs`) serve one plugin's panel and status item.
- `engine/origin_gate.rs` and `confirm.rs` speak of "the Browser plugin's origin gate".

Also here:

- `crates/papote-core/src/plugin/program_env.rs`: `ALLOWED_IN_DENIED_FAMILIES` holds `GIT_PLUGIN_TOKEN` (read by "the Git plugin's own inline credential helper, never by git") and `ALLOWED_EMPTY` holds `RUSTC_WRAPPER` and `RUSTC_WORKSPACE_WRAPPER` (set empty to turn them off).
- `shell/src/state/pluginAddress.ts` and `state/conversationMenu.ts` (`worktreeSlugOf`) know the worktree folder layout `.papote/work/<slug>` and copy the Git plugin's slug rule (`/^[a-z0-9](?:[a-z0-9-]{0,62}[a-z0-9])?$/`); the comment says "Files resolves `?wt`".

### Proposed

**Capability settings. Two options.**

- (a) The capability's contract. `plugin_authoring.md` documents the setting keys as what any plugin granted the capability provides (`allowedHosts`, `tellSites`, `browser` for `browser`; `maxSessions`, `shareNewSessions`, `defaultProfile` for `terminal`); the texts say "the plugin's setting" and take the plugin's name from the data (the plugin that holds the grant).
- (b) The manifest maps its own setting names to the capability: `"capability:browser": { "settings": { "allowedHosts": "hosts" } }`.

**Recommended: (a).** The keys are already a fixed interface, used by the host's code and its tests, and a capability that reads a setting under a name the plugin chooses needs a mapping table in every request. (b) is worth its weight only if a second plugin needs a different name for the same meaning, which nothing shows yet. The same applies to "Runner tab": the run capability's texts should name "the tab of the plugin that holds `run.person`", which the core knows from the grant.

**Environment variables.** Keep the general rule the comments of `program_env.rs` already state: a variable that only makes its program do less and names no code, path or configuration may pass. Then either give the token variable a general name any plugin's helper may read (for example `PAPOTE_PLUGIN_TOKEN`), or let a manifest declare such variables and check them against that rule. The compiler wrappers can stay on the same rule with the name as data (a list of variables, each with the reason), since they are not named for a plugin. To decide which.

**Worktree folder.** The `conversation.workingFolder` answer carries the slug (`{ path, label, slug? }`), so the shell stops copying the slug rule and the `.papote/work/<slug>` layout.

### What changes

| Part | Change |
|---|---|
| Manifest | None for (a); a capability settings map for (b). `conversation.workingFolder`'s `resolve` answer gains `slug`. |
| Core | Texts built from the grant's plugin name; a documented key list per capability; the token variable renamed or declared. |
| Shell | `card.hostChoices` says "the plugin's allowed hosts", with the plugin's name passed in; `pluginAddress.ts` and `conversationMenu.ts` read the slug from the answer. |
| Plugins | Browser and Terminal keep their keys; Git returns the slug and reads the new token name. |

### To decide

- The wording in [[Backend › Crates and responsibilities]] that calls these crates "the cores of" the Browser, Terminal and Runner plugins: to revisit, since they are general capabilities.
- Whether the `.papote/work/<slug>` folder is the core's (made for conversations, any plugin lends the handler) or the Git plugin's. If it is the Git plugin's, the shell must not know its layout at all and the address `?wt=<slug>` has to come from the answer.
- The new name of `GIT_PLUGIN_TOKEN`, and whether the old one is read for one release (installed Git plugin versions).

## Group 5: moves and wording

### Moves

- `crates/papote-plugin-common`: only `plugins/rust`, `plugins/typescript` and `plugins/shared/language-server` depend on it (checked by search on 2027-01-01), and it implements the Files plugin's `files.editor.*`, `files.symbols` and `files.save.transform` slots. Proposed: move it under `plugins/shared/`, beside `language-server`. The guard `orphans.rs` and the Cargo workspace paths must follow (the three `Cargo.toml` above name `../../../crates/papote-plugin-common`).
- `packages/plugin/src/editorExtensions.ts`, `list.ts` and `diff.ts` hold the types of slots the Files plugin owns. **To decide:** whether the editor's extension points belong to the contract (then named without `files.`, and any editor plugin may own them) or to Files (then typed in a package Files owns). The first choice also unblocks group 1's diff case.

### Wording

Examples and prose that name plugins in text compiled into the core:

- Tool descriptions: `crates/papote-core/src/call_agent.rs` (`mockups.designer`), `request_tool.rs` (`git.push`), `read_activity.rs` (`git.pull-request.merged`).
- `crates/papote-core/src/plugin_authoring.md` (the Dashboard sections and example), `agents/workspace-configurator.md` (Dashboard, Runner), `workspace_recipes.md`, `permissions.md`.
- Shell strings: `shell/src/state/agentStrings.ts` ("Files tab") and the examples in `levelRules.ts`.

Proposed: neutral examples (`acme.tool`, `acme.agent`) and "a plugin that…".

**To decide:** text that must point at real plugins (the workspace configurator proposes plugins by name, and a recipe says which plugin to add) is acceptable as data about the catalogue rather than code, as long as it sits in one file that says so, and is not spread through tool descriptions. `plugin_authoring.md` documents the Dashboard because it is the host of `dashboard.panel`; the wording can say "a plugin that offers panels" with the Dashboard as one example.

## Suggested order of the pull requests

One purpose each, under about 1,500 changed lines, those that remove the most for the least risk first. Each one removes its `KNOWN` rows. The sizes are guesses from the number of files, not measures.

1. **Neutral wording** (group 5, wording): tool descriptions, shell strings, examples in the prompts. Text only, no contract change, clears the visible names.
2. **Move `papote-plugin-common`** (group 5): a move with paths and the orphan check.
3. **Slot words and fence nouns from the manifest** (group 2): `words` on `offer`, `noun` on `shell.fence`; the fallback in `slotWords.ts` already exists.
4. **Tab rank, group and starter flag** (group 2): three optional manifest fields; removes `CORE_TAB_PLUGINS`, `PROVIDER_PLUGINS`, `STARTERS`.
5. **Capability texts and the worktree slug** (group 4): texts from the grant's plugin name, `card.hostChoices`, the `slug` in `conversation.workingFolder`.
6. **Roles** (group 1): `provides`, the role lookup, the `FILES_PLUGIN` and `GIT_PLUGIN` cases, the agent filter's map; with the image bytes method if chosen. May be split in two: roles, then the agent files.
7. **Provider declaration and one status request** (group 3), split: (a) manifest `provider` and the gated `provider.status`, (b) `ProviderStatus` fields and the shell's per-id tables, (c) the limits as settings. The largest and the only one that changes the wasm contract, so last.
8. **The editor's extension points** (group 5, types): after the decision on who owns them.
9. **Environment variables** (group 4): once the token's name is decided.
10. **Icons** (group 2): last, after the size check.

Every pull request follows the branches rules (`pnpm prepush`, tests in the same commit).

## Open questions

- Roles: free text or a fixed list; what when two plugins provide one role; is `owners` part of the contract?
- Should an agent file name a role (`role:workspace-files`), or should these agents move to the plugin that owns them?
- `starter`: a manifest flag or a setting of Papote?
- Icons: every Lucide icon on demand, or a plugin ships its own `.svg`?
- Providers: how long does `claude.status` stay for plugins already released? Is colour a design token?
- Capability settings: (a) the capability's contract, as recommended, or (b) a manifest mapping?
- Who owns the `.papote/work/<slug>` folder, the core or the Git plugin?
- The token variable: a general name, or declared in the manifest and checked against the rule?
- The editor's extension points: the contract's, or Files'?
- Is text that points at real plugins in the workspace configurator and the recipes acceptable as catalogue data?
- Should text in prompts and Markdown get a guard too (a test over `agents/*.md` and the guides), since the two guards do not read them?

## Not verified

- Not re-read on 2027-01-01, kept from the audit: `agents/teacher.md`, `ui/frame/NoProviderDialog.tsx`, `state/outside.ts`, `ui/settings/ClaudeSettings.tsx`, `state/claudeSettings.ts`, the exports `ClaudeStatus` and `ClaudeCli` in `packages/plugin/src/contract.ts`, `monitorIcons.tsx`, `pluginIcons.tsx`, `workspace_recipes.md`, `permissions.md`, `agentStrings.ts`, `levelRules.ts`, `anthropic_key_watch.rs`, `provider_pick.rs`, `provider_factory.rs`, `tiers.rs`, and the terminal and run texts named in group 4.
- Proposed field names (`provides`, `rank`, `group`, `starter`, `words`, `noun`, `provider`, `slug`, `workspace.readFile`, `PAPOTE_PLUGIN_TOKEN`) are proposals; none exists.
