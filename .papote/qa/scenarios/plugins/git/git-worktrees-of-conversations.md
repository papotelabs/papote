---
name: Git worktrees of conversations
script: worktree-preview
tags: [plugin, git, files, worktrees, echo]
proposedBy: agent
---
## Goal
Check a conversation with its own working folder, with the demo provider (model echo): the folder selector, Git and Files on the worktree, See diff, the locked branch, and each way of ending it, a merge that conflicts included.
## Steps
1. Start worktree-preview and open its URL. On Home press 'New workspace', name it 'QA git worktrees', set Folder to the full path of a new empty folder outside any repository, start it with Files, Git and Terminal, press Create. Run Terminal commands in Git Bash. Never use a real project's workspace: this scenario merges and discards branches.
2. In the Terminal run: git init -b main ; git config user.name QA ; git config user.email qa@example.com. In Files create 'a.txt' with 'one' and save. Run: git add . ; git commit -m base. Check the top bar shows no folder selector yet.
3. Start a conversation with the demo provider, model echo; turn on 'Own working folder'; send 'hello'; wait for the reply and rename it 'QA tree one'. Do the same for 'QA tree two' and, without its own folder, 'QA plain'. Use no other model.
4. Check the folder selector appears beside the branch selector: it lists 'Main checkout' and both worktrees by their conversation's title, each 'clean'. It has no filter field with so few (one shows from 8 worktrees on).
5. Choose 'QA tree one'; check the banner 'You are viewing the worktree of …' in Git and 'Worktree …' with 'Back to the main checkout' in Files. Open the branch selector: check it is locked, says why, and that switching and creating are off.
6. In Files, still on that worktree, change a.txt to 'tree one' and create 'new.txt'; save. Press 'Back to the main checkout'; check a.txt reads 'one' there and new.txt is absent. Check the folder selector now says what changed in 'QA tree one'.
7. Right-click 'QA tree one' in the conversations list and choose 'See diff'; check the Review screen opens on that conversation's changes, uncommitted ones included. Choose 'See diff' on 'QA tree two' (nothing changed) and on 'QA plain'; check each says clearly what it shows or that there is nothing.
8. Right-click 'QA tree one' in the conversations list; check its ways to end, and that push and pull request say why they cannot work without a remote. Choose 'End and merge into the current branch'; check the dialog says what will happen and offers squash, rebase and merge commit; press Cancel and check nothing changed.
9. Do it again and confirm with squash; check the conversation ends, main has one new commit with a.txt and new.txt, and the worktree leaves the folder selector.
10. Conflict: on the worktree of 'QA tree two' change a.txt to 'tree two' and save. On the main checkout change a.txt to 'main again', save and commit it. End 'QA tree two' with a merge; check it is refused naming the conflict, that main is unchanged, the worktree keeps its text (its files may be committed on its own branch first), and the conversation is still open.
11. Choose 'End and discard' (red, no '…') on 'QA tree two'; check no dialog opens, the conversation ends at once, a toast says what was removed, how many uncommitted files went and, if commits went, how to get the branch back; check the worktree goes and main is unchanged.
12. Make a third conversation with its own folder and change nothing; check its End menu reads 'End and clean up', not in red. Look at its worktree in Git, then end it from the list; check Git says 'The worktree … is gone' and shows the main checkout. On a fourth one, open the End menu, and while it reads 'End and clean up' write a file in its worktree from the Terminal, then choose it; check nothing is deleted and a toast says there is unsaved work now.
13. Look at the folder selector at about 400px wide (it moves into the branch dropdown as 'Folder: …'); resize back.
14. Read the browser logs for errors. On Home delete the workspace with its folder; stop the Runner run.
## Expected
Git and Files always say which folder they show; editing a worktree never touches the main checkout; See diff shows that conversation's changes and no other's; each end does what its dialog said; a merge that conflicts changes nothing; discarding takes one click and says what went, and 'End and clean up' never deletes unsaved work; a worktree that is gone falls back to the main checkout with a word; no unexpected error is logged.
