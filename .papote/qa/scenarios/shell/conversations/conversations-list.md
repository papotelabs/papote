---
name: Conversations list
script: worktree-preview
tags: [shell, conversations, echo]
proposedBy: agent
---
## Goal
Check the conversation list: creating, ordering, searching, tagging, marking done and closing conversations, using the demo provider (model echo).
## Steps
1. Start worktree-preview and open its URL; open a workspace.
2. Create three conversations on the demo provider (echo), named 'QA one', 'QA two', 'QA three', each with one message sent.
3. Check all three appear in the list, newest activity first.
4. Send a message in 'QA one'; check it moves to the top.
5. Filter or search the list for 'two'; check only 'QA two' remains, then clear the filter.
6. Add a tag to 'QA three' and filter by it, if the list offers tags.
7. Mark 'QA two' done and close 'QA three'; check each shows its state, and where done or ended conversations go.
8. Reopen 'QA three'; check it comes back.
9. Reload and check states and order survive.
10. Read the browser logs for errors; stop the Runner run.
## Expected
The list reflects every change at once and after a reload: order by activity, search, tags, done and ended states.
