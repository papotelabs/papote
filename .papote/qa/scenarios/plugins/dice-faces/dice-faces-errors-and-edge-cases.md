---
name: Dice faces – errors and edge cases
script: worktree-preview
tags: [plugin, dice-faces, unhappy]
proposedBy: agent
---
## Goal
Check the Demo plugin degrades cleanly when its slot provider, Dice faces, is switched off, removed or reloaded, and when dice are not a d6.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Dice tab; press 'Roll 2d6' and check faces show.
2. Open Settings > Plugins > Dice faces and switch it off (or remove it from the workspace); check Papote warns that Demo needs it, if it does, and nothing breaks.
3. Back in the Dice tab press 'Roll 2d6'; check plain numbers show with 'Plain numbers: dice-faces gave no faces (…).' and no blank view, no endless spinner.
4. Check the Dashboard 'Dice rolls' panel (add it if needed) also shows plain numbers and states why; press its roll button and check it still rolls.
5. Switch Dice faces back on; reload the page; roll again; check faces are back in the tab and the panel.
6. In the Dashboard panel's settings set the dice to a die with other than 6 sides (for example 2 dice of 20 sides) if allowed; check the tab shows plain numbers or faces only for d6, with no crash and no wrong face.
7. Reload while Dice faces is being switched on or off; check the plugin list and the Dice tab come back coherent.
8. Remove any panel added; make sure Dice faces is on.
9. Read the browser logs for errors; stop the Runner run.
## Expected
With Dice faces off, removed or reloading, the Demo shows plain numbers and says why, never a blank view or crash; non-d6 dice get no wrong face; faces return when it is back on; Dice faces is on at the end.
