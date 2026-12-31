---
name: Diagrams – errors and edge cases
script: worktree-preview
tags: [plugin, diagrams, unhappy]
proposedBy: agent
---
## Goal
Check invalid, empty, huge and hostile diagram blocks fail safely, showing their text and why.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Files tab.
2. Create 'qa-tmp/bad.md' with a ```mermaid block of invalid syntax ('graph TD; A-->'); open its preview; check the block shows its text and a reason, and the rest of the page still renders.
3. Add an empty ```mermaid block and an empty ```salt block; check each gives a clear message or empty state, no crash.
4. Add a ```mermaid block with a node label of 10,000 characters and another with 300 nodes; check the page stays responsive and the result is a drawing or a clear message.
5. Add a mermaid block with hostile content (a <script> tag and an onclick link in a label, javascript: URL); check nothing runs and the picture is cleaned.
6. Add an unknown language fence (```mermaidx); check it shows as plain code.
7. Maximise a drawing and reload the page mid-way; check the page returns normal, with no stuck overlay.
8. Delete 'qa-tmp/bad.md' and the 'qa-tmp' folder.
9. Read the browser logs for errors; stop the Runner run.
## Expected
A block that cannot be drawn shows its text and why, others still render; hostile content never runs; no blank view or stuck overlay; nothing left behind.
