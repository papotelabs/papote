---
name: Screenshot
script: worktree-preview
tags: [plugin, screenshot]
proposedBy: agent
---
## Goal
Check the Screenshot camera in the header: select an area, annotate it and copy it.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Files tab (any page works).
2. Check the camera button 'Screenshot' is in the header.
3. Press the camera; check the capture veil shows and the page is selectable.
4. Drag a rectangle over part of the window; check the selection and the tools (pen, shapes, text) and OK show.
5. Draw with the pen, add a shape and a text; check each mark shows on the selection.
6. Press OK; check the capture is copied with no error message and the veil closes.
7. Open a conversation and paste (Ctrl+V) into the message box; check the image is attached.
8. Remove the pasted image from the message; leave the message empty.
9. Press the camera again and cancel with Escape; check the veil closes and nothing is copied.
10. Read the browser logs for errors; stop the Runner run.
## Expected
The camera starts a capture, the selection can be marked and copied, Escape cancels cleanly, and no error is logged.
