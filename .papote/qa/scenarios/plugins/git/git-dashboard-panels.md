---
name: Git Dashboard panels
script: worktree-preview
tags: [plugin, git, dashboard, unhappy]
proposedBy: agent
---
## Goal
Check the three panels Git lends to the Dashboard (Branch, Pull requests, Worktrees) with no repository, an empty one, changes, no GitHub remote, and a GitHub remote without a token.
## Steps
1. Start worktree-preview and open its URL. On Home press 'New workspace', name it 'QA git panels', set Folder to the full path of a new empty folder outside any repository, start it with Dashboard, Files, Git and Terminal, press Create. Run Terminal commands in Git Bash. Never use a real project's workspace, and never type a real token.
2. On the Dashboard add the panels 'Branch', 'Pull requests' and 'Worktrees' of Git. With no repository yet, check each says why it shows nothing ('Branch not read', 'Worktrees not read'…) in plain words, not an endless spinner.
3. In the Terminal run: git init -b main. Go back to the Dashboard (refresh the panels if they offer it); check 'main · no commits yet', 'No commits yet' and 'No worktrees' with its sentence.
4. Run: git config user.name QA ; git config user.email qa@example.com. In Files create 'a.txt' and 'b.txt', save; run: git add a.txt. On the Dashboard check Branch says '1 staged' and the right untracked count (the .papote folder counts as one), and 'Not published'.
5. Commit a.txt in the Git tab, then add five more commits with: git commit --allow-empty -m n1 (then n2 to n5). Check Branch lists the last 5 commits, newest first, and 'Open Git' (or a click) goes to the Git tab.
6. Check Pull requests says 'No GitHub remote'. Run: git remote add origin https://github.com/papotelabs/papote.git ; refresh; check 'No Git token' with 'Set the Git token', and that the link opens the Git plugin's settings. Do not set one. If this copy of Papote already has a token, only check that the list, its checks and its threads are drawn.
7. Start a conversation with the demo provider, model echo, with 'Own working folder' on; send 'hello'. Check Worktrees lists it with its branch and 'clean'; open its folder from the panel; change a file there and check '1 uncommitted'.
8. Use 'Open the conversation' on the panel; check the right conversation opens.
9. Run: git checkout --detach. Check Branch says 'Detached at …'. Run: git checkout main.
10. Resize each panel to one column and to its widest; then the window to about 400px; check no text is cut by a neighbour. Check in the light and the dark theme.
11. Reload the page; check the three panels come back with the same facts. Remove one panel; check the others stay.
12. Read the browser logs for errors. End the conversation with 'End and discard'; on Home delete the workspace with its folder; stop the Runner run.
## Expected
Each panel tells the repository's true state, or why it cannot and what to do; its links lead where they say; it stays readable at every width and in both themes; nothing spins for ever; no unexpected error is logged.
