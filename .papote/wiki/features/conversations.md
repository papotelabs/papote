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
- From the conversation's menu the person can **Mark done**, **End conversation** and **Reopen**, **Rename**, **Edit tags**, **Move to a workspace** (only from no workspace into one), **Compact**, **Learn from this conversation**, **Export conversation** and **Delete**.
- A message sent while a turn runs or waits on a card is queued: the model reads it at its next step, and the person may take it back until then. **Stop** ends the turn at once.

## What to expect

- The person can set done, ended and reopen only when no turn runs or waits on a card; otherwise the change is refused.
- A message to a done conversation resumes it; one to an ended conversation is refused until it is reopened.
- A rename is one line of 1 to 60 characters. When the person gave no title, one is made from the first message.
- Delete hides the conversation and can be undone for 10 seconds by default; after that it is gone for good.
