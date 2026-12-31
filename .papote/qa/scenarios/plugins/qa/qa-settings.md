---
name: QA settings
script: worktree-preview
tags: [plugin, qa, settings]
proposedBy: agent
---
## Goal
Check the QA plugin's settings show and keep their values.
## Steps
1. Start worktree-preview and open its URL; open a workspace and the QA plugin's settings.
2. Check 'Record videos' (Never, Only when something fails, Always), 'Most a run may cost', 'Longest a run may take' and 'Runs kept' show with their current values.
3. Change Record videos and Runs kept; leave, come back and check they kept.
4. Enter an invalid value (negative cost, zero or text in Runs kept); check it is refused with a clear message.
5. Set every value back as it was.
6. Read the browser logs for errors; stop the Runner run.
## Expected
All four QA settings show, keep valid changes, refuse invalid ones, and no errors are logged.
