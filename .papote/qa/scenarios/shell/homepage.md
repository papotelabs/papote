---
name: Homepage
script: worktree-preview
tags: [shell, homepage]
proposedBy: agent
---
## Goal
Check that the shell's home page and workspace page load and that their main entry points work.
## Steps
1. Start worktree-preview and wait for 'papote preview: ready on'; open that URL.
2. Screenshot the first screen; check it is not blank and has no error banner.
3. Read the browser logs: no console error, exception or failed request.
4. Open a workspace from the home page; check its tabs bar and conversation list show.
5. Go back to the home page through the shell's own navigation; check it shows again.
6. Resize the window to 800x600 and screenshot: nothing overlaps or is cut off.
7. Run an axe audit on the home page and note serious violations.
8. Stop the Runner run.
## Expected
Home and workspace pages render, navigation between them works, the narrow layout stays usable, and the logs show no errors.
