# Plugin grants

A grant is what the person agreed that one plugin may reach in one workspace. The runner is started from it, never from the manifest on disk ([[Plugin isolation]]).

**Checked against the code on 2026-12-28.**

## What is stored

`PluginGrant` is a row of `workspace_plugins` in SQLite, per workspace and plugin ([schema.rs](file:crates/papote-store-sqlite/src/schema.rs)). It is the person's own and never in the workspace folder, so a cloned repository cannot add a plugin or grant it anything. It holds:

- **Granted** and **Blocked**: lists of items ([grant_items.rs](file:crates/papote-core/src/plugin/grant_items.rs)), with where each granted item came from (`origins`).
- The older `permissions` block, kept in step as the view the runner's start configuration and cards read.
- The backend kind, the component's SHA-256, `power`, and the recorded path and version check of each granted program.
- `place`: the copy of the plugin the grant was given to ([grant_place.rs](file:crates/papote-core/src/plugin/grant_place.rs)): `folder` (a saved local folder, its path), `given` (a folder given at start, `--plugins-dir` or a debug build's `plugins/`, its path), `installed` (with its origin: a source id and signing key, a file path, or `recovered` for a record rebuilt from the disk) or `unknown`. A grant saved before places were recorded is given, once, at the first start after the update, the place of the copy found then, or `unknown` when its plugin is not found (its source turned off, its folder out of reach): it is then held back until added again ([gateway_add.rs](file:crates/papote-core/src/plugin/gateway_add.rs)).

## Items

An item is `kind:target`: a value (`network:https://ghcr.io`) or a glob (`network:https://*.example.com`). Two spellings of one thing are the same item. `secret` and `capability` take no glob ([item.rs](file:crates/papote-core/src/permission_items/item.rs)).

| Kind | Reaches | Size |
|---|---|---|
| `program` | A program run as the person | Medium; large for shells, interpreters, `docker`, `kubectl`, `ssh`, `sudo` and similar, and for `program:*`. Always large as a request at run time (below) |
| `files.read`, `files.cache` | A folder to read; a folder for cache files | Small |
| `files.write` | A folder to write | Medium in the workspace, `${data}` and `${cache}`; large elsewhere |
| `network`, `page`, `embed` | Connecting to an origin; opening its pages; showing it in a frame | Small for one origin; large for a glob |
| `secret` | One of the plugin's own secrets ([[Secrets]]) | Medium |
| `capability` | A host capability (`terminal`, `run`, `browser`…) | Large; small for `clipboard.write`, `capture.window`, `conversations.read` and `provider.detect` |
| `tool` | A call of a plugin's tool | Small unless the plugin declares more; judged by the agent's approval level, never granted to a plugin |

`capability:conversations.read` lets a plugin ask the core for the workspace's conversation list (titles, states, tags, agents, dates and costs, never what is said) and hear when it changes ([[Plugin system › Runtime#Protocol]]). The host reads the grant at each request, so removing the item stops the answers at once.

`capability:provider.detect` lets a plugin have Papote check again the provider whose id is its own, as **Detect** does for it ([[Plugin system › Runtime#Its provider checked again]]). The add card says it "Can have Papote check its own provider again, as the Detect button does, so the model lists show the models it added or removed" ([host.rs](file:crates/papote-core/src/plugin/host.rs), `label`). It is small because the plugin learns nothing from it (the answer holds no key, path or list), reaches nothing it names, and the check is Papote's own: no other provider's key is sent, and a check starts at most once every 10 seconds per provider. Read at each request, as above.

Sizes come from the Risk sizes table, which Papote ships and the person may edit ([size.rs](file:crates/papote-core/src/permission_items/size.rs)).

A request to add an item once the plugin runs (a plugin's `grant.ask`, an agent's `papote__request_permission`) is sized by `size_of_grant_request`: the table's size, but never below large for any `program` (the large list cannot name every program that runs code) nor for a `network` or `secret` item the plugin's manifest does not declare ([permission_outcome.rs](file:crates/papote-core/src/permission_outcome.rs)). A level that adds small and medium items at once therefore cannot widen a plugin beyond what the person was shown when adding it. What the manifest lists, confirmed by the person when adding, is sized by the table as before.

## Where an item comes from

| Origin | How |
|---|---|
| Manifest | `permissions` lists items the plugin asks for (`program`, `files.*`, `network`, `embed`, `secret`, `capability`; `page` and `tool` cannot be requested). They are granted when the person adds the plugin ([request.rs](file:crates/papote-core/src/permission_items/request.rs)) |
| Person | **Always allow** on a `permission-refused` card, or a confirmed request |
| Approval level | `papote__request_permission` from an agent, or a plugin's `grant.ask` during an agent's tool call: the level decides, with no card or on a card. A large item needs the person's card at every level that asks at all; a level with no Ask row (*Never ask*) never asks, so the large item is added at once unless a Deny or the Blocked list refuses it (the locked row `plugin.grant:*` · large → Ask, [level.rs](file:crates/papote-core/src/permission_items/level.rs)) |

`GrantOrigin` records which of the three added an item (`requested`, `person`, `level`).

## Blocked

An item in Blocked is refused at once, with no card, whatever a level says. The most precise item that covers an act decides (a value beats a glob, the deepest folder wins); on a tie Blocked wins, so a value granted under a blocked glob stays granted ([list.rs](file:crates/papote-core/src/permission_items/list.rs)). An update's request is not offered again for what is Blocked.

The workspace's Always deny list (of the approval levels, not of one plugin) refuses the same way. An item of it that no longer parses, because the item grammar changed since it was saved, still denies: when its kind reads and takes a glob it is enforced as `<kind>:*`, so everything of that kind is refused until the person edits the list; when even its kind does not read, the list fails to read and the engine falls back to *Ask every* with no Always deny list. Its text is kept and written back in a save ([levels_deny.rs](file:crates/papote-store-sqlite/src/levels_deny.rs)).

## Dismissed items

What an update, a Reload or a start lists as new is `asked_beyond`: what the manifest asks that is not Blocked, not covered by a granted item (`files.write:${workspace}/.papote` covers `${workspace}/.papote/mockups`, a network glob each of its hosts; a program only by a glob, else by name), and not dismissed ([new_asks.rs](file:crates/papote-core/src/plugin/new_asks.rs)). `GrantItems.dismissed` holds the items the person was shown and said no to for now: left unticked at **Add** (an `account` item excepted) or on a new-permissions card, the card closed with **Not now** (`plugin.dismissNew`), or taken out of Granted on the plugin's page or by `plugin.revoke` ([gateway_add.rs](file:crates/papote-core/src/plugin/gateway_add.rs), [gateway_reload.rs](file:crates/papote-core/src/plugin/gateway_reload.rs), [gateway_new_asks.rs](file:crates/papote-core/src/plugin/gateway_new_asks.rs), [gateway_grant.rs](file:crates/papote-core/src/plugin/gateway_grant.rs)). A dismissed item is neither granted nor blocked: a run-time card may still ask for it, and **Grant again** adds it. Only that exact item is dismissed; a narrower or wider one is new. A grant saved before the list has it empty, so all of it is asked once more.

## When a change applies

- Network, program and secret items reach a running runner at once, as a `grant.update` notification ([live_grant.rs](file:crates/papote-core/src/plugin/live_grant.rs)).
- File items apply when the plugin next starts, because its folders are opened at start (`papote__restart_plugin`).
- **Allow once** lends a host, program or secret for the rest of one turn and is never stored.
- What a person grants, they grant to one plugin from one place, with the kind of code it had. Another copy that takes the id (another local folder, an install from another source or file, a copy found at a restart) finds the grant **held back**: the plugin is listed as added and failed with the reason, nothing of it runs, and it is given nothing more, until the person removes it from the workspace and adds it again ([held_back.rs](file:crates/papote-plugin-host/src/held_back.rs), [in_force.rs](file:crates/papote-core/src/plugin/in_force.rs)). A copy fits its grant when it is in the same folder; when it is read from a folder given at start (the dev loop), also under a grant given to a copy given at start or installed; when it is installed from the same source (same source id or signing key) or the same file. An installed copy whose record was rebuilt from the disk (`recovered`) fits any grant given to an installed copy; `unknown` fits nothing. A new source never takes the id of a removed source that an installed plugin or a grant still names ([sources_edit.rs](file:crates/papote-core/src/plugin/sources_edit.rs)).
- A different backend kind or a changed backend file is not a grant change. A different kind does not start (remove and add again). The grant pins the digest of the backend files (a wasm component; for a native backend, one digest over its program and argument files that are the plugin's own, none for a program found on the `PATH`: [start_pin.rs](file:crates/papote-plugin-host/src/start_pin.rs)). The add records the digest read then and is refused when it is not the one in the plan the person confirmed ([gateway_component.rs](file:crates/papote-core/src/plugin/gateway_component.rs)). Papote's own changes record it again, with no permission change: an installed update or Undo, **Reload**, a local folder read again (`papote__reload_plugin_source` included), and once at load a grant saved before this pinning (no `pinsUpdates`) whose version is not the plugin's (updated by an older Papote); every grant written since pins updates, so a version bumped in `plugin.json` with changed files is refused like any other change. None of these records a digest in a grant given to the plugin without a backend: a backend gained since (by a reload, an update, a folder read again, or a permission granted) does not start until the person removes the plugin and adds it again. At start, a plugin read from a local folder starts with changed files (logged), so dev-loop rebuilds work; an installed one whose files changed any other way, or whose manifest names no file to hash any more, does not start, and its error says to Reload it in Settings › Plugins or update it. A native grant made before native files were pinned pins nothing until its next update or Reload.

## An item missing at run time

The runner refuses the access. Outside an agent's tool call the person gets a notice in the bell and Activity only (no toast, sound or desktop notification), naming the plugin as its manifest does and saying how to grant the item, unless the manifest marks the item `optional`: Activity still lists it, and in a tool call it still raises its card ([refused_desk.rs](file:crates/papote-core/src/plugin/refused_desk.rs), [[Notifications and the bell]]). In a tool call it raises a `permission-refused` card. When the access comes from an agent's tool call, the runner first asks the core with `grant.ask` and waits ([requests_grant.rs](file:crates/papote-plugin-host/src/requests_grant.rs)):

1. The plugin's lists: Granted goes on, Blocked is refused (`blocked by the person`).
2. A timer, a view or a slot call cannot be asked: the answer is `unavailable` and the refusal stands.
3. Otherwise the agent's approval level decides; while the person answers, the call's timeout is paused.
