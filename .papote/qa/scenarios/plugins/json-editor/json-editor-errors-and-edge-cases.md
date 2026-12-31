---
name: JSON editor – errors and edge cases
script: worktree-preview
tags: [plugin, json-editor, example, unhappy]
proposedBy: agent
---
## Goal
Check the example JSON editor refuses invalid or unsuited JSON, protects against changes made elsewhere, and keeps its Dashboard panel safe.
## Steps
1. Start worktree-preview and open its URL; open a workspace where the 'JSON editor' plugin is added (if it cannot be added, report a blocker and stop) and its 'Items' tab.
2. With Files, write 'data/items.json' as invalid JSON ('[{'); in the Items tab press 'Reload'; check a red message starts 'data/items.json is not valid JSON: …'. Open the Dashboard 'Items' panel and check it shows the same kind of message with 'Open the editor', not a blank panel.
3. Write data/items.json as '{"a": 1}'; Reload; check 'data/items.json must be a JSON array of objects.'.
4. Write '[1, 2]'; Reload; check 'data/items.json: item 1 is not an object.'. Write '[{"tags": ["x"]}]'; Reload; check the message says item 1's "tags" is a list or an object and the editor edits text, numbers and true/false only.
5. Write '[{"name": "a"}]'; Reload; check '1 items.'. Press 'Add field' with an empty 'New field' and with the existing name 'name'; check nothing is added.
6. Press 'Add item', type 'b'; do NOT save. In Files change data/items.json (add another item) and save; back in the Items tab check 'The file was saved elsewhere. Reload to see it; your changes here are not saved.' shows in red. Press 'Save' and check 'data/items.json changed since it was loaded. Reload it, then make your changes again.' and that the file is not overwritten. Press 'Reload' and check the elsewhere change shows.
7. Press 'Add item' and reload the whole page before saving; check the tab comes back with the saved file's content, no half-saved data.
8. Fill a field with a very long text (10,000 characters) and Save; check it saves or shows a clear message, no crash.
9. Restore data/items.json to a valid array, or delete it and the 'data' folder; remove the 'Items' panel.
10. Read the browser logs for errors; stop the Runner run.
## Expected
Each bad file shows its exact message in the tab and the panel; a conflicting save is refused without overwriting; an unsaved edit is lost cleanly on reload; no blank view or crash; the test files and panel are removed.
