# JSON editor (example power plugin)

The worked example of the plugin-authoring guide that agents read with `papote__guide { plugin: "papote" }` (its text: `crates/papote-core/src/plugin_authoring.md`). It is what an agent in a person's workspace writes in `.papote/plugin/` when asked for "a page that edits a JSON file of the workspace, and a summary on the Dashboard".

- `plugin.json`: a power plugin (`"power": true`) with a native backend run by `node`, one tab and one panel lent to the Dashboard (`dashboard.panel`), both `"runtime": "page"`.
- `backend.mjs`: JSON-RPC over stdio, no dependency. Handlers `load`, `save` (refused when the file changed since it was loaded) and `summary`; the agent tool `summary`. It finds the workspace folder in `initialize`'s `_meta["papote/workspace"].folder` and edits `data/items.json` there: a JSON array of flat objects.
- `views/editor.js`: the tab, a form with one row per item and one input per field.
- `views/summary.js`: the panel: the count of items, and of those whose `done` is true.

No build step: every file runs as written. Node must be on the person's `PATH`.

Papote does not load this folder by itself: `plugins/examples/` is one level below the folder the development build reads. To try it, copy the folder into a workspace's `.papote/plugin/` (keeping that plugin's own `id` and `name`), or add `plugins/examples/json-editor` as a local folder source in Settings › Marketplace.

Test: `cargo test -p papote-plugin-host --test integration example_plugins::` reads the manifest with Papote's reader, checks each view exists, and runs the backend through the plugin host against a temporary workspace folder.
