---
name: Screenshot – errors and edge cases
script: worktree-preview
tags: [plugin, screenshot, unhappy]
proposedBy: agent
---
## Goal
Check the camera copes with empty selections, cancelling, repeated use, a resize and a failed capture.
## Steps
1. Start worktree-preview and open its URL; open a workspace.
2. Press the camera and click once without dragging; check no empty image is made and the veil stays or closes safely.
3. Drag a tiny (1-2 pixel) selection and press OK; check a clear safe outcome (nothing copied, or a valid tiny image), no crash.
4. Start a selection and press Escape halfway; check the veil closes and nothing is copied.
5. Press the camera twice quickly; check only one veil opens.
6. Start a capture and resize the window; check the veil adapts or closes with no blank view.
7. Start a capture and reload the page; check the app comes back clean with no veil stuck.
8. If the capture fails in this environment (for example the clipboard or capture is refused), check the message 'The screenshot failed.' shows and the camera stays usable.
9. Read the browser logs for errors; stop the Runner run.
## Expected
No input leaves a stuck veil or half-copied image; failures show 'The screenshot failed.' and the camera works again afterwards; no uncaught error.
