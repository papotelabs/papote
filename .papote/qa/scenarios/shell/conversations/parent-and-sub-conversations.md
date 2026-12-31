---
name: Parent and sub-conversations
script: worktree-preview
tags: [shell, conversations, sub-conversations]
proposedBy: agent
---
## Goal
Check how the conversation list shows a parent conversation with its sub-conversations: nesting, the 'Show/Hide N sub-conversations' fold, and moving between parent and child.
## Steps
1. Start worktree-preview and open its URL; open a workspace.
2. Make a parent conversation with at least two sub-conversations, using the demo provider (echo) where a provider is picked. The echo model calls no tools, so use whatever the shell or the preview offers to create children (a prepared or started conversation); if none exists, report it as a blocker and stop.
3. Check the children sit under their parent in the list, not as top-level rows.
4. Click 'Hide N sub-conversations'; check the children fold away and the label turns to 'Show N sub-conversations' with the right count.
5. Unfold them again; open a child, then go back to its parent from the child's view if it has a link.
6. Close a child; check the parent's count and list update.
7. Reload and check the nesting and fold state.
8. Read the browser logs for errors; stop the Runner run.
## Expected
Sub-conversations are nested under their parent, the fold toggle shows the right count and wording, and navigation between parent and child works.
