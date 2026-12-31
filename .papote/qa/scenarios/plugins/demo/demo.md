---
name: Demo
script: worktree-preview
tags: [plugin, demo]
proposedBy: agent
---
## Goal
Check the Demo plugin's Dice tab, Log tab, status item, Dashboard panel, sandbox probes and TODO marks in the Files editor.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Dice tab.
2. Check the header 'Dice', the intro 'An example plugin tab…', and with no roll the empty state 'No roll yet' / 'Roll here, or ask the Assistant to roll dice.'
3. Press 'Roll 2d6'; check 'Rolls' reads '1 roll so far', 'Last total' reads 'N of 12', and a row shows in 'Last rolls' (columns Dice, Rolls, Total) with dice faces (⚀ to ⚅) or plain numbers. Roll again and check '2 rolls so far'.
4. Check the status bar item 'Dice rolls' on the right shows the roll count and matches the tab.
5. In the 'Sandbox' section press 'Read the workspace', 'Write in the workspace' and 'Write outside the sandbox'; check 'Allowed: read …', 'Refused, as expected: writing …' and 'Refused, as expected: writing …, outside the sandbox.' show.
6. Open the Log tab; press 'Generate a build'; check coloured lines and a 'Build …' divider appear and 'Following the newest line.' shows. Press 'Start ticker' and check lines grow, then 'Stop ticker'. Press 'Send 100000 lines' and check 'The backend sent … lines in … notices.' and the page stays responsive. Press 'Clear' and check the log is emptied.
7. Start a conversation on the demo provider (echo), no tool use needed; then in Files create 'qa-tmp/todo.txt' with a line 'TODO check this', save; check the line is underlined and marked in the gutter. Edit the line to remove TODO and check the mark goes.
8. Open the Dashboard tab; add the 'Dice rolls' panel; check it shows 'Last roll N' and a 'Roll 2d6' button (or the dice set in its settings); press it and check the total changes and the status count goes up.
9. Delete 'qa-tmp/todo.txt' and 'qa-tmp'; remove the 'Dice rolls' panel.
10. Read the browser logs for errors; stop the Runner run.
## Expected
Rolls show in the tab, status item and panel with matching counts; the sandbox probes give the shown allowed/refused messages; the Log tab generates, ticks, floods and clears; TODO lines are marked; no errors are logged and nothing is left behind.
