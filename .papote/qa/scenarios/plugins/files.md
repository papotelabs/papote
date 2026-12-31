---
name: Files
script: worktree-preview
tags: [plugin, files]
proposedBy: agent
---
## Goal
Check the Files tab: the tree, opening and editing files, editor tabs, quick open and search.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Files tab.
2. Check the file tree shows the workspace's folders; expand and collapse one.
3. Open README.md; check it shows in an editor tab with its content.
4. Use Quick open to find and open another file by name.
5. Search the files for a word; open a result and check it lands on the line.
6. Create a folder 'qa-tmp' and a file 'qa-tmp/note.txt' from the tree; type a line and save; check the tab's unsaved mark clears.
7. Rename the file to 'note2.txt'; check the tree and the tab update.
8. Use 'Close others' and 'Close to the right' on the editor tabs.
9. Delete 'note2.txt' and the 'qa-tmp' folder; check they leave the tree.
10. Read the browser logs for errors; stop the Runner run.
## Expected
Browsing, opening, editing, saving, renaming and deleting files work, editor tabs behave, quick open and search find files, and no errors are logged. No throwaway file is left behind.
