# Plugin permissions

A plugin reaches only what its **Granted** list holds in the workspace it was added to; what its **Blocked** list covers is refused at once. The person edits both lists, and an agent can ask for an item, which the conversation's approval level then judges. Part of [[Features]].

## At a glance

This is what happens when a plugin needs something it was not granted.

```mermaid
flowchart TD
    A["A plugin lacks an item"] --> B["The agent asks for it"]
    B --> C{"Is the item Blocked?"}
    C -->|Yes| R["Refused at once"]
    C -->|No| D{"What does the approval level say?"}
    D -->|Allow| E["The item is added"]
    D -->|Ask| F["A card asks the person"]
    D -->|Deny| R
    F -->|Allowed| E
    F -->|Declined| R
    E --> G["Network, program and secret items apply at once; file items after the plugin restarts"]
    R --> H["The agent sends the person to Settings"]
```

## What the person can do

- Each item names a kind of reach (programs, reading or writing files, a network address, a page, a secret and so on) and has a size: small, medium or large.
- The items a plugin's manifest asks for are granted when the person adds the plugin, except those left unticked. When the manifest later asks for more (an update, a **Reload**, or a `plugin.json` changed while Papote was closed, found when a window connects), nothing more is granted until the person confirms it in the new-permissions dialog; **Not now** is remembered, and that item is not asked again ([[Plugin grants#Dismissed items]]). The plugin's settings page under Settings › Plugins shows its Granted and Blocked items for the person to change. A change reaches a running plugin at once for network, program and secret items; a file item applies when the plugin restarts.
- When an agent finds a plugin lacks an item, it asks for it. Depending on the conversation's level ([[Approval levels]]) the item is added at once, a card asks the person, or the request is refused. A large item always asks, at every level.
- An agent that lacks a tool, not a permission, can ask for it too: it is added to this conversation only, from its next step.

## What to expect

- If the level refuses or the item is blocked, the agent sends the person to Settings.
- A secret is readable only by the plugin that declared it ([[Secrets]]).
- A refused attempt shows in [[Activity]].
