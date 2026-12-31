---
name: Diagrams
script: worktree-preview
tags: [plugin, diagrams]
proposedBy: agent
---
## Goal
Check that mermaid and salt blocks are drawn in a Markdown file (Files tab) with zoom, pan and maximise.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Files tab.
2. Create 'qa-tmp/diagrams.md' holding a ```mermaid flowchart (A-->B) and a ```salt block with a button, a field, a dropdown, a checkbox and a radio button; save it.
3. Open the Markdown preview of the file; check both blocks are drawn as pictures, not shown as code.
4. Hover the mermaid drawing; check the buttons 'Zoom in', 'Zoom out', 'Fit' and 'Maximise' show; press each and check the drawing changes.
5. Ctrl + wheel over the drawing; check it zooms around the pointer; drag to pan; double-click and check it fits.
6. Press 'Maximise'; check it fills the window; press Escape and check it goes back.
7. Check the salt wireframe's colours follow the app theme.
8. Delete the file 'qa-tmp/diagrams.md' and the 'qa-tmp' folder.
9. Read the browser logs for errors; stop the Runner run.
## Expected
Both block kinds are drawn with working zoom, pan, fit and maximise, Escape restores the layout, and no error is logged. No test file is left.
