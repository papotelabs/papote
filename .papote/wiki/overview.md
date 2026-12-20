# Overview

Papote is an AI workspace you build by chatting: you ask an agent for the tool you need, and use it in the same window. Instead of adding AI to your tools, it adds tools to the AI. This page is for a developer or agent new to the project; it names the parts and says which page to read next.

**Checked against the code on 2026-12-18.**

## What it is

Papote is a desktop app for Windows (other platforms are untested), before 1.0. It is provider agnostic: each workspace, agent and conversation picks its provider, model and effort (Anthropic's API and Claude Code today). It is released publicly (0.1.12 to 0.1.16 so far), built for one use case: an AI IDE on a repository. Without a provider the app starts on a demo provider that only echoes ([README.md](file:README.md)).

A workspace works from its first plugin and is changed from its conversations, one small step at a time. A plugin never draws its own window: it declares what it lends, and the shell places that in a slot.

## The parts

Across all parts: a **plugin (microkernel) architecture**, where the core stays small and what the person uses comes from removable plugins; the core as **mediator**, through which every call between the client, plugins and agents passes; and **capability-based security**, where each plugin and agent may do only what its grant and approval level allow.

| Part | What it is | Main patterns | Where |
|---|---|---|---|
| Client | The SolidJS shell: header, tabs, panes, the conversations panel, status bar. Runs in the Tauri desktop app, or in a browser in development | Fine-grained reactivity (signals, stores patched in place); server state mirrored by subscription (snapshot, then patches); extension points (slots) | `shell/`, [main.rs](file:crates/papote-app/src/main.rs) |
| Core backend | `papote-server`, one Rust process: the rules, the agent loop, the stores and the plugin host. The client talks to it over one WebSocket | Ports and adapters (a core with no IO, adapters around it); JSON-RPC over one WebSocket; publish/subscribe topics; one async task per request | `crates/papote-server/`, `crates/papote-core/` |
| Plugin front | A plugin's views and cards, in TypeScript. The manifest places each in a slot (a tab, a pane, a status item, a card); each view runs in its own Web Worker in the client, draws only with the toolkit's components, and reaches its backend through `call(handler, args)` ([view/index.ts](file:packages/plugin/src/view/index.ts)) | Sandboxed worker with message passing; remote rendering (the view sends a tree of toolkit components, the shell draws it, [RemoteView.tsx](file:shell/src/ui/plugins/RemoteView.tsx)); declarative contributions in the manifest | `plugins/*/views/`, `packages/plugin/` |
| Plugin back | A plugin's own code: a WebAssembly component run by `papote-plugin-runner`, or a native process. It answers its views' calls and serves the agent tools the plugin lends; it reaches files, network, programs and secrets only through its runner and the core | Each plugin is an MCP server: JSON-RPC on stdio, `tools/list` and `tools/call` ([lib.rs](file:crates/papote-plugin-host/src/lib.rs)); WebAssembly component model with a WIT interface ([plugin.wit](file:crates/papote-plugin-runner/wit/plugin.wit)); process per plugin, started on demand and stopped when idle | `plugins/*/backend/`, `crates/papote-plugin-runner/` |
| Agents | A model with Papote's tools, defined by a Markdown agent file. The Assistant is the main agent of a conversation; plugins and workspaces lend others | Tool-calling loop (the model asks for tools, the core runs them and answers); declarative agents (Markdown with YAML front matter); delegation to other agents (nested, handoff, new) | `crates/papote-core/src/agents/` |
| Workspaces | The plugins a person added, plus their settings, conversations and grants, all sharing one shell | Composition per workspace (each adds its own plugins); policy as data (approval-level rules, first match wins; grants stored per workspace) | [conversation.rs](file:crates/papote-core/src/conversation.rs) |

The built-in plugins are Files, Git, Wiki, Claude, Diagrams, Mockups, Screenshot, Dashboard, Security, Monitor, Rust, TypeScript and Terminal, and the experimental Browser and Docker and provider plugins (Anthropic API, Codex, Gemini, Mammouth, Mistral, Ollama, OpenAI); Runner and the external MCP servers are built too. They are ordinary plugins and can be removed.

```mermaid
flowchart LR
  subgraph C[Client: shell in the Tauri app]
    V1[Plugin A front: views in Web Workers]
    V2[Plugin B front]
  end
  C <-->|one WebSocket, JSON-RPC| S[Core backend: papote-server]
  S --> R1[Runner A: plugin A back]
  S --> R2[Runner B: plugin B back]
  S --> P[Providers]
  S --> D[(SQLite, secret store)]
```

A plugin's front never talks to its back directly: a view's call goes through the client and the core to the plugin's runner ([[Backend › Calls between the parts]]).

## Architecture as a whole

Taken together, Papote is a **microkernel built as a hexagon, run like a small operating system**:

- **Microkernel.** The core keeps only what everything needs (conversations, agents, policy, stores, routing); features live in plugins that can be added and removed per workspace.
- **Hexagonal kernel.** Inside, `papote-core` is pure rules behind ports; adapters (SQLite, providers, the plugin host, the WebSocket server) plug into them ([[Backend › Crates and responsibilities]]).
- **OS-like mediation.** Like a kernel with its processes, the core is the only path between parties: plugins run as separate processes; a WebAssembly one is sandboxed and reaches files, network, programs and secrets only through its runner and the core, much as a process makes system calls (a native one is not sandboxed). Plugins hold capabilities (grants) instead of ambient rights ([[Plugin isolation]], [[Plugin grants]]).
- **Message passing everywhere.** Every boundary passes messages: JSON-RPC from client to core over a WebSocket and from core to plugin over stdio (MCP), and messages between the client and each view's worker. No part shares memory with another.
- **Server-authoritative client.** Workspaces, conversations and settings live in the core; the client mirrors them from its topics and keeps only screen state, and draws plugin views from the trees they send.
- **Agents as policy-bound actors.** An agent acts only through tools: each call is judged by its approval level, and what a plugin tool then reaches is bounded by that plugin's grants ([[Calls between agents and plugins]]).

The nearest known shapes are an IDE with an extension host and language servers (plugins out of process, speaking a protocol) and a capability-secured OS kernel (one mediator, isolated processes, explicit rights).

## Where to start

| To understand | Read |
|---|---|
| What Papote does for the person, feature by feature | [[Features]] |
| The shell's rules: text, slots, width, component library, styling, menus | [[UI component guidelines]] |
| The native window and how it starts the server | [[Desktop app (Tauri)]] |
| The twelve ideas to know before touching the backend | [[Backend overview]] |
| The backend's crates, transport, topics, storage, turns | [[Backend design]] |
| What a plugin is made of, its manifest, runtime and core slots | [[Plugin system]] |
| What keeps a plugin apart from the machine | [[Plugin isolation]] |
| What a plugin was allowed, and how an item is added or blocked | [[Plugin grants]] |
| How secret values are kept and who may read them | [[Secrets]] |
| How agents and plugins call each other | [[Calls between agents and plugins]] |
| What is still to do, in priority order | [[Roadmap]] |
| A word you do not know | [[Glossary]] |
