---
name: Git
script: worktree-preview
tags: [plugin, git]
proposedBy: agent
---
## Goal
Check the Git tab and the branch switcher: the Changes tree, diffs, staging and unstaging, the commit box's guards, the Review pane, and the branch dropdown. Nothing is committed or pushed.
## Steps
1. Start worktree-preview and open its URL. On Home press 'New workspace', name it 'QA git', set Folder to the full path of a new empty folder outside any repository, start it with Files, Git and Terminal, press Create. Run Terminal commands in Git Bash. Never use a real project's workspace. In the Terminal tab run one by one: git init -b main ; git config user.name QA ; git config user.email qa@example.com ; git commit --allow-empty -m base. Open the Git tab.
2. Check the top bar's branch switcher shows the branch name (with ↑/↓ counts if any) and the Git tab shows the Changes pane (and a Review pane next to it) without an error.
3. Press Refresh ('Read the repository again'); check the list is read again with no error toast.
4. With the Files tab, create a file 'qa-tmp.txt' with one line and save it; back in Git press Refresh; check it appears in the 'Untracked' group with the letter 'U'.
5. Click qa-tmp.txt; check its diff opens; switch the layout between 'Unified' and 'Split', change 'Whitespace' to 'Ignore all whitespace' and back; check 'Open in editor' is offered.
6. Type 'qa' in the 'Filter by path' field; check only matching files remain, then 'zzzz' shows 'No changed file matches “zzzz”.'; clear it.
7. Press 'Stage qa-tmp.txt'; check it moves to the 'Staged' group; press 'Unstage qa-tmp.txt'; check it goes back to 'Untracked'.
8. Right-click the file; check the menu shows 'Open diff' and 'Stage'; press Escape.
9. Stage it again; check the commit box 'Commit message' shows its placeholder 'Message (Ctrl+Enter to commit)' and 'Amend the last commit'. Do NOT commit: leave the message empty and check pressing Commit is refused or disabled with a clear message, and nothing is committed.
10. Unstage the file, then delete 'qa-tmp.txt' from the Files tab and press Refresh; check it leaves Changes and, if nothing else changed, 'No changes' / 'Nothing to commit' shows.
11. Open the branch switcher in the top bar; check the 'Filter branches' field, 'Local branches', and that 'Fetch', 'Pull' and 'Push' are shown, with the ones that cannot run greyed and a line saying why. Type a name that matches nothing and check 'No branch matches “…”.'; press Escape. Do NOT switch, create, fetch, pull or push.
12. Press 'Create branch from here…', check the form 'New branch, from …' with 'New branch name' and 'Create and switch', then press Cancel; check no branch was made.
13. Open the Review pane; check it lists the branch's changes or says clearly that there is nothing to review, with no blank view.
14. Open Settings > Marketplace > Git (or the plugin's settings); check 'Git token', 'Commit author name', 'Commit author email', 'Diff whitespace' and 'Commits listed' show; change nothing.
15. Read the browser logs for errors. On Home delete the workspace with its folder; stop the Runner run.
## Expected
The Git tab and branch switcher show the repository, a throwaway untracked file can be staged and unstaged, diffs switch layout, the commit box refuses an empty message, the branch dropdown opens and cancels safely, nothing is committed or pushed, the throwaway file is removed, and no errors are logged.
