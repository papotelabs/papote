---
name: Files explorer and file actions
script: worktree-preview
tags: [plugin, files, explorer]
proposedBy: agent
---
## Goal
Check the Explorer from an empty folder: its header buttons, the row menu, copy and paste, rename and move, delete with Undo, the editor tabs' menu, and its keyboard keys.
## Steps
1. Start worktree-preview and open its URL. On Home press 'New workspace', name it 'QA files explorer', set Folder to the full path of a new empty folder outside any repository, start it with Files and Terminal, press Create. Run Terminal commands in Git Bash. Never use a real project's workspace. Open its Files tab.
2. Check the empty folder's state reads clearly ('Nothing here yet.' or an almost empty tree) and the right side says 'Pick a file in the tree to see it here.'
3. With the header's 'New file' create 'docs/a.txt'; check the folder 'docs' is made, the file opens in a tab and the tree selects it. Type 'alpha' and press Ctrl+S. Create 'docs/b.txt' and 'c.txt' the same way.
4. With 'New folder' create 'archive'. Collapse and expand 'docs' by click, then with the arrow keys; open a file with Enter.
5. Right-click 'docs/a.txt'; check the menu offers Open, New file…, New folder…, Copy, Copy name, Copy path, Rename or move… and Delete, and no Paste yet. Choose Copy; check the toast 'Copied a.txt: paste it in a folder with Paste or Ctrl V.'
6. Right-click 'archive' and choose Paste; check 'archive/a.txt' appears with the text 'alpha'. Paste again in 'archive'; check the second copy gets another name and the first is untouched.
7. On 'c.txt' press F2, move it to 'archive/c2.txt'; check the tree and the open tab follow. Then try to rename it to 'docs/a.txt'; check a clear refusal and that both files stay.
8. Delete 'docs/b.txt' with the Delete key; check the toast 'Moved b.txt to the trash.' with Undo; press Undo and check 'Restored b.txt.' and its content. Delete the folder 'archive' and Undo that too; check its files are back.
9. Open three files. Right-click a tab: check Close, 'Close the others', 'Close to the right' and 'Reveal in the Explorer'; try each and check only the tabs named are closed. Check the last tab on the right offers no 'Close to the right'.
10. Open the header's 'File list settings' and turn 'Show hidden (dot) files' off after creating '.qa-hidden'; check it leaves the tree, then comes back once on. In the Terminal tab run 'git init', create '.gitignore' holding 'ignored.txt' and the file 'ignored.txt'; check 'Show ignored files' dims, then hides it.
11. In the Terminal tab create a file with: git config --file outside.ini qa.key 1. Back in Files press 'Refresh the file list'; check 'outside.ini' shows and 'File list refreshed.' is said.
12. With a file deep in a collapsed folder open, press 'Reveal open file in the file list'; check its folder expands and it is selected. Close every tab; check the button is disabled.
13. Reload Papote's page with two tabs open; check the same tabs come back. Resize the window to about 400px wide; check the tree and the file take turns (a file opens alone, 'Back to Explorer' returns to the tree, closing the last tab does too) and that tabs, dialogs and menus stay usable. Resize back.
14. Read the browser logs for errors. On Home delete the workspace with 'Also move its folder to the Recycle Bin'; stop the Runner run.
## Expected
Every action does exactly what it names, on the file it names; the tree, the tabs and the disk always agree; a name already taken is refused with nothing overwritten; Undo brings a deleted file or folder back whole; the open tabs survive a reload; no error is logged and the throwaway workspace is removed.
