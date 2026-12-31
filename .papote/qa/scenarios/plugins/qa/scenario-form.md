---
name: Scenario form
script: worktree-preview
tags: [plugin, qa]
proposedBy: agent
---
## Goal
Check that the QA tab can create, edit and delete a scenario through its form, and that the empty state shows when there are none.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its QA tab.
2. If the workspace has no scenario, check the empty state 'No QA scenario yet' and its text show.
3. Press New scenario; check the form shows Name, Runner script, Tags, Goal, Steps (one per line) and Expected result.
4. Press Save with the Name empty; check it is refused with a clear message and nothing is created.
5. Fill it: Name 'QA form test', Runner script 'worktree-preview', Tags 'qa, tmp', a goal, three steps on three lines, an expected result; press Save.
6. Check the scenario appears in the list with 'Never run' and its tags, and its detail shows the goal, the three steps in order and the expected result.
7. Press Edit, change the name to 'QA form test 2' and add a fourth step; Save; check the list and the detail update.
8. Press Edit then Cancel; check nothing changed.
9. Press Delete; check the dialog names the file .papote/qa/scenarios/<id>.md; confirm; check it leaves the list and 'Deleted …' shows.
10. Read the browser logs for errors; stop the Runner run.
## Expected
A scenario can be created, edited and deleted from the form, an empty name is refused, cancel discards changes, and no errors are logged. No test scenario is left behind.
