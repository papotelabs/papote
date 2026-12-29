# Plugin calls an agent

A plugin cannot run, message or call an agent on its own. It has two asks and a few supporting things, all answered by the core ([plugin_asks.rs](file:crates/papote-core/src/plugin/plugin_asks.rs), [requests_conversation.rs](file:crates/papote-plugin-host/src/requests_conversation.rs)). A **view** has one more: `conversation.start`, which runs conversations only after the person presses Start on a card the shell draws ([plugin_start.rs](file:crates/papote-core/src/plugin/plugin_start.rs)). Part of [[Calls between agents and plugins]].

**Checked against the code on 2026-12-21.**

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

`conversation.start` from a view, in two steps so the go-ahead binds to what the card showed:

```mermaid
sequenceDiagram
    actor P as Person
    participant V as Plugin view
    participant S as Shell
    participant C as Core
    participant A as Agent
    V->>S: startConversations list
    S->>C: conversation.startPrepare list
    C->>C: each entry checked as propose, the whole list refused if one is invalid
    C-->>S: token, checked list
    S->>P: modal card signed with the plugin name, built from that answer
    alt Start
        P->>S: Start
        S->>C: conversation.start token
        C->>C: token taken once, rate limit checked for the whole list
        C->>A: each conversation runs at once
        C-->>S: started ids and titles, logged in Activity
        S-->>V: started
    else Cancel, Escape or close
        P->>S: Cancel
        S->>C: conversation.startCancel token
        S-->>V: CallError declined
    end
```

| What | Effect | Checks |
|---|---|---|
| `conversation.propose { agent, task, title?, workingFolder? }` | A new conversation of its own workspace, the task **unsent** in the composer; nothing runs until the person presses Send. The conversation records the plugin that proposed it | The agent must exist in the workspace; the plugin must be added there; the folder must be inside the workspace folder; task at most 20,000 characters, title 120; 10 a minute per plugin and workspace; each one is logged in Activity |
| `conversation.start`, a **view** only: the view calls `startConversations([{ agent, task, title? }])` of `@papote/plugin`; the shell sends `conversation.startPrepare { workspace, plugin, conversations }`, then `conversation.start { workspace, plugin, token }` or `conversation.startCancel` | On Start, each conversation of the list runs at once, as `papote.call_agent` in mode `start` makes one: its own working folder when the Git slot is there, the agent's default approval level (else the workspace's default), the task sent as its first message, the conversation marked as proposed by the plugin. Answer `{ started: [{ id, title }] }`. A backend gets no such method: the plugin host answers none | 1 to 10 entries, each checked as `conversation.propose` (agent exists, task at most 20,000 characters, title 120), no `workingFolder`; the whole list is refused when one entry is invalid, naming its index. The card is drawn by the shell from the server's prepare answer, never from what the view sent, and is signed with the plugin's name. The token (`st_` and 128 random bits) is bound to the workspace, the plugin and that list, is single use (taken whatever follows) and expires after 10 minutes; at most 4 lists wait per plugin and workspace, 64 in all; it is kept in memory, so a restart makes Start refused. Each conversation counts against the 10 a minute of `propose`, shared with it, checked for the whole list before the first starts; each one started, and each refusal, is logged in Activity, never with the token. Cancel, Escape or the close button drops the token and the view gets a `CallError` with code `declined` (`isDeclined(error)`); one card waits per view |
| `notify { title, body?, action? }` | A bell entry, signed with the plugin's name | The button is a link to the plugin's own workspace, never a command, an app action or an outside address; rate-limited |
| `conversation.tags.set`, `conversation.find` | Tags in the plugin's own namespace (`<plugin id>:<tag>`) on the conversation whose tool call it is serving; a search by that tag | The host names the conversation from its table of calls in flight, never from the params; 12 tags at most |
| Lent agents | A plugin ships agent files; they are listed for the person and for agents to call | Bounded tools as in [[Agent calls an agent]]; the plugin does not start them |

`propose`, `notify` and the tags come from a view and from a backend; `conversation.start` from a view only. When the list is refused, the view gets `-32602` for bad params or an agent the workspace lacks, `-32001` for any other refusal (token unknown, expired, used or another plugin's; rate limited). If the store fails partway through Start, the conversations already started keep running and the error's `data.started` lists them. Prepare counts nothing against the rate limit; a rate-limited Start still uses the token up, so the person must confirm a new list. A plugin has no `papote.call_agent`, cannot pick an approval level, cannot answer a card, and cannot read or write a conversation's messages.
