---
name: Papote opens
script: worktree-preview
tags: [smoke]
proposedBy: agent
---
## Goal
A minimal check that the QA plugin works from start to finish: start the preview, open Papote's shell, look at it and end the run.
## Steps
1. Start the Runner script worktree-preview and wait for its 'papote preview: ready on' line.
2. Open the URL from that line in the browser.
3. Take a screenshot of the window and save it under the run's folder.
4. Read the browser logs for console errors, exceptions or failed requests.
5. Stop the Runner run.
## Expected
The page loads with a title, the screenshot shows Papote's shell (not a blank or error page), and the logs hold no console errors or exceptions.
