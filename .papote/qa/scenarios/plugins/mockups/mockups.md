---
name: Mockups
script: worktree-preview
tags: [plugin, mockups]
proposedBy: agent
---
## Goal
Check the Mockups tab: create, view as Live, Picture and Source, copy the embed block, filter, move and delete mockups.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Mockups tab.
2. If none exists, check the empty state 'No mockups yet' and its text.
3. Press 'New mockup'; check the form shows Name, Folder, Kind (Papote UI, Wireframe, HTML) with their details.
4. Make a mockup named 'QA wire' of kind Wireframe in folder 'qa-tmp'; check the message 'QA wire was made: …' and that it shows in the list.
5. Open it; check 'Show as' offers Live, Picture and Source, and each view draws without error.
6. Press 'Copy the block'; check 'Copied' shows.
7. Make a second mockup 'QA html' of kind HTML at the top level; type 'QA' in the 'Find a mockup' filter, check both show; type 'zzz' and check 'No mockup matches “zzz”.'; clear the filter.
8. Use 'Rename or move' on 'QA html' to rename it 'QA html 2'; check 'Saved as …'.
9. Delete both mockups ('Delete mockup' after 'Keep' is tried once to check it cancels); check 'was deleted.' shows and the list is as before.
10. Read the browser logs for errors; stop the Runner run.
## Expected
Mockups of every kind can be made, viewed three ways, found, renamed and deleted with each message shown, and no error is logged. No test mockup or folder is left.
