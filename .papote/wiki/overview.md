# Overview

Papote is a platform for working with LLMs that improves itself: a workspace works from its first plugin and is changed from its conversations, one small step at a time. It is not an app that Papote builds for you. Screens: [papote/generic#overview](../../.papote/design/papote/generic/overview.html), [papote/generic#home](../../.papote/design/papote/generic/home.html).

| Term | Meaning |
|---|---|
| **Workspace** | Its plugins plus what you added; the same app shell for all |
| **Plugin** | Lends tabs, panes, cards, agent tools and agents; works once added ([[Plugin anatomy]]) |
| **Customisation** | One small change asked for in a conversation, marked ✦ ([[Customisation]]) |
| **Assistant** | The main agent of a conversation |
| **Backbone** | What Papote provides identically everywhere |

```mermaid
flowchart LR
  W[Workspace] --> P[Plugins]
  W --> C["Customisations ✦"]
  P & C -->|declare what they lend| S[Slots of the app shell]
  B["Backbone: shell, conversations, agents, providers, notifications, slots, customisation record"] --> S
```

A plugin never draws its own window: Papote places what it declares in a slot.

## How it is made

A Rust backend (`crates/`: server, core, store, providers, plugin host and runner, Tauri app) and a SolidJS shell (`shell/`), bundled as a desktop app for Windows ([[Deployment]]). Plugins live in `plugins/`, each with a WebAssembly or native backend and views run in Web Workers ([[Plugin runtime]]).

## Example workspaces (used by the mockups)

- **Dev**: an AI IDE (Files, Git, Wiki, Mockups, Security, Rust, TypeScript…)
- **Marketing**: Calendar, Tables, Social, Analytics, Wiki
- **Diet plan**: Tables, Calendar, Notes, from a starter

## Read next

- [[Glossary]] for the terms; [[Design principles]].
- The backbone: [[App shell and workspace]], [[Conversations and agents]], [[Providers]], [[Customisation]], [[Backend design]], [[Agent protocol]], [[URL format]].
- Plugins: [[Plugin anatomy]], [[Plugin manifest]], [[Plugin runtime]], [[Plugin SDK]].
- Security: [[Threat model]], [[Plugin sandbox]], [[Secrets]].
- Planning: [[MVP scope]], [[Roadmap]]; the GitHub workflows: [[CI pipeline]].
