---
name: Docker – errors and edge cases
script: worktree-preview
tags: [plugin, docker, unhappy]
proposedBy: agent
---
## Goal
Check the Docker tab when the engine is not running or the program is missing, when its confirmations are cancelled, and when its command setting is changed.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Docker tab, then its Containers page.
2. If Docker is not installed or not running here, check the page shows 'Docker is not running' (with 'The Files view still works without the engine.') or 'Docker cannot be run', with the reason text, a 'Start engine' button in the header, and not a blank view or a stack trace. If an engine IS running, skip to step 4.
3. With no engine, open the Connections page; check it says clearly that it is unavailable, not a spinner without end; open Files and check it still works (it reads from disk).
4. Press 'Stop engine' only if an engine runs and check the dialog 'Stop the engine?' ('Every container on this machine stops with it, not only this workspace's.'); press Cancel and check nothing stopped. Never confirm.
5. On Files press 'Up' on a compose file, check the dialog 'Bring up <file>?' warns that it runs the file as you; press Cancel and check no 'compose up' row appears.
6. Open Settings > Docker, set 'Docker command' to 'podman'; back in the tab press 'Read again'; check a readable 'Docker cannot be run' (with 'Open Detect again' / a link to the setting) or the containers show, never a blank view. Set it back to 'docker'.
7. Enter an out-of-range value in 'Containers refresh' (for example 0 or 1); check it is refused or clamped with a clear message; set it back to 10.
8. Reload the page on the Containers page; check the same state shows again with no console error.
9. Read the browser logs for errors; stop the Runner run.
## Expected
Without an engine or program the tab says so in plain words and offers a way out (Start engine, Detect again, the setting), Files still works, cancelling the Stop and Up dialogs does nothing, invalid settings are refused, settings are restored, and no unexpected errors are logged.
