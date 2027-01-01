---
name: Files saving and changes on disk
script: worktree-preview
tags: [plugin, files, save, settings, unhappy]
proposedBy: agent
---
## Goal
Check that no edit is ever lost: the three Auto save choices, closing with unsaved edits, a file changed on disk that merges or clashes, a file deleted on disk, and the Files settings.
## Steps
1. Start worktree-preview and open its URL. On Home press 'New workspace', name it 'QA files saving', set Folder to the full path of a new empty folder outside any repository, start it with Files and Terminal, press Create. Run Terminal commands in Git Bash. Never use a real project's workspace.
2. Open the Files plugin's settings; check each setting shows its title, help and unit: Excluded files, Respect .gitignore, Largest file the editor opens, When a file changes on disk, Format on save, Inlay hints, Auto save ('After a delay') and Auto save delay.
3. Auto save on: create 'a.txt' with ten lines 'line 1' to 'line 10'. Type a word; check 'Unsaved' shows, then clears about a second later with no key pressed. In the Terminal run: node -p "require('fs').readFileSync('a.txt','utf8')" and check the word is on disk.
4. Type a word and at once click another file; check a.txt is saved. Type a word and at once reload the page; check a.txt is either as before or whole, never cut.
5. Set Auto save to 'Off'. Type 'mine' on line 1; wait three seconds; check it still says 'Unsaved'. Close the tab; check 'Save changes to a.txt?' with Save, Don’t save and Cancel. Try Cancel (the edit stays), then close with Don’t save and reopen (the edit is gone), then edit again and close with Save (the edit is on disk).
6. Merge: type 'mine' at the end of line 1, unsaved. In the Terminal run: node -e "const f=require('fs');f.writeFileSync('a.txt',f.readFileSync('a.txt','utf8').replace('line 9','line 9 disk'))". Check within a few seconds the note 'Merged from disk: 1 change …', both changes in the editor, 'Compare' and 'Undo the merge'. Press 'Compare', close it, then 'Undo the merge'; check what the note says is true.
7. Clash: save, then type on line 2 without saving and change line 2 on disk with the same command ('line 2' to 'line 2 disk'). Check 'a.txt changed on disk while you were editing it, and a change touches your unsaved lines. Nothing was merged.' Press Compare: check 'On disk' and 'Yours' are on the right sides.
8. Press 'Keep mine', then save; check the disk has your line. Make the same clash again and press 'Take theirs'; check the editor shows the disk's text, and that Undo (Ctrl+Z) brings your edit back.
9. Set 'When a file changes on disk' to 'Always ask' and repeat the merge step; check it asks even though the lines do not overlap. Put the setting back.
10. Deleted on disk: with a.txt open and edited, run in the Terminal: node -e "require('fs').unlinkSync('a.txt')". Check the tab says so, or that saving answers in plain words; the text typed must still be there.
11. With an unsaved edit in another file, use 'Rename or move…' on it; check '… has unsaved edits: save them before renaming or moving it.' and that nothing moved.
12. Settings refusals: in 'Largest file the editor opens' try 0, 999 and letters; check each is refused or limited to 1–32 with a message. Set 1 MB, open a 2 MB text file made in the Terminal; check the message names this setting. Put it back.
13. Set Auto save to 'When the editor loses focus'; type, then click the tree; check the file is saved. Reset every setting changed.
14. Read the browser logs for errors. On Home delete the workspace with its folder; stop the Runner run.
## Expected
Auto save does what its setting says; no typed text is lost without the person choosing it; a disk change that does not overlap is merged and can be undone, one that clashes merges nothing and asks; Compare names its two sides rightly; a save never overwrites a disk change silently; settings refuse bad values; no unexpected error is logged.
