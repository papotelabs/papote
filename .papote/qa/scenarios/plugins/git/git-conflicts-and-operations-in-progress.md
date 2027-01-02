---
name: Git conflicts and operations in progress
script: worktree-preview
tags: [plugin, git, conflicts, unhappy]
proposedBy: agent
---
## Goal
Check a merge that stops on conflicts: the Conflicts group, choosing sides, marking as resolved, a file deleted on one side, a binary conflict, and what is off while a merge or a rebase is in progress.
## Steps
1. Start worktree-preview and open its URL. On Home press 'New workspace', name it 'QA git conflicts', set Folder to the full path of a new empty folder outside any repository, start it with Files, Git and Terminal, press Create. Run Terminal commands in Git Bash. Never use a real project's workspace.
2. In the Terminal run one by one: git init -b main ; git config user.name QA ; git config user.email qa@example.com. In Files create 'c.txt' with ten lines 'line 1' to 'line 10' and 'gone.txt' with 'base'; save. Run: node -e "require('fs').writeFileSync('b.bin',Buffer.from([0,1,2]))" ; git add . ; git commit -m base.
3. Run: git checkout -b side. In Files change lines 2 and 9 of c.txt to 'side 2' and 'side 9' and gone.txt to 'side'; save. Run: node -e "require('fs').writeFileSync('b.bin',Buffer.from([0,9,9]))" ; git commit -am side ; git checkout main.
4. Change lines 2 and 9 of c.txt to 'main 2' and 'main 9' and save. Run: node -e "require('fs').writeFileSync('b.bin',Buffer.from([0,7,7]))" ; git rm gone.txt ; git commit -am main ; git merge side. Check git says there are conflicts.
5. Open the Git tab and press Refresh; check the group 'Conflicts' with the three files, and 'A merge is in progress: finish it or abort it in a terminal.' Check the branch chip says 'merging'.
6. Open the branch switcher; check 'A merge is in progress on main', that switching and creating are off with the reason, and that 'Open Git › Changes' goes there.
7. Type a commit message and press Commit; check it is refused in plain words because of the conflicts, and the message is kept.
8. Open c.txt; check 'Resolve c.txt', '0 of 2 conflicts resolved' and the help line. Choose one side for the first conflict; check '1 of 2 conflicts resolved' and that the file on disk still has its markers. Choose both sides, or the other, for the second; check 'Written to c.txt.' and the text in Files.
9. Press 'Mark as resolved'; check 'c.txt is staged as resolved.' and that it leaves 'Conflicts' for 'Staged'.
10. Open b.bin; check 'b.bin is a binary file: resolve it in a terminal or an editor.' Open gone.txt; check it says it is deleted on one side, or offers what can be done; no blank view.
11. Put markers back: in the Terminal run git checkout -m c.txt, refresh, and press 'Mark as resolved' (or Stage) without choosing; check '… still has conflict markers.' and that it is not staged.
12. In the Terminal run: git merge --abort. Press Refresh; check the merge note, the 'Conflicts' group and the chip's 'merging' all go and the switcher works again.
13. Run: git checkout side ; git rebase main. Press Refresh; check the chip says 'rebasing' with its step, and the switcher shows how many commits are applied. Run: git rebase --abort ; Refresh; check it is back to normal.
14. Look at the conflict page at about 400px wide (it fills the window, with 'Back to Changes') and use its choices with the keyboard: after a choice the focus is on its Undo, after Undo on the first choice; resize back.
15. Read the browser logs for errors. On Home delete the workspace with its folder; stop the Runner run.
## Expected
Every conflict is listed and named; the file is written only once every conflict is chosen, with exactly the sides chosen; a file with markers is never staged as resolved; what cannot be resolved here says where to do it; switching and committing are refused with a reason during the merge; everything clears after an abort; no unexpected error is logged.
