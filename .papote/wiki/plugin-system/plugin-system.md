# Plugin system

A plugin is a folder with a `plugin.json` that adds to Papote what the core does not have: a tab, a tool, a card, a command, an agent. It never draws its own window: the manifest names the slots it fills and the shell places each view there. This page is for a developer new to plugins; it says what one is and which page to read next.

**Checked against the code on 2026-12-18.**

## A plugin in two halves

- **Front.** Views, built JavaScript modules named in the manifest. A view runs in a Web Worker and draws with the shell's component library, or, in a power plugin, runs in Papote's window as a page view ([[UI guidelines › Component library]]).
- **Back.** An optional process that answers the agent's tools and the views' calls: a WebAssembly component in a sandboxed runner, or, in a power plugin, a native program. It speaks JSON-RPC on stdio, as an MCP server does.

A view never reaches its backend directly: the call goes through the client and the core ([[Backend › Calls between the parts]]).

## Pages

| Page | What it covers |
|---|---|
| [[Plugin system › Anatomy]] | The folder, the backend kinds (wasm, native) and the power flag, with the Git plugin as the example |
| [[Plugin system › Manifest]] | The `plugin.json` keys that matter, grouped, and what the strict reader refuses |
| [[Plugin system › Runtime]] | Found, added, started, idle stop, failure; the stdio protocol; Reload and updates |
| [[Plugin system › Core slots]] | The twelve `shell.*` and `conversation.*` slots, what each takes and who handles it |
| [[Plugin system › SDK]] | The TypeScript view toolkit, the Rust crates for backends, and how a plugin is built and checked |
| [[Plugin system › Remote rendering]] | How a view in a worker sends a component tree the shell draws; `init`, the watchdog and limits, page views, a failed view |
| [[Plugin system › File selector]] | `ui-path-field`, `ui-file-dialog` and the path setting: a picker limited to the plugin's granted folders |
| [[Plugin system › Writing a plugin with an agent]] | Which agent writes a plugin, the guide it reads, the add, reload and request loop, and what only the person can do |
| [[Plugin system › By example]] | Dashboard and Claude read end to end: manifest, slots, backend handlers, grants and how a call travels |

## Related pages

| Page | What it covers |
|---|---|
| [[Plugin isolation]] | What keeps a plugin apart from the machine, Papote and other plugins |
| [[Plugin grants]] | What a plugin was allowed, and how an item is added or blocked |
| [[Secrets]] | How a secret reaches the plugin that declared it, and no one else |
| [[Calls between agents and plugins]] | The four ways one party calls another |
| [[UI guidelines › Slots]] | How a component offers a slot: naming, kinds, empty slots |
| [[UI guidelines › Component library]] | The components views draw with |
| [[Backend › Calls between the parts]] | How a call crosses client, core and plugin |
| [[Glossary]] | The terms, one line each |

The shipped guide for writing a plugin, with a whole working example, is [plugin_authoring.md](file:crates/papote-core/src/plugin_authoring.md).
