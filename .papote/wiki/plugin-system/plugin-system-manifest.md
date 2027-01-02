# Plugin system › Manifest

`plugin.json` is the whole contract between a plugin and the core: what it is, what it may touch, what it lends and what it offers. This page groups the keys for a developer writing or reading one. Part of [[Plugin system]].

The reader is strict: an unknown key is refused at the top level and inside every entry of a core slot, so a typo never passes silently. A core key that breaks a rule refuses the whole manifest; a store-page key that does is dropped with a warning shown on the plugin's settings page. The keys are read into `Raw` by [manifest_raw.rs](file:crates/papote-core/src/plugin/manifest_raw.rs) and checked by `parse` in [manifest.rs](file:crates/papote-core/src/plugin/manifest.rs), the cross-field rules by [manifest_checks.rs](file:crates/papote-core/src/plugin/manifest_checks.rs); every key, with an example plugin, is in [plugin_authoring.md](file:crates/papote-core/src/plugin_authoring.md) §2 and §6. Bundled manifests: [plugins/git](file:plugins/git/plugin.json), [plugins/monitor](file:plugins/monitor/plugin.json).

## Identity

| Key | Rule |
|---|---|
| `id` | Lowercase letters, digits, `-`, `_`; at most 24 characters; never `__`; not `papote`, `shell`, `conversation`, `own` or `mcp`. Grants and settings are keyed by it: never change it |
| `name` | One line, at most 64 characters; it signs the plugin's toasts and cards |
| `version`, `api` | A semver string; `api` must be `1` |
| `papote` | Optional range of Papote versions; checked at install and at load |
| `description`, `category`, `icon`, `logo`, `mark`, `experimental` | Shown in the Marketplace and on tiles; an `experimental` plugin is listed only while the setting for experimental plugins is on |
| `publisher`, `about`, `screenshots`, `keywords`, `homepage`, `repository`, `support`, `license`, `releaseNotes` | The store page, read leniently |

## Backend and power

| Key | Rule |
|---|---|
| `backend` | `kind` (`wasm` or `native`), `component` or `run` with per-OS argv, `keepAlive`; none for views only ([[Plugin system › Anatomy]]) |
| `power` | `true` allows a native backend, page views, `ui` and `frames` |
| `ui`, `frames` | A power plugin's changes to Papote's own interface; `frames` also sets what an embedded frame may do, by origin |

## Permissions and tools

