---
name: Terminal
script: worktree-preview
tags: [plugin, terminal]
proposedBy: agent
---
## Goal
Check the Terminal tab: starting a shell, typing in it, several sessions, rename, duplicate, reorder, closing, and its settings.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Terminal tab.
2. If no session exists, check the empty state 'No terminal open' with 'Start a shell of this computer: …'; start one with 'New terminal' (the default shell).
3. Click in the terminal, type 'echo qa-hello' and Enter; check the output 'qa-hello' shows and the cursor stays usable.
4. Open the + menu ('New terminal with'); check it lists the shells found with '(default)' on one, and 'Custom profiles…'; start a second session with another shell if one exists, else use 'New terminal' again.
5. Check two tabs show in the strip; switch between them and check each keeps its own output.
6. Right-click the first tab; check the menu offers Rename, Duplicate, Move left/Move right, Close; choose Rename (or press F2), type 'qa one', Enter; check the tab reads 'qa one'; choose 'Reset name' and check the shell name returns.
7. Choose Duplicate; check a third session starts in the same shell. Use 'Move left' / 'Move right' on one; check the order changes and survives a reload.
8. In a session run a long command (for example 'node -e "setInterval(()=>{},1000)"'); press Close on that tab; check 'Close {name}?' says a process is still running and offers 'Close and stop it' and Cancel; press Cancel, check it stays, then close it with 'Close and stop it'.
9. Open the Dashboard (if present) and add the 'Terminals' panel; check the sessions list their name, shell, running/busy/at the prompt, opened by 'you', and 'Open Terminal' / a session opens the tab on it; remove the panel again.
10. Open Settings > Terminal; check 'Default profile', 'Scrollback lines', 'Font size', 'Cursor', 'Close the tab when the shell exits' and 'Sessions at most' show; change nothing.
11. Close every session you opened; check the empty state returns.
12. Read the browser logs for errors; stop the Runner run.
## Expected
A shell starts and echoes typed text; sessions can be created, switched, renamed, duplicated, moved and closed; a busy session asks before it is stopped; the order persists; the Terminals panel reflects the sessions; no session is left behind and no errors are logged.
