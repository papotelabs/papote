---
name: Terminal – errors and edge cases
script: worktree-preview
tags: [plugin, terminal, unhappy]
proposedBy: agent
---
## Goal
Check the Terminal tab when a program exits, when a custom profile is invalid or missing, when the session limit is reached, on a reload and with a multi-line paste.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Terminal tab.
2. Start a terminal; type 'exit 3' (or the shell's exit) and Enter; check the tab reads '<name> · exit 3' (or '· ended'), an '<name> exited with code 3.' / 'ended' message shows with Restart and Close, and the view is not blank.
3. Press Restart; check '<name> restarted' and a working shell returns in the same folder; type 'echo ok' and check the output.
4. Open + > 'Custom profiles…'; press 'Add a custom profile' and Save with everything empty; check 'Name: give one, at most … characters.' and 'Program: give a program's name or its full path.' show and nothing is saved.
5. In the editor enter Name 'qa-bad', Program 'no-such-program-qa', an environment row named 'PAPOTE_X'; check 'names starting with PAPOTE_ are Papote's' is refused; remove that row and Save; check '<name> saved'.
6. Start the 'qa-bad' profile; check the terminal fails with a clear message ('The terminal could not be started: …') or an ended tab, with no crash and no blank tab; close it.
7. Remove the 'qa-bad' profile (Remove); check '<name> removed' and 'No custom profile yet.'; press Done.
8. Start a new terminal and paste (or type with Shift+Enter) text of two lines into a plain prompt; check a warning before a multi-line paste ('Warn on multi-line paste' on by default) or that nothing runs half-way unconfirmed.
9. Start a session, run 'echo before-reload', reload the page; check the tab and its output come back with no blank view. Stop-start check: closing the whole workspace tab and reopening it still lists the live sessions.
10. In Settings > Terminal set 'Sessions at most' to 2, open a third terminal; check it is refused with a clear message instead of failing silently; set the value back to 16.
11. Set 'Close the tab when the shell exits' to 'Always', start a terminal, run 'exit'; check the tab closes by itself; set it back to 'Never'.
12. Close every session; check 'No terminal open' shows.
13. Read the browser logs for errors; stop the Runner run.
## Expected
A shell that exits shows its code with Restart and Close; bad custom profiles and refused names give clear messages and save nothing; a program that cannot start fails readably; the session limit refuses with a message; a reload keeps sessions; settings are restored; no session or profile is left. No unexpected errors are logged.
