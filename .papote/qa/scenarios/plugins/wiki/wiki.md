---
name: Wiki
script: worktree-preview
tags: [plugin, wiki]
proposedBy: agent
---
## Goal
Check the Wiki tab: the page list, creating, opening, renaming with link rewriting, sources, search and deleting pages.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Wiki tab.
2. Check the page list shows the pages with their counts ('N pages', folders, sources) and the 'Search the wiki' box.
3. Press 'New page'; check the form shows Name, Folder and Description; make 'QA page one' in folder 'qa-tmp'; check '… added. Its file is …'.
4. Make 'QA page two'; write [[QA page one]] in it from Files (Edit); open it in the Wiki and check the link opens page one.
5. Open the settings of 'QA page one' ('Settings of …'): change the title to 'QA page uno' and Save; check 'Saved. Its file is …' and that the link in page two now reads [[QA page uno]].
6. Add a source of kind File, one of kind URL and one of kind Text ('Add source', 'Add'); check 'Sources (3)' and remove one with 'Remove the source …'.
7. Type 'uno' in 'Search the wiki'; check the page shows; type 'zzzz' and check 'No page holds “zzzz”.'; clear.
8. Delete both pages ('Delete page' after trying 'Keep'); check '… deleted.'; delete the 'qa-tmp' folder if left.
9. Read the browser logs for errors; stop the Runner run.
## Expected
Pages are created, linked, renamed with links rewritten, given sources, found by search and deleted, with each message shown; no error is logged and no test page is left.
