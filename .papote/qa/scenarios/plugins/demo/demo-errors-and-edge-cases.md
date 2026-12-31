---
name: Demo – errors and edge cases
script: worktree-preview
tags: [plugin, demo, unhappy]
proposedBy: agent
---
## Goal
Check the Demo plugin stays safe when dice-faces is off, on rapid or interrupted actions, a reload mid-roll, and its panel without a dashboard.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Dice tab.
2. Press 'Roll 2d6' ten times quickly; check the count reads '10 rolls so far' or more, the buttons recover and no error shows.
3. Press 'Roll 2d6' and reload the page at once; check the tab returns with a coherent roll count and no blank view.
4. Open Settings > Plugins; switch 'Dice faces' off (or remove it from the workspace). Back in the Dice tab roll again; check plain numbers show with the line 'Plain numbers: dice-faces gave no faces (…).' and nothing breaks. Switch Dice faces back on and check faces return.
5. Press 'Start ticker' in the Log tab, switch to the Dice tab and back; check 'The backend's ticker kept running while this tab was away: … lines so far.' shows; press 'Stop ticker'.
6. Press 'Send 100000 lines' twice quickly and use Find / filter in the log with a text that matches nothing; check 'The filter shows 0 of … lines.' and the page is responsive; then 'Clear'.
7. In Settings > Plugins > Demo's panel settings (Dashboard, 'Dice rolls' panel) set the dice to an invalid value (0 dice, or a huge number); check it is refused or clamped with a message, not saved half-way.
8. Remove the Dice rolls panel from the dashboard if added; leave 'Dice faces' switched on.
9. Read the browser logs for errors; stop the Runner run.
## Expected
Rapid, interrupted or repeated actions leave the Dice and Log tabs coherent; with dice-faces off the tab says why it shows plain numbers; invalid panel dice are refused; no blank view, no unexpected error, and dice-faces is back on at the end.
