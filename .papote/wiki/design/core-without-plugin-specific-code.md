# Core without plugin-specific code

**Status: proposed on 2027-01-01; its open questions decided by the person on 2027-01-02 (see [Decisions](#decisions)). Not built.** Written after an audit of the code that found the core holds code made for single plugins. The person who owns Papote asked for guards, a rule in the agents' instructions and a plan of the fixes; this page is the plan. Nothing here changes how Papote behaves today.

It is for the person, who decides, and for the agents that will build each fix in a pull request of its own. Each group below says what the core does today and where, the mechanism proposed, what changes in the manifest, the core, the shell and the plugins, and what the person decided on 2027-01-02.

How it was checked: the places below were searched again by name in the code on 2027-01-01 (the audit's line numbers were for commit 2ab9929, and `dev` has moved). What could not be found again is said so, and what was not read again is listed under [Not verified](#not-verified). The section on the guards was checked against their files the same day.

## The rule

The core (`crates/`, `shell/`, `packages/`) holds no code made for one plugin: it never names a shipped plugin (its id, tools, slots, handlers, settings or files), in code or in the text it ships (prompts, tool descriptions, guides), and never behaves differently for one. The core may change for a plugin's need, but in a general way that any plugin can use through its manifest: a field, a slot, a host capability, a contract component.

The same rule is in `.papote/instructions.md`, under "Papote's own code". A shipped plugin is then a user of the core like any plugin a person writes; removing it, or replacing it by another that declares the same things, changes nothing in the core.

What the rule does not forbid:

- A provider crate (`papote-provider-*`) is a core adapter and may name its own provider. The fault is the core naming a *plugin*, and the shell branching per provider id.
- A general capability with one user today (the browser, terminal and run capabilities; the contract components `ui-terminal`, `ui-browser`, `ui-commit-list`, `ui-blame`, `ui-conflict`, `ui-capture`, `ui-code-editor`, `ui-video`, `ui-chart`) is fine while it names no id. These are acceptable as they are.
- The Markdown `wiki` node type serves any plugin's `shell.link` scheme; only its name is the Wiki's. Acceptable.
- Tests may use shipped ids as sample data, and a few read real manifests. The guards leave tests alone.

Already clean, as the audit found (not re-checked one by one on 2027-01-01, and no guard keeps them so): no crate under `crates/` depends on `plugins/`; the shell imports nothing from `plugins/`; no core code reads a plugin's data folder under `.papote/`. Plugins depending on crates (`plugins/rust` on `papote-plugin-common`) is the right way round.

## The guards

Three tests, all run in CI (`.github/workflows/ci.yml`: `cargo test` for the workspace, and the shell's Vitest):

- [plugin_names_md.rs](file:crates/papote-guards/tests/guards/plugin_names_md.rs), run by `cargo test -p papote-guards`, for the core's shipped Markdown (described below). Its scanner is [plugin_names_md_scan.rs](file:crates/papote-guards/tests/guards/plugin_names_md_scan.rs) and its tables are in [plugin_names_md_known.rs](file:crates/papote-guards/tests/guards/plugin_names_md_known.rs).
- [plugin_names.rs](file:crates/papote-guards/tests/guards/plugin_names.rs), run by `cargo test -p papote-guards`, for the Rust crates under `crates/`. Its scanner is [plugin_names_scan.rs](file:crates/papote-guards/tests/guards/plugin_names_scan.rs) and its tables are in [plugin_names_known.rs](file:crates/papote-guards/tests/guards/plugin_names_known.rs).
- [pluginNames.test.ts](file:shell/test/pluginNames.test.ts), run by Vitest, for `shell/src`, `packages/plugin/src` and `packages/plugin-common/src`. Its scanner is [pluginNamesScan.ts](file:shell/test/pluginNamesScan.ts) and its tables are in [pluginNamesKnown.ts](file:shell/test/pluginNamesKnown.ts).

The two code guards work the same way. A string literal in core production code names a shipped plugin when it is exactly a plugin's id, or starts with the id followed by `.` or `__` (`files.read`, `git__push`). The ids are read from `plugins/*/plugin.json`, so a new plugin is covered at once. Tests and comments are not read. The shell's guard also reads a table keyed by plugins: an object literal whose property names include two or more plugin ids, quoted or not.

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
- Text in prompts and in Markdown other than what the Markdown guard reads, and JSON and CSS files.
- Names of files and types.

In Rust, a file that is test code only because its parent declares it under `#[cfg(test)]` is read as production code; the two such files have a row that says so.

Review and the rule in the agents' instructions cover what the guards do not see.

The Markdown guard (pull request 2 below, decided in [Decisions](#decisions)) reads every `.md` file that a production `include_str!` under `crates/` reads, found from those calls so a new one is covered: the agent files, `rules.md`, `permissions.md`, `new_workspace.md`, `plugin_authoring.md`, `workspace_recipes.md` and the use-case pages under `docs/use-cases/`. HTML comments are read, since the conditional blocks live in them; bare words in prose are not. A case is a plugin's tool or slot (a shipped id followed by `.` or `__` and a name: `acme.push`, `acme__add_panel`), a condition term (`tool:<id>…`, `plugin:<id>`), or the manifest `name` followed by `tab`, `plugin`, `panel` or `pane` ("the Acme tab"). It has its own `OTHER_SENSE` (permission kinds such as `files.read`, an OAuth scope, host capabilities such as `browser.person`) and `KNOWN` (the agent writer's and the Teacher's tools and the `tool:files.write` condition of `permissions.md`, for pull request 8; the configurator, the recipes and the use-case pages, for pull request 9), checked as the other guards check theirs.

The guards already caught one case: `shell/src/state/webLinks.ts` landed on `dev` on 2027-01-01, after the audit, and the shell's guard failed on it in the pull request's CI run; it is now a `KNOWN` row of group 1.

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
- `shell/src/state/webLinks.ts` (on `dev` since 2027-01-01): `BROWSER_SCHEME = "browser"`: a web link the person clicks opens in the tab of the plugin owning the `browser:` scheme, the Browser plugin's link scheme ("the first by id, should two claim it").
- `packages/plugin/src/view/util.ts` `fileLink()`: writes the `files` tab segment of a link (`workspaceLink(["files", …])`).

### Proposed

A manifest field declares roles, for instance `provides: ["workspace-files", "line-owners"]`. The core resolves a role to whichever added plugin declares it, as it resolves a link scheme to its owner. Roles are a fixed list in the contract: `workspace-files`, `line-owners` and `web-pages` (names proposed). When two added plugins provide one role, the first added is used, as for link schemes (`plugin/links.rs`). Where a mechanism already exists it is used instead:

- `file:` links: the owner of the scheme is already the answer (`agentList.ts`). `promptText.ts` and the link built by `fileLink()` should ask that owner, not name `files`.
- Image bytes: **alternative** to a role, a core method that reads a workspace file's bytes (`workspace.readFile`, the name is a proposal), since the image handler is a file read with a type. It needs the same checks a plugin's file access has (inside the workspace folder, no `..`). This is simpler than a role and removes `FILES_PLUGIN` from `workspaceImages.ts` without a new manifest field.
- Tool names in `CLAUDE_CODE`: Claude Code's `Read` maps to "the tool of the role that reads workspace files". The map holds roles, and the core finds the tool's dotted name from the provider of the role. Without a provider, the mapping is left out, as it is when Files is absent today.
- `agent-writer.md` and `teacher.md`: `tools:` is a list of dotted names read by the agent-file filter. An agent file names a role there (`tools: [role:workspace-files, …]`), which the filter turns into the tools of the plugin that provides it; the text says "the plugin that reads the workspace's files".
- "Ask about these lines": `owners` becomes the handler of the `line-owners` role, its method name and the shape of its answer written in the contract (`plugin_authoring.md`), so any plugin providing the role answers it.
- Web links: the plugin that provides `web-pages` opens them in its tab; `webLinks.ts` asks for the role, not for the owner of `browser:`.
- Diffs and the editor's slots: the editor's extension points become the contract's (group 5); once the slots are named without `files.`, the diff asks the owner of the slot instead of a plugin id.

### What changes

| Part | Change |
|---|---|
| Manifest | New optional `provides`: role ids from the contract's fixed list (`workspace-files`, `line-owners`, `web-pages`). When two added plugins provide one role, the first added is used. |
| Core | A role table built from the added plugins; a request that answers "who provides this role" to the shell; the agent filter expands `role:` entries. |
| Shell | Replace `FILES_PLUGIN`, `GIT_PLUGIN` and `BROWSER_SCHEME` by a role lookup; keep `link.resolve` where it exists. |
| Plugins | Files declares `workspace-files`; Git declares `line-owners` and answers its handler; Browser declares `web-pages`. |

### Decided (2027-01-02)

- Roles are a fixed list in the contract, not free text.
- Two plugins that provide one role: the first added is used, as for link schemes.
- `owners` is the handler of the `line-owners` role, with its method and the shape of its answer written in the contract.
- An agent file names a role in `tools:`, not a plugin's tool.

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
| Starter plugins | `starter: true` in the manifest | replaces `STARTERS` |
| Words and icon of an offered slot | `words: { one, many, icon }` on the `offer` entry | replaces the plugin-owned rows of `SLOT_WORDS`; the shell's own slots stay |
| A fence's noun | `noun` on `shell.fence` (`diagram`, `wireframe`, `mockup`, or text) | replaces `fenceNoun`'s prefixes |
| Icons | the drawn Lucide icons stay, as one generic set of the shell: no table, name or comment ties an icon to a plugin, and any plugin may use any of them | the per-plugin tables join the generic set |

Alternative not taken: keep `after` and fix the tab order by data (`after` chains). It needs no field, but the chain breaks when a plugin is absent, which is why a rank is proposed.

### What changes

| Part | Change |
|---|---|
| Manifest | `rank` and `group` on `shell.tab`; `starter`; `words` on an `offer` entry; `noun` on `shell.fence`. Each is optional and unknown to older Papote (the manifest is strict, so `requires` must name the new version). |
| Core | Carry the fields in the plugin's view of the manifest and in `workspace/<slug>/plugins`. |
| Shell | `tabPluginOrder` sorts by `rank` then id; `providersTogether` groups by `group`; `starters.ts` reads the flag; `slotWords` falls back to the offer's words; `fenceNoun` reads the fence's noun; the icon tables become one generic set. |
| Plugins | Each shipped plugin declares what the tables held. |

### Decided (2027-01-02)

- Starters: a manifest flag, `starter: true`, not a setting of Papote.
- Icons: the drawn set stays, as generic icons; no on-demand loading of every Lucide icon, no `.svg` required of a plugin.

Left to its pull request: a tab whose plugin is experimental keeps today's rule (after all the stable ones); whether the starters' order is the tab order, as today's comment says, or its own.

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
2. One `provider.status` request, gated on that declaration (a plugin with no `provider` field is refused), replaces `claude.status` and `anthropic.status`, which stay one release as aliases of it for the plugins already released, then go. The answer is today's `ProviderStatus` plus `meters`, a list of `{ label, used, limit, resets }` (names proposed) for plan limits, drawn by the shell's meter component the same way for any provider; Claude Code's CLI facts (path, version, sign-in) become generic detail lines.
3. `ProviderStatus` carries what the shell now holds per id: `label`, a colour as a design-system token (`fig`, `lagoon`, …, as agents' `color`), setup lines and a guide link, whether it is recommended, and the plugin and secret that fix a missing key. The setup lines and the guide link are filled by the provider adapter (the `papote-provider-*` crate, which may name its own provider), so they show before any plugin is added. The shell's `NP_PROVIDERS`, `SETUP_GUIDES`, `PROVIDER_NAMES`, `look.ts` dots and `rowFix` read it.
4. A provider's plan limits (today Claude Code's card in Settings, `ui/settings/ClaudeSettings.tsx`) are the status's `meters`, not a card the shell draws for one provider.
5. Boundary, to write in the rule and in [[Backend › Crates and responsibilities]]: a provider crate is a core adapter and may name its own provider (`papote-provider-anthropic` naming `anthropic`); the fault is the core naming a plugin and the shell branching per provider id.

**Alternative** to (1): keep the id rule (plugin id = provider id) and document it as the contract of a provider plugin. Cheaper, but then any third-party provider plugin must take the provider's id, and the core's tables still name the provider ids. The declared field removes the id coupling; the enum stays for providers the core runs.

### What changes

| Part | Change |
|---|---|
| Manifest | `provider: { id, secret }`. |
| Core | `PROVIDER_STATUS` gated on the declaration; `claude.status` and `anthropic.status` kept one release as aliases, then removed; the secret key from the declaration; `ProviderStatus` gains the colour token, the adapter's setup lines and guide link, and `meters` (`bindings/ProviderStatus.ts` is generated by ts-rs). |
| Shell | Delete the per-id tables and branches, and the Claude Code limits card; draw rows and meters from the answer. |
| Plugins | Each provider plugin declares `provider` and moves to the one request. `plugins/claude` and `plugins/anthropic` lose their own request after the aliases' release. |

The change touches the wasm plugins' WIT (`crates/papote-plugin-runner/wit/plugin.wit` defines `claude`, `provider` and `anthropic` interfaces), so it is a contract change for installed plugins: hence the aliases for one release.

### Decided (2027-01-02)

- `claude.status` and `anthropic.status` stay one release as aliases of `provider.status`, then go.
- Plan limits: a list of meters in the general answer, not a typed block shaped on one provider's plans.
- Colour: a design-system token, so the dots follow the theme.
- Setup lines and guide link: filled by the provider adapter, neither by the plugin nor by the catalogue.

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

**Capability settings: a map in the manifest.** A plugin granted a capability maps its own setting names to the ones the capability reads, for instance `"capability:browser": { "settings": { "allowedHosts": "hosts" } }` (shape proposed). The capability's contract in `plugin_authoring.md` lists what each capability reads (`allowedHosts`, `tellSites`, `browser` for `browser`; `maxSessions`, `shareNewSessions`, `defaultProfile` for `terminal`), and the host reads each through the plugin's map, so a second plugin need not take the first one's names. The texts say "the plugin's setting" and take the plugin's name from the data (the plugin that holds the grant); "Runner tab" becomes "the tab of the plugin that holds `run.person`", which the core knows from the grant. The plan had first recommended the keys as the capability's contract alone; the person chose the map.

**Environment variables: declared in the manifest.** A plugin declares the variables of a denied family its programs need (the Git plugin's `GIT_PLUGIN_TOKEN`, read by its own credential helper), each with why. The core checks each declaration against the rule the comments of `program_env.rs` state (the variable only makes its program do less, or is read by the plugin's own helper, and names no code, path or configuration) and refuses the manifest otherwise; `ALLOWED_IN_DENIED_FAMILIES` loses the Git plugin's entry. The check must refuse a name that makes a tool run code or read a configuration (`GIT_SSH_COMMAND`), which a denied family's prefix alone does not tell. The compiler wrappers (`RUSTC_WRAPPER`, `RUSTC_WORKSPACE_WRAPPER`, allowed empty only) stay a general rule of the core, since they are not named for a plugin.

**Worktree folder: the Git plugin's.** `.papote/work/<slug>` is the Git plugin's layout, and the shell does not know it: the `conversation.workingFolder` answers carry what the shell shows and links to (the slug, and the address `?wt=<slug>`), so `pluginAddress.ts` and `conversationMenu.ts` stop copying the slug rule and the layout.

### What changes

| Part | Change |
|---|---|
| Manifest | A capability settings map; declared environment variables; `conversation.workingFolder`'s answers gain the slug and the address the shell shows. |
| Core | The host reads a capability's settings through the plugin's map; texts built from the grant's plugin name; declared variables checked, and the Git plugin's entry out of `ALLOWED_IN_DENIED_FAMILIES`. |
| Shell | `card.hostChoices` says "the plugin's allowed hosts", with the plugin's name passed in; `pluginAddress.ts` and `conversationMenu.ts` read the slug and the address from the answer and no longer know `.papote/work/`. |
| Plugins | Browser and Terminal declare their settings maps; Git declares `GIT_PLUGIN_TOKEN` and returns the slug and the address. |

### Decided (2027-01-02)

- Capability settings: a map in the manifest, from the plugin's setting names to the capability's.
- The `.papote/work/<slug>` folder is the Git plugin's: the shell does not know its layout.
- `GIT_PLUGIN_TOKEN`: declared in the Git plugin's manifest and checked, not renamed.

Left to the pull requests: the exact check a declared variable passes; whether the core keeps today's built-in exception one release for installed Git plugins that do not declare the variable yet, as the old provider requests do; the wording in [[Backend › Crates and responsibilities]] that calls these crates "the cores of" the Browser, Terminal and Runner plugins, since they are general capabilities.

## Group 5: moves and wording

### Moves

- `crates/papote-plugin-common`: only `plugins/rust`, `plugins/typescript` and `plugins/shared/language-server` depend on it (checked by search on 2027-01-01), and it implements the Files plugin's `files.editor.*`, `files.symbols` and `files.save.transform` slots. Proposed: move it under `plugins/shared/`, beside `language-server`. The guard `orphans.rs` and the Cargo workspace paths must follow (the three `Cargo.toml` above name `../../../crates/papote-plugin-common`).
- `packages/plugin/src/editorExtensions.ts`, `list.ts` and `diff.ts` hold the types of slots the Files plugin owns. Decided: the editor's extension points belong to the contract. They become core slots, named without `files.` (`editor.*`, names proposed) and typed like `shell.tab`, and any editor plugin may draw them. This also unblocks group 1's diff case.

### Wording

Examples and prose that name plugins in text compiled into the core:

- Tool descriptions: `crates/papote-core/src/call_agent.rs` (`mockups.designer`), `request_tool.rs` (`git.push`), `read_activity.rs` (`git.pull-request.merged`).
- `crates/papote-core/src/plugin_authoring.md` (the Dashboard sections and example), `agents/workspace-configurator.md` (Dashboard, Runner), `workspace_recipes.md`, `permissions.md`.
- Shell strings: `shell/src/state/agentStrings.ts` ("Files tab") and the examples in `levelRules.ts`.

Decided: no text compiled into the core names a real plugin, not even as data about the catalogue.

- Tool descriptions, rules and shell strings use neutral examples (`acme.tool`, `acme.agent`) and "a plugin that…".
- `plugin_authoring.md` says "a plugin that offers panels"; the Dashboard's own sections (`dashboard.panel`) move to the Dashboard plugin's guide.
- The workspace recipes and the configurator's knowledge of plugins move out of the core: each plugin describes its own use cases, and the configurator reads them at run time, through `papote.search_plugins` and the plugins' guides. Where a plugin writes its use cases (its manifest or its guide) is for that pull request.

## Suggested order of the pull requests

One purpose each, under about 1,500 changed lines, those that remove the most for the least risk first. Each one removes its `KNOWN` rows. The sizes are guesses from the number of files, not measures.

1. **Neutral examples** (group 5, wording): tool descriptions, rules, shell strings and the plugin guide's examples; the Dashboard's sections move to its own guide. Text only, no contract change.
2. **The Markdown guard** (decided): a third guard over the core's Markdown (agent files, the plugin guide, the recipes, `permissions.md`) that fails on a plugin's id or tool, with its own two tables. After 1, so its `KNOWN` starts with what 1 leaves (the recipes, the configurator, the agent files' tools).
3. **Move `papote-plugin-common`** (group 5): a move with paths and the orphan check.
4. **Slot words and fence nouns from the manifest** (group 2): `words` on `offer`, `noun` on `shell.fence`; the fallback in `slotWords.ts` already exists.
5. **Tab rank, group and starter flag** (group 2): three optional manifest fields; removes `CORE_TAB_PLUGINS`, `PROVIDER_PLUGINS`, `STARTERS`.
6. **Capability settings map, texts and the worktree folder** (group 4): the map in the manifest, texts from the grant's plugin name, `card.hostChoices`, the slug and the address in the `conversation.workingFolder` answers.
7. **The editor's extension points** (group 5): the `files.editor.*` slots become core slots of the contract. Before 8, whose diff case needs them.
8. **Roles** (group 1): `provides` and the fixed list, the role lookup, the `FILES_PLUGIN`, `GIT_PLUGIN` and `BROWSER_SCHEME` cases, the `line-owners` handler, `role:` in agent files. May be split in two: roles, then the agent files.
9. **Recipes and plugin knowledge out of the core** (group 5): each plugin describes its use cases and the configurator reads them at run time. After 8, so the agent files already name roles.
10. **Provider declaration and one status request** (group 3), split: (a) manifest `provider`, the gated `provider.status` and the two aliases; (b) the colour token, the adapters' setup lines and guide links, and `meters`, with the shell's per-id tables and the Claude Code limits card gone; (c) one release later, the aliases removed. The largest, and the only one that changes the wasm contract.
11. **Environment variables** (group 4): declared variables and their check.
12. **Icons as a generic set** (group 2): the per-plugin tables join the shell's generic set. Small.

Every pull request follows the branches rules (`pnpm prepush`, tests in the same commit).

## Decisions

Decided by the person on 2027-01-02, on the open questions of this page's first version:

| Question | Decision |
|---|---|
| Roles: free text or a fixed list? | A fixed list in the contract. |
| Two plugins that provide one role? | The first added is used. |
| Is `owners` part of the contract? | Yes: the handler of the `line-owners` role, written in the contract. |
| Agent files: a role or a tool? | A role in `tools:`. |
| Starters: a manifest flag or a setting? | A manifest flag. |
| Icons? | The drawn set stays, as generic icons. |
| How long do `claude.status` and `anthropic.status` stay? | One release, as aliases of `provider.status`. |
| A provider's colour? | A design-system token. |
| Plan limits in the provider status? | A list of meters. |
| A provider's setup lines and guide link? | Filled by the provider adapter. |
| Capability settings? | A map in the manifest. |
| Who owns `.papote/work/<slug>`? | The Git plugin. |
| The token variable? | Declared in the manifest and checked. |
| The editor's extension points? | The contract's. |
| Text that points at real plugins? | Nowhere in the core. |
| A guard for prompts and Markdown? | Yes, over all the core's Markdown. |

Left to the pull requests that build them: the names of roles, fields and slots (proposals on this page); the check a declared variable passes, and the token's transition for installed Git plugins; the image bytes of group 1 (the `workspace-files` role or a core method); the starters' order; where a plugin writes its use cases.

## Not verified

- Not re-read on 2027-01-01, kept from the audit: `agents/teacher.md`, `ui/frame/NoProviderDialog.tsx`, `state/outside.ts`, `ui/settings/ClaudeSettings.tsx`, `state/claudeSettings.ts`, the exports `ClaudeStatus` and `ClaudeCli` in `packages/plugin/src/contract.ts`, `monitorIcons.tsx`, `pluginIcons.tsx`, `workspace_recipes.md`, `permissions.md`, `agentStrings.ts`, `levelRules.ts`, `anthropic_key_watch.rs`, `provider_pick.rs`, `provider_factory.rs`, `tiers.rs`, and the terminal and run texts named in group 4.
- Proposed names (`provides`, `web-pages`, `role:`, `rank`, `group`, `starter`, `words`, `noun`, `provider`, `meters`, `slug`, `editor.*`, `workspace.readFile`) are proposals; none exists.
