---
name: Git branches, fetch, pull and push
script: worktree-preview
tags: [plugin, git, branches, unhappy]
proposedBy: agent
---
## Goal
Check the branch switcher with a throwaway repository and a local remote: create, switch, filter, favorites, remote branches, Fetch and Pull, and each refusal: a bad name, a name taken, a switch that would overwrite, a push to a folder, a detached HEAD.
## Steps
1. Start worktree-preview and open its URL. On Home press 'New workspace', name it 'QA git branches', set Folder to the full path of a new empty folder outside any repository, start it with Files, Git and Terminal, press Create. Run Terminal commands in Git Bash. Never use a real project's workspace.
2. In the Terminal tab run, one by one: git init -b main ; git config user.name QA ; git config user.email qa@example.com ; git init --bare -b main remote.git. In Files create '.gitignore' with 'remote.git/' and 'other/' on two lines, and 'a.txt' with 'one'. In the Terminal run: git add . then git commit -m first.
3. Open the branch switcher; check 'main', Pull and Push greyed with 'this repository has no remote', and Fetch's 'no remote'. In the Git tab check the push button's words for no remote.
4. Press 'Create branch from here…', type 'bad name'; check the refusal 'That is not a valid branch name…' (or a disabled button saying so) and that the dialog stays. Type 'main'; check 'A branch of that name exists already.' Type 'feature/one' and press 'Create and switch'; check the chip reads 'feature/one' and a toast says so.
5. Change a.txt to 'two', save and commit it in the Git tab as 'two'. Switch to main from the dropdown; check 'Switched to main', and that Files shows 'one' again in a.txt.
6. Change a.txt to 'three' without committing, and switch to 'feature/one'; check 'Can't switch to feature/one', 'It would overwrite uncommitted changes:' with a.txt, 'Papote does not stash them for you', and that the branch and the text are unchanged. Put a.txt back to 'one'.
7. Star 'feature/one'; check it moves under 'Favorites' and stays after a reload; remove the star. Filter with 'feat', then 'zzzz': check 'No branch matches “zzzz”.'
8. In the Terminal run: git remote add origin ./remote.git. Press Refresh in Git; check 'Publish branch' is offered. Press it; check the refusal says Git pushes only to https remotes and to push in a terminal, and that nothing was pushed. In the Terminal run: git push -u origin main.
9. In the Terminal run one by one: git clone remote.git other ; git -C other config user.name QA ; git -C other config user.email qa@example.com ; git -C other commit --allow-empty -m remote1 ; git -C other push ; git -C other push origin HEAD:refs/heads/from-remote.
10. Press Fetch in the dropdown; check 'Fetched origin just now' names one new branch and main ↓1, and the chip shows ↓1. Press Pull; check 'Pulled 1 commit from origin/main (fast-forward)' and that ↓ goes. Press Pull again or read why it is greyed: 'Nothing to pull…'.
11. Under 'Remote branches' choose 'from-remote'; check a local branch tracking it is made and switched to. Switch back to main.
12. Diverge: run git -C other commit --allow-empty -m remote2 ; git -C other push origin main ; git commit --allow-empty -m local. Fetch; check ↑1 ↓1. Pull with fast-forward only; check a clear refusal and no change. Open 'Branch actions' (the chip's menu) and pull with 'Merge' or 'Rebase'; check the toast and the counts.
13. In the Terminal run: git checkout --detach. Check the chip shows the short hash and 'detached', and Pull and Push say why they are off. Switch back to main from the dropdown.
14. In the Terminal run: git remote set-url origin ./gone.git. Press Fetch; check 'Can't fetch origin' with a plain reason and no endless spinner.
15. Check the dropdown at about 400px wide and with the keyboard (arrows, Enter, Escape). Resize back. Read the browser logs for errors. On Home delete the workspace with its folder; stop the Runner run.
## Expected
The chip, the dropdown, the Git tab and git itself always agree; each refusal says why and what to do and changes nothing; no uncommitted text is lost; nothing is pushed to a local folder; Fetch and Pull count rightly; greyed actions say why; no unexpected error is logged.
