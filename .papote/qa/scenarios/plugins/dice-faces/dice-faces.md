---
name: Dice faces
script: worktree-preview
tags: [plugin, dice-faces]
proposedBy: agent
---
## Goal
Check the Dice faces plugin (no tab, no views) does its job through the Demo plugin's slot demo.face: faces for a d6 in the Dice tab, and its entry in Settings.
## Steps
1. Start worktree-preview and open its URL; open a workspace and Settings > Plugins.
2. Check 'Dice faces' is listed (version 1.3.0, category Examples) and 'Demo' says it needs it; open its page and check it asks for no permission.
3. Open the Dice tab (Demo); press 'Roll 2d6' three times; check each roll's dice are drawn as faces ⚀ to ⚅ matching the totals, not as plain numbers.
4. Check the faces in the Dice tab's 'Last rolls' rows match the 'Total' column (for example ⚃ and ⚅ total 10).
5. Add the Dashboard 'Dice rolls' panel and press its roll button; check it draws the same kind of faces; remove the panel afterwards.
6. Read the browser logs for errors; stop the Runner run.
## Expected
Dice faces is listed with no permission, and the Demo's tab and panel draw each d6 as the matching face; no error is logged and the panel is removed.
