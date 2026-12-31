---
name: Git – errors and edge cases
script: worktree-preview
tags: [plugin, git, unhappy]
proposedBy: agent
---
## Goal
Check that the Git tab and branch switcher fail safely: a folder that is not a repository, no author, no upstream, a filter with no match, and a reload mid-action.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Git tab.
2. Create a new workspace (or open one) whose folder is NOT a git repository (an empty folder). Open its Git tab; check it says 'This folder is not a Git repository' with the hint to run git init in a terminal then Refresh, and is not blank and shows no crash. Check the Security tab is absent or says so.
3. In that workspace, open the branch switcher in the top bar; check it shows 'No repository' (or a clear state) and does not break the top bar.
4. Back in the repository workspace's Git tab, create 'qa-tmp.txt' with Files, Refresh and stage it. Leave the commit message empty and check Commit is disabled or refused with a clear message. Never press Commit with a message: this scenario must never create a commit. Open the Git plugin's settings and check the Commit author name and Commit author email fields show with their help text.
5. Type 'zzzz' in 'Filter by path'; check 'No changed file matches “zzzz”.' and that clearing the filter restores the list.
6. Stage qa-tmp.txt then reload the page in the middle (before unstaging); check the Git tab comes back with the file still in 'Staged' and no blank view or error.
7. Unstage the file, delete qa-tmp.txt from Files, Refresh; check Changes is clean again.
8. Open the branch switcher; check Push and Pull are greyed with a one-line reason (for example 'Nothing to push', 'no remote', or 'no upstream') rather than failing when pressed; try pressing a greyed one and check nothing runs.
9. Open a diff of a binary or very large changed file if one exists; check the clear message ('is a binary file: no text diff' or 'is larger than … KB') instead of a broken diff.
10. Read the browser logs for errors; stop the Runner run.
## Expected
A non-repository folder shows 'This folder is not a Git repository' with a hint, refusals say what to set in plain words, filters say when nothing matches, state survives a reload, greyed branch actions say why, nothing is committed or pushed, and no unexpected errors are logged.
