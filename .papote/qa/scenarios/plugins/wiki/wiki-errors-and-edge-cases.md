---
name: Wiki – errors and edge cases
script: worktree-preview
tags: [plugin, wiki, unhappy]
proposedBy: agent
---
## Goal
Check the Wiki with empty names, duplicates, bad folders, huge text, unlisted pages, a broken index and a reload mid-action.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Wiki tab.
2. Press 'New page' and 'Add page' with an empty Name; check 'A page needs a name.' shows and nothing is created.
3. Make 'QA dup'; make 'QA dup' again; check 'A page named “QA dup” already exists.'.
4. Use Folder '../escape' and an absolute path; check each is refused with a clear message and no file is written outside the wiki folder.
5. Make a page with a 300-character name and a page with odd characters ('a/b?*'); check a clear message or a safe name, no crash.
6. Rename 'QA dup' to the name of an existing page; check the refusal and that no link was rewritten.
7. Add a Source with an empty path or empty address; check the message 'Could not add the source: …' and nothing is added.
8. Search with a very long query and with regex characters ('(.*['); check no error and 'No page holds …'.
9. With the Files tab, create an unlisted file in the wiki folder; back in Wiki, check 'Unlisted pages' shows it with 'Add to the wiki' and a delete action; use both.
10. Break the index (.papote/wiki.json, invalid JSON); press 'Read the wiki again'; check 'Could not read the wiki: …' with 'Retry' and no overwrite; restore it.
11. Press 'Add page' and reload at once; check the page is fully made or absent.
12. Delete every page and file the test made.
13. Read the browser logs for errors; stop the Runner run.
## Expected
Every bad input shows its exact message ('A page needs a name.', 'already exists', 'Could not \u2026') and leaves a safe state; nothing is written outside the wiki folder; a broken index is reported and never overwritten; no half-made page after a reload.