| Key | Rule |
|---|---|
| `permissions` | A list of items `kind:target`, or objects (`item` with `version`, `optional`, `label`, `why`): `files.read`, `files.write`, `files.cache`, `program`, `network`, `embed`, `secret`, `capability`. The add card lists each; what they mean is in [[Plugin grants]] |
| `capability:<name>` | The host capabilities ([host.rs](file:crates/papote-core/src/plugin/host.rs), `HostCapability`): `capture.window`, `capture.screen`, `clipboard.write`, `globalKey`, `browser`, `browser.person`, `terminal`, `terminal.person`, `run`, `run.person`, `automation`, `reveal`, `conversations.read` and `provider.detect`. Large, except `clipboard.write`, `capture.window`, `conversations.read` and `provider.detect` (small). `conversations.read` lets the backend send `conversation.list` and the views hear `conversations.changed`, and reads the workspace's conversation list, never what is said in it; `provider.detect` lets the backend send `provider.detect`, which has Papote check again the provider whose id is the plugin's own, so the model lists follow a model it added or removed ([[Plugin system › Runtime#Protocol]]) |
| `programs` | Extra facts about granted programs, such as `homes` |
| `tools` | The agent tools by bare name, each `{ "size": "small" \| "medium" \| "large" }` (small by default), and `"upfront": true` for an essential tool whose definition is sent at the start of every request ([[Agents › Tools loaded on demand]]). The real list comes from the backend's `tools/list`; a tool's full name is `<plugin>__<tool>`, the tool part at most 38 characters |
| `confirm` | The older map from a tool to the reason the gate's card gives; the `tools` sizes now make it, and an entry here can still change the reason |

## Settings and secrets

| Key | Rule |
|---|---|
| `settings` | A form the settings page draws: each key has a `type` (`boolean`, `integer`, `number`, `string`, `array`, `secret`), `title`, `default`, and a subset of JSON Schema (`oneOf`, `minimum`, `maximum`). The page draws the keys in the order the manifest writes them (`SettingsPage.order`) and shows no default beside a setting: **Reset to default** appears on a changed one, its tooltip naming the default; an `array` whose `items` have `oneOf` or `enum` is one tick per choice ([pluginSettings.ts](file:shell/src/state/pluginSettings.ts), [SettingRow.tsx](file:shell/src/ui/settings/SettingRow.tsx)). Values reach the backend in `initialize` and `papote/settings.changed` |
| `secret:<id>` item and `secret` type | A secret is declared as a permission item `secret:<id>`; a setting of type `secret` must be declared there too, and its value goes to the secret store, never to the settings file ([[Secrets]]) |

## What it lends and offers

| Key | Rule |
|---|---|
| `contribute` | A map from slot id to a list of entries. The twelve core slots are typed and read strictly ([[Plugin system › Core slots]]); any other key is another plugin's slot, kept as written. A lent entry may also name plugin ids in `before`, `after` and `conflicts`: adding is refused when a conflicting plugin is in the same add or already added ([added.rs](file:crates/papote-core/src/plugin/added.rs)). An entry lent to another plugin's view slot, such as a `dashboard.panel`, may set `actsForPerson: true` (see the rules below) |
| `offer` | The slots the plugin lets others fill, by bare name, each with a `kind` and an `accepts`; the full id is `<plugin id>.<name>`. Naming, kinds and context are in [[UI guidelines › Slots]]; the code is [offer.rs](file:crates/papote-core/src/plugin/offer.rs) |
| `requires` | Plugin id to semver range. Adding a plugin adds the ones it requires that are missing; removing one is refused while another added plugin requires it |

## Agents and guidance

| Key | Rule |
|---|---|
| `agents` | Globs of agent files in the plugin (`["agents/*.md"]`); outside the plugin an agent is `<plugin id>.<name>` |
| `guide` | A Markdown file given to agents by `papote__guide` |
| `note` | One short line (cut to 600 characters) under Plugin notes, for every agent offered one of the plugin's tools; for every agent of the workspace when `tools` names none |
| `instructions` | Rules in the plugin's words, written with the note, each only where its `when` holds: `[{ "text": "…", "when": ["tool:git.stage", "git"] }]`. Terms: `tool:<name or glob>` (a dotted name or glob), `plugin:<id>`, `git`. Read strictly: an unknown or malformed term, an empty text, a hidden character, over 8 entries, over 600 characters in one or 1,500 in all refuses the manifest ([manifest_instructions.rs](file:crates/papote-core/src/plugin/manifest_instructions.rs)). A new or changed `note` or `instructions` sets `noteChanged` in a version's power changes ([install_powers.rs](file:crates/papote-core/src/plugin/install_powers.rs)). How they reach an agent: [[Agents › Instructions#A plugin's words]] |

## Rules between keys

- A `handler` in `contribute` needs a `backend`.
- A `global` command needs `permissions.host` `globalKey`; a menu item with `copy` needs `clipboard.write`; a view marked `actsForPerson` needs a `person` host capability (`browser.person`, `terminal.person` or `run.person`), and each of those needs its base capability too.
- `actsForPerson` on a lent entry needs a `view` on it and must be a boolean ([contribute_parse.rs](file:crates/papote-core/src/plugin/contribute_parse.rs)). It is the lending plugin's flag, judged against the lending plugin's grant as for its own tab; the slot's owner gains nothing from it ([view_ref.rs](file:crates/papote-core/src/plugin/view_ref.rs)). An update that gains an acting view is left for the person ([install_powers.rs](file:crates/papote-core/src/plugin/install_powers.rs)). Terminal's and Runner's dashboard panels use it ([[Dashboard plugin#Acting for the person]]).
- A view path is relative, `/`-separated, without `..`, and the file must exist.
- A native `run` whose first element is a bare program needs `program:<name>` in `permissions`.
