# Agent calls an agent

`papote.call_agent { agent, task, mode }` hands a task to another agent of the same workspace (found with `papote.list_agents`). The task is at most 20,000 characters ([call_agent.rs](file:crates/papote-core/src/call_agent.rs)). Part of [[Calls between agents and plugins]].

**Checked against the code on 2026-12-28.**

```mermaid
sequenceDiagram
    actor P as Person
    participant S as Shell
    participant C as Core
    participant A as Agent
    participant B as Called agent
    A->>C: papote.call_agent agent, task, mode
    C->>C: agent exists, not a handoff by a called agent, depth under 3
    alt refused by a check or by the level
        C-->>A: error result
    else mode new
        C->>S: card with Open conversation button
        C-->>A: new conversation prepared, task unsent
        P->>S: opens it and presses Send
    else mode nested or handoff, level says Ask
        C->>S: gate card with the task quoted
        P->>S: Allow or Deny
        S->>C: answer
    end
    C->>B: nested: a turn of its own. handoff: same turn
    B-->>C: last message, Outcome completed or stopped
    C-->>A: nested result. after a handoff the caller stops
```

| Mode | What runs | What the called agent sees |
|---|---|---|
| `nested` | Inside this conversation, in a turn of its own; the caller waits and gets the last message after `Outcome: completed` or `Outcome: stopped` | Only the task |
| `handoff` | The conversation's agent becomes the called one, in the same turn; the caller stops | Everything so far |
| `new` | A new conversation holding the task unsent; nothing runs. `workingFolder: "caller"` shares the caller's folder and cannot end it | Nothing until the person sends |

Checked, in [engine/call_agent.rs](file:crates/papote-core/src/engine/call_agent.rs):

- **The agent exists** in this workspace (or is the Assistant); the call needs a workspace.
- **The approval level** judges `nested` and `handoff` as `agent.call:nested:<agent>` or `agent.call:handoff:<agent>`: Deny refuses, Ask shows the gate's card with the task quoted, Allow runs ([tool_gate.rs](file:crates/papote-core/src/tool_gate.rs)). `new` is not judged: it only prepares an unsent conversation and shows a card with an *Open conversation* button.
- **The called agent keeps the caller's approval level**, in every mode: it can bring its own model and effort, never a stricter or more lenient level, whatever its file says.
- **Its tools are bounded by the caller's** (`agent.caller = run.tool_filter()`), so a call never widens what the caller can do; `papote.request_tool` applies the same bound ([request_tool.rs](file:crates/papote-core/src/request_tool.rs)).
- **The bound outlives the turn** for a conversation that `new` or `start` made, or that a handoff moved to another agent: the conversation's `tool_bound` records the agent that did it and the tools it could be offered then, as layers that all must let a tool through: its own file's lists, those of the whole chain bounding it (its nested callers, the agents it was handed over from) and the bound of its own conversation, with that conversation's changes ([tool_bound.rs](file:crates/papote-core/src/tool_bound.rs), [call_new.rs](file:crates/papote-core/src/engine/call_new.rs)). The lists are kept as recorded and never read again from the agent files, so an edited or deleted file neither widens nor empties the bound; a bound saved before the lists were recorded reads the agent's file at each turn ([agents_bound.rs](file:crates/papote-core/src/engine/agents_bound.rs)).
- **A called agent cannot hand off**, and an agent cannot hand off to itself.
- **Depth**: calls nest at most 3 deep (`MAX_DEPTH`).
- **Stop** ends the nested run with its callers; its cost counts in the caller's turn, so the caller's cap covers it; a card inside a nested run makes the callers wait.
- **A reused call id** naming another agent or mode is refused.

An agent a plugin lends (`agents` in its manifest, named `<plugin id>.<name>`) is bounded further: its tools are its plugin's own (`<plugin>.*`) plus the ones its file names, and a name with `*` in its plugin part or a `papote.*` glob is dropped, so a lent agent cannot reach every tool by omitting its list ([lent_allowlist](file:crates/papote-core/src/agent_file/mod.rs)). It is called like any other agent and gets no extra level.
