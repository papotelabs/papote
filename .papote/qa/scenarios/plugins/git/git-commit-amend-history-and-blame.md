---
name: Git commit, amend, history and blame
script: worktree-preview
tags: [plugin, git, commit, history]
proposedBy: agent
---
## Goal
Check the whole path from a folder with no repository to a history with several commits: git init, staging by file, folder and group, committing, the refusal without an author, amending, the History, a commit's page, Blame, and Git's marks in Files.
## Steps
1. Start worktree-preview and open its URL. On Home press 'New workspace', name it 'QA git commit', set Folder to the full path of a new empty folder outside any repository, start it with Files, Git and Terminal, press Create. Run Terminal commands in Git Bash. Never use a real project's workspace: this scenario commits.
2. Open the Git tab; check 'This folder is not a Git repository' with the hint to run git init. In the Terminal tab run 'git init -b main'; back in Git press Refresh; check 'main · no commits yet', 'No commits yet.' and no error.
3. In Files create and save 'src/a.txt' and 'src/b.txt' (three lines each) and 'readme.md'. In Git press Refresh; check the three files under 'Untracked' with their count. Stage the folder 'src' with its button, then unstage it, then use 'Stage all changes' from the right-click menu.
4. With nothing typed in 'Commit message', check Commit is off or refused. Type 'First commit' and press Commit. If Git has no author, check the message under the box: 'Git does not know who is committing: set Commit author name and Commit author email…', and that the typed message and the staged files are kept.
5. In the Git plugin's settings set 'Commit author name' to 'QA' and 'Commit author email' to 'qa@example.com'. Back in Git press Ctrl+Enter in the message field; check 'Committed …', the message field is emptied and Changes is empty ('Nothing to commit…').
6. Change line 2 of src/a.txt, save, and delete src/b.txt from Files. In Git check a.txt shows M, '+1 −1' and b.txt shows D. Open both diffs; check the text, the sides and 'Unified' and 'Split'.
7. Stage a.txt, then change its line 3 and save; check a.txt is both in 'Staged' and in 'Changes', and that the diff's side switch ('Staged', 'Not staged') shows the right line in each.
8. Commit the staged part as 'Second commit'; check only line 2 went in. Stage the rest, tick 'Amend the last commit'; check what the message field shows; commit; check 'Amended: now …' and that History still has two commits.
9. In the Git overview read 'History': newest first, with message and date (the author too once the page is wide, for instance with the conversations closed). Open 'Second commit'; check 'Commit …', its files and diffs; open the first one and check 'The repository's first commit: every file is new.' Go back with 'History' or Back.
10. On a.txt's diff press Blame (change a line first if it has no diff); check each line names its commit, and 'Not committed yet.' for a line just saved. Ask Blame of an untracked file if offered; check a plain message.
11. In Files open src/a.txt; check the gutter marks for blame and changed lines, and the letters and colours in the tree (M, U). Turn off 'Colours in the Files tree' in the Git settings, refresh the tree, check they go; turn it on again.
12. Filter Changes by path, with a match and with none; select several files with Shift or Ctrl and check the menu reads 'Stage 2 files'. Turn 'Compact folders' off and on in 'Tree options'.
13. At about 400px wide check Changes and the page take turns: a file chosen in Changes shows its diff alone, 'Back to Changes' returns with the focus on its row, and the overview with its History can be reached with no file open; resize back. Reload the page on a commit's page; check it comes back to the same commit.
14. Read the browser logs for errors. Reset the Git settings changed; on Home delete the workspace with its folder; stop the Runner run.
## Expected
Each state (no repository, no commit, clean, changed, partly staged) is said clearly; only what is staged is committed; a refused commit keeps the message and the staged files and says what to set; amending replaces the last commit; History, commit page and Blame tell the truth; no unexpected error is logged.
