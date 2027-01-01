# Agent calls

An agent can hand a task to another agent of the same workspace, after finding the right one. This is how the Assistant sends each task to the agent whose field it is. Part of [[Features]].

## At a glance

The calling agent picks one of three ways to hand over the task.

```mermaid
flowchart TD
    A["An agent has a task for another agent"] --> B{"Which way?"}
    B -->|Nested| C["The called agent works inside the conversation"]
    C --> D["Its last message returns to the caller, which goes on"]
    B -->|Handoff| E["The called agent becomes the conversation's agent"]
    E --> F["It goes on with the task in the same turn"]
    B -->|New| G["A new conversation holds the task unsent"]
    G --> H["The person reads it and sends it"]
```

## What the person sees

| Mode | What happens |
|---|---|
| Nested | The called agent runs inside the conversation as a sub-task that sees only the task text; the caller waits and gets its last message as the result |
| Handoff | The called agent becomes the conversation's agent and goes on with the task, in the same turn, seeing everything so far |
| New | A new conversation with the called agent holds the task unsent, for the person to read and send; nothing runs |

- A new conversation can work in the caller's working folder, sharing it and never ending it ([[Workspaces and working folders]]).
- The person reviews a prepared conversation in a panel before the task is sent. Its Tools list shows the tools it will have once sent: its own agent's, not the caller's (decided 2027-01-01). Only the person's own send gives them; a task an agent or an automated run sends first keeps the caller's bound for good ([[Agent calls an agent]]).

## What to expect

- A task is at most 20,000 characters; calls nest at most 3 deep, and a called agent cannot hand off.
- The called agent may use its own model and effort, never its own approval level: a nested run and a handoff keep the caller's; a new conversation gets the level of the conversation it prepares ([[Approval levels]]).
- Nested and handoff calls ask the person on a card on Ask every and Ask for shells; Only most important and **Never ask** do not ask ([call_agent.rs](file:crates/papote-core/src/call_agent.rs)). A new conversation runs nothing, so it asks nothing.

Related: [[Agents]], [[Prepared conversations]].
