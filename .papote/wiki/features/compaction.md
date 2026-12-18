# Compaction

A long conversation fills the model's context. **Compact** makes the model read a summary of the earlier messages instead of the messages themselves, so the person can carry on without starting again. Part of [[Features]] and of [[Conversations]].

## What the person can do

- Pick **Compact** (or **Compact with…**, to choose another provider and model for the summary) from the conversation's menu, a list row's right-click menu or the header's. The menu's detail line says: the model reads a summary from the next message.
- Every message stays on screen. A dashed **Compacted here** divider follows the last message covered, with the model, the tokens before (estimated) and the cost; a summary written by Papote opens under the line.
- A successful compaction also gives the conversation a new title, written from the summary. If no title can be made, nothing fails.

## What to expect

- It works on the person's turn only: a conversation that is working, waits on a card or has ended refuses it, as does one with nothing said since the last compaction.
- While it runs, a veil covers the messages and the composer, with the time elapsed; the person may lift it to read. A message sent meanwhile is refused as busy. Only a failure raises a toast.
- With an outside agent such as Claude Code, its own compaction runs first and Papote's record is untouched.
- Its cost is added to the conversation's cost ([[Usage and caps]]). Queued messages are not part of what is compacted.
