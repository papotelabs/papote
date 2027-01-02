# Conversations

A conversation is where the person talks to an agent and where the work of a workspace is asked for and followed. It lives in a panel beside the tabs, so the person uses and changes the workspace from the same place. Part of [[Features]].

## At a glance

A conversation is always in one of five states, and these are the moves between them.

```mermaid
stateDiagram-v2
    [*] --> YourTurn
    state "Your turn" as YourTurn
    state "Working" as Working
    state "Needs you" as NeedsYou
    state "Done" as Done
    state "Ended" as Ended
    YourTurn --> Working: "Send a message"
    Working --> NeedsYou: "A card waits for an answer"
    NeedsYou --> Working: "Answer the card"
    Working --> YourTurn: "The turn ends or Stop"
    YourTurn --> Done: "Mark done"
    Done --> Working: "Send a message"
    YourTurn --> Ended: "End conversation"
    Done --> Ended: "End conversation"
    Working --> Ended: "The agent closes it as its turn ends"
    Ended --> YourTurn: "Reopen"
```

## What the person can do

- A conversation belongs to one workspace, or to none when it was started from Home ([[Workspaces and working folders]]). It has a title, up to 12 tags, an agent, provider, model and effort ([[Providers and models]]), an approval level ([[Approval levels]]) and a running cost.
- The panel lists the workspace's conversations; the full Conversations page lists all of them, those outside any workspace first.
- Each conversation shows its state, readable without colour: your turn (the person may write), working (a turn runs), needs you (a card waits), done and ended.
- **Waiting for a place** (built 2026-12-28): when the workspace limits the agent processes running at once (Settings › Workspace › Limits, **Processes at once**, 0 to 16; 0, the default, is no limit), a Claude Code, Codex or Gemini CLI turn past the limit waits for a slot; each of the three is counted apart. Its state stays working, but in place of "is thinking" the conversation says "Waiting for a free place · <time>", why, and a link to the setting ([TurnLines.tsx](file:shell/src/ui/dock/TurnLines.tsx)); the conversation list and the Agents button show "◌ Waiting for a place", its mark still ([format.ts](file:shell/src/state/format.ts)). A compaction that waits for a slot marks the conversation the same way, but the shell shows the wait only while the conversation is working.
- From the conversation's menu the person can **Mark done**, **End conversation** and **Reopen**, **Rename**, **Edit tags**, **Tools…** (the tools it has and lacks, with Add and Remove; its detail counts the ones changed in this conversation; not on an automated run; [[PAME selectors redesign#This conversation]]), **Move to a workspace** (only from no workspace into one), **Compact**, **Learn from this conversation**, **Export conversation** and **Delete**.
- A message sent while a turn runs or waits on a card is queued: the model reads it at its next step, and the person may take it back until then. **Stop** ends the turn at once.

## What to expect

- The person can set done, ended and reopen only when no turn runs or waits on a card; otherwise the change is refused.
- A message to a done conversation resumes it; one to an ended conversation is refused until it is reopened.
- A rename is one line of 1 to 60 characters. When the person gave no title, one is made from the first message.
- Delete hides the conversation and can be undone for 10 seconds by default; after that it is gone for good.

## Who wrote each reply

**Built 2026-12-30.** Each assistant message records the agent whose step wrote it: `Message.agent`, its internal name (`reviewer`, `mockups.designer`), set once when the message is made and kept by an update or a resume ([message.rs](file:crates/papote-core/src/message.rs)). It is the agent of the run that makes the message: Papote's loop, an outside agent's step, a nested run's called agent, or the new agent after a handoff. It is never sent to a provider. Messages saved before it have none, and none is filled in later.

- The first reply of each turn has a name line, and so does a reply whose author differs from the reply before it in the turn, so a handoff shows where it happens ([turnView.ts](file:shell/src/ui/dock/turnView.ts)). While the turn runs, the writing and error marks sit on its latest name line, beside the agent writing now; a completed turn's "Done · time" stays on its first ([turn.ts](file:shell/src/state/turn.ts)).
- For a reply with no `agent`, the shell names its author only when the record proves it ([replyAuthor.ts](file:shell/src/state/replyAuthor.ts)): the called agent of a nested run never handed over, which is the only agent the core takes that run up with. Another reply of the same turn proves nothing: the person may change the agent while a card waits, and the resumed turn keeps its id under the new agent without recording a handoff. Otherwise the name line says "Agent", never the conversation's current agent.
- A card's words about the past ("asked by …", "Why … proposes it") name its asker: the author of the last reply of its turn before it (the reply whose tool call raised it), else its nested run's agent; with no proof, "the agent", even while it waits. Its words about what comes next (the reason "told to …", "… gets an error", "… is told so if you resume") name the agent that reads the answer: a nested run's called agent, else the conversation's current agent ([askerContext.ts](file:shell/src/ui/cards/askerContext.ts)).

## Which instructions a reply was given

**Built 2026-12-18.** A reply whose model call recorded its instructions ([[Agents#Which files made the instructions]]) has a quiet **Instructions** button beside the turn's name line ([PromptSourcesButton.tsx](file:shell/src/ui/dock/PromptSourcesButton.tsx)).

- The popover lists each file: what part it is, its path, where it comes from (Papote, workspace or plugin) and the first 12 hex digits of its fingerprint, with a button that copies the whole id. The whole-prompt fingerprint is at the bottom. Escape, a press outside or the button again closes it.
- On a later call whose fingerprint differs from the call before, the button reads **Instructions changed**, and the popover first lists the files that were added, removed or edited, or says that only the parts Papote writes from data changed. Calls are compared within one lane: the conversation's own turns, or one called agent's nested runs ([promptSources.ts](file:shell/src/state/promptSources.ts)).
- A reply folded into a closed tool group still shows its change, on the group ([ToolGroup.tsx](file:shell/src/ui/dock/ToolGroup.tsx)).
- Older replies have no record and no button. The teacher reads the same record ([[Learning from conversations#What the teacher sees of the instructions]]).
