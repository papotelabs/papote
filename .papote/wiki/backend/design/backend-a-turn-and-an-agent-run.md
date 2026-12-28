# Backend › A turn and an agent run

A turn is one run of the agent for a person's message; `RunId` and `Turn` name the same thing. Part of [[Backend design]].

## A turn

`conversation.send` saves the message and returns `{ turn }`; progress arrives as patches on `conversation/<id>`. The engine sets the conversation `working`, resolves the model, streams the answer, runs tool calls (a plugin tool goes through the plugin host and may return a card), then ends the turn: `your-turn`, or `needs-you` while a card waits.

```mermaid
sequenceDiagram
    actor P as Person
    participant UI as Client
    participant E as Engine
    participant PR as Provider
    participant PH as Plugin host
    P->>UI: writes a prompt
    UI->>E: conversation.send
    E->>PR: request, model resolved
    PR-->>E: answer, streamed
    E-->>UI: patches as it arrives
    opt tool use
        E->>PH: call a plugin tool
        PH-->>E: result, maybe a card
        E-->>UI: card record
    end
    E-->>UI: turn over, cost
```

A turn runs in its own task and goes on if the connection that started it closes. Engine code is in [engine/](file:crates/papote-core/src/engine/mod.rs).

## Agent run

For a provider with a model API the run has four layers. The **Engine** (entry, exit, the tool-call loop) lives in `papote-core` and is not a trait. Three traits in [provider.rs](file:crates/papote-core/src/provider.rs) are implemented per provider:

| Layer | What it does |
|---|---|
| `Presentation` | Builds the provider's request from the history |
| `Network` | Auth, streaming, retries |
| `Parser` | Turns the stream into normalized events: text, tool calls, usage, errors |

`Parser` has `feed`, `finish` and `salvage`, which says what an answer already holds when it fails before its end; `LayeredStream` queues that before the error, so a failed stream still reports the usage it had read, once, and it counts toward the caps. The **LLM history is stored by the core**, not by a layer, so a conversation can change provider midway. The traits are defined in `papote-core`; implementations that do IO live in adapter crates (see [[Backend › Crates and responsibilities]]). An outside agent such as Claude Code runs its own loop and has no layers: the engine hands it the turn and keeps the history, tools, cards and caps. Such a CLI (Claude Code, Codex, Gemini CLI) starts each segment on a process slot of its conversation ([slots.rs](file:crates/papote-provider-cli-common/src/slots.rs)): with the workspace setting `claudeMaxProcesses` at 0, the default, there is no limit; at 1 to 16, a start past it waits, and the conversation, still `working`, carries `waitingForPlaceSince` until it gets one ([[Backend › Topics and notifications#Topics]]). A nested run shares its caller's slot; the limit is read at each start, and a start already waiting keeps the one it read.

## Stopping a turn

`conversation.stop` ([stop.rs](file:crates/papote-core/src/engine/stop.rs)) ends the turn, whatever it is doing:

1. The provider request in flight is dropped.
2. The streaming assistant message becomes `stopped` and its partial text is dropped.
3. A tool call without a result gets one: `stopped by the person` ([history.rs](file:crates/papote-core/src/history.rs)).
4. The turn's pending cards expire.
5. The turn becomes `stopped` and the conversation `your-turn`.

All of it is saved in one transaction, then published; the patches precede the response. With nothing running it answers `{ stopped: null }`. Nested agent runs end first. Stop reaches a running plugin tool call: the engine drops its future, which cancels the call, and the host sends the plugin MCP's `notifications/cancelled`. That is best effort; the plugin process is not killed.
