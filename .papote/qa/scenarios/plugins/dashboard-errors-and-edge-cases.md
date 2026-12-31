---
name: Dashboard – errors and edge cases
script: worktree-preview
tags: [plugin, dashboard, unhappy]
proposedBy: agent
---
## Goal
Check the Dashboard tab refuses bad names and values, refuses deleting the last dashboard, copes with an unknown dashboard, an unreadable dashboards file, a conflicting change, a reload mid-action and a narrow window.
## Steps
1. Start worktree-preview and wait for 'papote preview: ready on'; open that URL, open a workspace and its Dashboard tab.
2. Open the dashboard's menu 'Rename, change the icon of or delete …' > 'Rename or change icon…'; clear Name and press Save; check 'A dashboard needs a name.' shows and nothing is renamed.
3. In the same dialog enter a name of 81+ characters and Save; check a clear message ('The name is longer than 80 characters.' or similar) and the old name stays.
4. Press 'New dashboard' and create 'QA board'; then create another 'QA board'; check a duplicate name is accepted as a second dashboard or refused with a clear message, never a crash.
5. Open the 'Add a panel' chooser and add a Note; press 'Edit text', paste a very large text (over 100 KB) and Save; check 'Not saved: the note is … and a panel keeps … at most.' shows and the previous note stays.
6. Press 'Edit text' on the note, type something and press Escape or 'Cancel'; check nothing is saved and the note keeps its old text ('Nothing written yet.' if empty).
7. Add a Todos panel; submit an empty todo with 'Add'; check no item is added. Add a todo of 5,000+ characters; check a clear 'Not added' / 'Could not save the todos' message or a safe limit, no crash.
8. Add a Todos item, then use 'Remove' on its panel; check the dialog 'Remove … ?' says 'Its 1 item is deleted too.'; press Cancel and check the panel stays.
9. Delete 'QA board' ('Delete…'): check the dialog 'Delete QA board?' with 'It holds no panel.' or its panel and todo counts, and that Cancel keeps it. Confirm. Then delete every extra dashboard until one is left; on the last one open its menu; check 'Delete…' is disabled or refused with 'This is the workspace's only dashboard: it cannot be deleted.' and the dashboard stays.
10. Change the address hash/path so the Dashboard tab points to a dashboard id that does not exist (e.g. add '/zzzz' to the Dashboard tab's path); check 'No such dashboard' with 'Open the first one', press it and check a dashboard opens.
11. With the Files tab, save invalid JSON into .papote/dashboard/dashboards.json; back in Dashboard press 'Retry' or reload; check 'Could not read this workspace's dashboards: …', the hint 'Nothing is saved over .papote/dashboard/dashboards.json', 'Open the file's folder', and that no edit overwrites the file. Restore the file (git checkout or the original text) and press 'Retry'; check the dashboards come back.
12. Open the Dashboard in two browser tabs/windows (same preview URL); rename the dashboard in one, then rename it differently in the other; check the conflict message 'Your last change was not saved: this workspace's dashboards changed since you read them …' and that the page was read again.
13. Start adding a panel (open the 'Add a panel' chooser) and reload the page; check the Dashboard tab reloads with the dashboards intact and no half-added panel.
14. Press browser Back and Forward after switching dashboards; check the tab shows the matching dashboard each time or the 'No such dashboard' empty state, never a blank view.
15. Resize the window to 360x640; check the dashboard bar, panels and dialogs stay reachable, nothing is cut off, and the panel menus ('… : size, place, removal') still open.
16. Delete every dashboard, panel and file the test created; restore dashboards.json if changed.
17. Read the browser logs for errors; stop the Runner run.
## Expected
Each bad value shows its exact message and saves nothing; the last dashboard cannot be deleted; an unknown dashboard shows 'No such dashboard'; an unreadable file is reported and never overwritten; a conflict re-reads the page; no blank view, no half-saved state after a reload; the narrow layout stays usable.
