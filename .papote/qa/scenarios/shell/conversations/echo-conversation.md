---
name: Echo conversation
script: worktree-preview
tags: [shell, conversations, echo]
proposedBy: agent
---
## Goal
Check the conversation view end to end with the demo provider (model echo), which calls no model and echoes each message.
## Steps
1. Start worktree-preview and open its URL; open a workspace.
2. Start a new conversation and pick the demo provider, model echo, in its model picker.
3. Type 'hello from QA' and send it.
4. Wait for the reply; check it echoes the message and the turn ends (no endless spinner).
5. Send a second, multi-line message with some Markdown (a list, `code`); check both turns show in order and the Markdown renders.
6. Rename the conversation from its menu; check the new title shows in the header and the list.
7. Reload the page; check the conversation and both turns are still there.
8. Read the browser logs for errors.
9. Stop the Runner run.
## Expected
Each message gets an echo reply, turns stay in order across a reload, the rename sticks, and no errors are logged.
