# Plugin system › Writing a plugin with an agent

When a person asks for something no shared plugin does (a tab, a panel, a command, a tool), an agent builds it into the workspace's own plugin and the person approves each step on a card. This page is for a developer who wants to know who writes the plugin, what it is told and where the person decides. Part of [[Plugin system]].

**Checked against the code on 2026-12-18.**

## Who writes it

| Agent | Where it comes from | Role |
|---|---|---|
| Assistant (`assistant`) | Built in ([assistant.md](file:crates/papote-core/src/agents/assistant.md)); its file lists no `tools`, so it is offered every core tool of a workspace | Writes the workspace's plugin itself, with the Files plugin added |
| `papote.teacher` | Built in ([teacher.md](file:crates/papote-core/src/agents/teacher.md)) | Lists `papote.add_plugin_source` and `papote.reload_plugin_source`; edits the agent files of a plugin developed in the workspace |
| `plugin-writer` | The agent file of Papote's own repository ([plugin-writer.md](file:.papote/agents/plugin-writer.md)), not shipped | Writes the bundled plugins under `plugins/` |

A new workspace gets a power plugin at once: the Assistant on Home creates the workspace, then makes `.papote/plugin/` as [new_workspace.md](file:crates/papote-core/src/new_workspace.md) says, with a `<slug>-power` id and a native Node backend from the start, because the grant records the backend kind ([[Plugin system › Anatomy]]).

## What it is told

- An agent of a workspace offered both `files.write` and `papote.guide` is told in its Permissions section ([permissions.md](file:crates/papote-core/src/permissions.md)) to read the guide before writing or changing a plugin.
- `papote.guide` with plugin `papote` answers [plugin_authoring.md](file:crates/papote-core/src/plugin_authoring.md) from the core, with no plugin behind it: the workflow, the strict manifest, views, the native backend, slots and a whole example. A plugin's own `guide` file is read with its id.

## The loop

| Step | Tool | Who decides |
|---|---|---|
| Write `plugin.json`, the backend and the views in `.papote/plugin/` | Files plugin | Nobody; the folder is the workspace's |
| First time: add the folder as a local Marketplace source | `papote.add_plugin_source` (`path` defaults to `.papote/plugin`) | The person, on a card in every approval mode; the card is built from the folder and its `plugin.json`. A manifest that does not read refuses the call |
| First time: add the plugin | `papote.propose_plugin` with the id the source gave | The person, on the add card, marked **Power plugin** |
| After each change | `papote.reload_plugin_source` | No card. It reads `plugin.json` again, stops a running backend and starts it from a fresh copy. A refused manifest leaves the plugin as it was. The agent's next step lists the new tools, on an outside agent (Claude Code, Codex, Gemini) too |
| A new permission item the manifest now asks for | `papote.request_permission`, one call per item the reload listed | The approval level: added at once, or a card. A file item applies after `papote.restart_plugin` ([[Plugin grants]]) |
| Check | One of the plugin's own tools, or the person opens the tab | The first call of a plugin's tool in a workspace asks the person once |

The reload grants nothing: until an item is granted the plugin runs without it. The grant was given to the plugin in this folder, with the backend it had: a backend gained since, or a copy of the same id from another folder, never runs under it and is listed as failed with the reason until the person removes the plugin and it is added again ([[Plugin grants#When a change applies]]). The reload and add tools take a local folder of the workspace only, never a URL or a repository.

## What only the person can do

- Turn `power` on, add a backend to a plugin added without one, or change the backend's kind; the person then removes the plugin in Settings and the agent proposes it again.
- Add a source that is a URL or a repository (Settings › Marketplace).
- Answer the cards above. A page view (`"runtime": "page"`) changes Papote's own interface and applies on reload, so an agent writes one only when asked and says what changed ([[Plugin system › Remote rendering]]).

A worked plugin written this way is in [[Plugin system › By example]].
