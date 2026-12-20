# Plugin calls an agent

A plugin cannot run, message or call an agent. It has two asks and a few supporting things, all answered by the core ([plugin_asks.rs](file:crates/papote-core/src/plugin/plugin_asks.rs), [requests_conversation.rs](file:crates/papote-plugin-host/src/requests_conversation.rs)). Part of [[Calls between agents and plugins]].

**Checked against the code on 2026-12-18.**

```mermaid
sequenceDiagram
    actor P as Person
    participant S as Shell
    participant C as Core
    participant G as Plugin backend
    participant A as Agent
    G->>C: conversation.propose agent, task
    C->>C: agent exists, folder inside workspace, size and rate limits
    alt refused
        C-->>G: error text, nothing is created
    else accepted
        C->>S: new conversation, task unsent in the composer
        C-->>G: conversation id, logged in Activity
    end
    G->>C: notify title, body, action
    C->>S: bell entry signed with the plugin name
    P->>S: opens the conversation and presses Send
    S->>C: send message
    C->>A: the turn runs
```

| What | Effect | Checks |
|---|---|---|
| `conversation.propose { agent, task, title?, workingFolder? }` | A new conversation of its own workspace, the task **unsent** in the composer; nothing runs until the person presses Send. The conversation records the plugin that proposed it | The agent must exist in the workspace; the plugin must be added there; the folder must be inside the workspace folder; task at most 20,000 characters, title 120; 10 a minute per plugin and workspace; each one is logged in Activity |
| `notify { title, body?, action? }` | A bell entry, signed with the plugin's name | The button is a link to the plugin's own workspace, never a command, an app action or an outside address; rate-limited |
| `conversation.tags.set`, `conversation.find` | Tags in the plugin's own namespace (`<plugin id>:<tag>`) on the conversation whose tool call it is serving; a search by that tag | The host names the conversation from its table of calls in flight, never from the params; 12 tags at most |
| Lent agents | A plugin ships agent files; they are listed for the person and for agents to call | Bounded tools as in [[Agent calls an agent]]; the plugin does not start them |

The same asks come from a view and from a backend. A plugin has no `papote.call_agent`, cannot pick an approval level, cannot answer a card, and cannot read or write a conversation's messages.
