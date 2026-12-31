---
name: JSON editor
script: worktree-preview
tags: [plugin, json-editor, example]
proposedBy: agent
---
## Goal
Check the example JSON editor plugin (a power plugin, only if it is added to the workspace): its Items tab editing data/items.json as a form and its Dashboard 'Items' summary panel.
## Steps
1. Start worktree-preview and open its URL; open a workspace where the 'JSON editor' plugin is added (add the example from plugins/examples/json-editor in Settings > Plugins if the person's setup allows; if it cannot be added, report it as a blocker and stop). Open its 'Items' tab.
2. If data/items.json does not exist, check the title 'data/items.json' and the line 'data/items.json does not exist yet: Save creates it.' with 'Save' disabled, and 'No fields yet: add one, then add items.'
3. Type 'name' in the 'New field' box and press 'Add field'; type 'done' and press 'Add field'; check two columns and 'Remove' show and 'Changed, not saved.' shows with 'Save' enabled.
4. Press 'Add item' twice; type 'one' and 'two' in the 'name, item 1' and 'name, item 2' fields; check the status line stays 'Changed, not saved.'.
5. Press 'Save'; check 'Saved 2 items.'. In Files check data/items.json holds two objects.
6. In Files edit data/items.json so item 1 has "done": true and "count": 3 (a number), save; back in the Items tab press 'Reload'; check '2 items.' and that 'done' shows as a checkbox ticked for item 1 and 'count' as a number field.
7. Open the Dashboard tab; add the 'Items' panel; check it shows '2', 'items in data/items.json, 1 done' and the button 'Open the editor'; press it and check the Items tab opens.
8. In the Items tab press 'Remove item 2' ('Remove' on row 2) then 'Save'; check 'Saved 1 items.' and that the Dashboard panel updates to '1'.
9. Delete data/items.json and the 'data' folder if the test created them; remove the 'Items' panel.
10. Read the browser logs for errors; stop the Runner run.
## Expected
The form adds fields and items, saves with 'Saved N items.', mirrors the file, the Dashboard panel follows the file and opens the editor, and no error is logged. data/items.json and the panel are removed at the end.
