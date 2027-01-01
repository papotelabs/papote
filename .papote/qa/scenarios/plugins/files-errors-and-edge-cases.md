---
name: Files – errors and edge cases
script: worktree-preview
tags: [plugin, files, unhappy]
proposedBy: agent
---
## Goal
Check the Files tab with invalid and duplicate paths, paths outside the workspace, a file changed or deleted on disk while open, binary and huge files, unsaved changes on close, a search with an invalid regex, a reload mid-edit and a narrow window.
## Steps
1. Start worktree-preview and wait for 'papote preview: ready on'; open that URL. On Home press 'New workspace', name it 'QA files errors', set Folder to the full path of a new empty folder outside any repository, start it with Files and Terminal, press Create. Run Terminal commands in Git Bash. Never use a real project's workspace. In the Files plugin's settings set 'Auto save' to 'Off', then open the Files tab.
2. From the tree create a new file ('New file', field 'Path, from the workspace folder') with an empty path and press 'Create'; check nothing is created and a clear message or a disabled button shows.
3. Create 'qa-tmp/a.txt'; then create 'qa-tmp/a.txt' again; check the refusal 'qa-tmp/a.txt already exists' and the first file is untouched. Create a folder 'qa-tmp' again; check 'already exists'.
4. Try the paths '../outside.txt', '/etc/x', 'C:/x' and '~/x' in 'New file'; check each is refused with 'outside the workspace, or not relative to it' (or a clear message) and nothing is written outside the workspace.
5. Try a path of 300+ characters and a name with odd characters ('a?*:b.txt'); check a clear message or a safe name, no crash and no blank tree.
6. Open 'qa-tmp/a.txt', type a line and do not save; check the tab shows 'Unsaved'. Close the tab; check the dialog 'Save changes to a.txt?' ('Your changes will be lost if you don’t save them.') with 'Save', 'Don’t save' and 'Cancel'; press 'Cancel' and check the tab and text stay; close again with 'Don’t save' and reopen: the line is not there.
7. Type again without saving and try to 'Rename or move' the file; check 'a.txt has unsaved edits: save them before renaming or moving it.' and the name does not change. Save with 'Save'.
8. Open the same app in a second browser tab/window on the same workspace. In the second window delete 'qa-tmp/a.txt' from the tree while it is open in the first; in the first, type in the file and press 'Save'; check a clear 'Could not save a.txt: …' (or the file is re-created) and no crash or silent data loss; then press 'Read the file from disk again' and check a clear message.
9. Create 'qa-tmp/b.txt' with 'one' in both windows. In window 1 type a change without saving; in window 2 change and save a different line of the same file; check window 1 shows a merge note ('Merged from disk…', 'Undo the merge') or, for the same line, 'changed on disk while you were editing it' with 'Compare', 'Keep mine', 'Take theirs'; try 'Compare' and 'Close'.
10. Open a binary file from the tree (make one in the Terminal tab: node -e "require('fs').writeFileSync('blob.bin',Buffer.alloc(5000))"); check '… A binary file: its contents are not shown.' and no garbled editor.
11. Create a 40 MB file in the Terminal (node -e "require('fs').writeFileSync('huge.txt','line\n'.repeat(8000000))") and open it; check it opens read-only a part at a time, or that '… larger than the … the Files tab opens (setting “Largest file the editor opens”). Not shown.' appears instead of a hang.
12. In 'Search in all files', search for '(' with 'Regular expression' ticked; check 'Not a valid regular expression: …' and the panel stays usable. Search for 'zzzzqqqq9'; check 'No match for “zzzzqqqq9”' and 'Excluded, .gitignored and binary files are not searched.' Open 'Go to file' (Quick open) and type 'zzzzqqqq9'; check 'No file matches.'
13. Type in 'qa-tmp/b.txt' without saving and reload the page; check the Files tab comes back with no blank view and the disk file is either unchanged or fully saved (nothing half-written).
14. Open the address of a file that does not exist in the Files tab route (e.g. add '/qa-tmp/missing.txt' to the tab's path) and press Back/Forward; check a clear 'Could not open …' message or 'Pick a file in the tree to see it here.', not a blank view.
15. Resize the window to 360x640; check the file tree, tabs, 'More actions' menu and dialogs stay reachable and nothing is cut off.
16. Delete 'qa-tmp' and everything inside it from the tree (and restore from the trash nothing); check the tree is clean.
17. Read the browser logs for errors. On Home delete the workspace with its folder; stop the Runner run.
## Expected
Every bad path or value gives its clear message and changes nothing; nothing is written outside the workspace; unsaved changes are never lost without the close dialog; a file changed or deleted on disk is reported, not silently overwritten; binary and huge files show their notice; reloads leave no half-written file and no blank view; no throwaway file is left.
