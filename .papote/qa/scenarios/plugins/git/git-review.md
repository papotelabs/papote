---
name: Git review
script: worktree-preview
tags: [plugin, git, review]
proposedBy: agent
---
## Goal
Check the Review pane and screen: choosing what to review, comparing two branches, moving file by file with the mouse and the keys, marking as viewed, the list's options, folded files, a file edited since viewed, and the empty and refused cases.
## Steps
1. Start worktree-preview and open its URL. On Home press 'New workspace', name it 'QA git review', set Folder to the full path of a new empty folder outside any repository, start it with Files, Git and Terminal, press Create. Run Terminal commands in Git Bash. Never use a real project's workspace.
2. Open the Git tab's Review pane before any repository exists; check it says so in plain words. In the Terminal run: git init -b main ; git config user.name QA ; git config user.email qa@example.com. Refresh the pane; check the state for no commits.
3. In Files create and save 'src/a.txt', 'src/b.txt', 'src/deep/c.txt' (five lines each) and 'move.txt' (ten lines). Run: git add . ; git commit -m base ; git checkout -b topic. Check the Review pane on a clean repository lists nothing to review, or says it.
4. Change a.txt and b.txt, delete src/deep/c.txt, create 'dist/out.js' and 'Cargo.lock' with a few lines, and save. Run: git mv move.txt moved.txt ; git add -f . ; git commit -m topic. Refresh the pane; check 'topic' is listed under the chip 'Branches', and the chips 'All', 'Conversations', 'Pull requests', 'Branches' filter the list. Check what it says of pull requests with no GitHub remote.
5. Open the review of 'topic'; check the header (main ← topic), '… files changed', '+' and '−' in all, and '0 of … files viewed'. Check dist/out.js, Cargo.lock and the pure rename are marked 'folded' with the reason; open one and press 'Load diff'.
6. Press 'Viewed' on the first file; check the progress bar and 'Viewed, next: …', and that the next file opens. Go through the rest with the keys: j and k move, v marks and goes on, n skips, / focuses the filter; check typing 'v' inside the filter types a letter and marks nothing.
7. Mark every file; check 'All … files viewed' with its summary. Unmark one from its row menu ('Mark as not viewed'); check the counts follow.
8. In 'List options' try Tree and Flat list, each 'Sort by', each 'Viewed files' choice, 'Compact folders', Expand all and Collapse all; check the list obeys. Use the chips 'Unviewed' and 'Edited', and a filter with no match: 'No file matches.'
9. Change a.txt again and commit it in the Terminal (git commit -am more); press 'Read the review again'; check a.txt is 'Edited' since viewed while the others stay viewed.
10. Reload the page; check the same review, file and marks come back. Go back to the list; check it is under 'Started' and the tab offers 'Continue'.
11. Use 'Compare two branches…': pick main and topic, then swap them, then main with main (check 'Nothing changed: there is nothing to review.'), then pick 'Uncommitted changes (main checkout)' after editing a file; check it shows. Filter the picker with 'zzzz'.
12. Run: git checkout --orphan lone ; git commit -m lone ; then compare main with lone; check 'The two branches have no common history.' Run: git checkout topic ; git branch -D lone ; press Refresh on that review; check 'A branch is not in this repository…' and no blank page.
13. Edit a file without committing; check 'Uncommitted changes' lists the main checkout with its count, and review it. Press 'Hide whitespace' on a whitespace-only change.
14. Look at the review at about 400px wide; check the list and the page take turns: choosing a review shows its page alone, 'Back to Review' returns to the list, 'Show the list of files' works, and the diff can be read. Resize back; check both show side by side again.
15. Read the browser logs for errors. On Home delete the workspace with its folder; stop the Runner run.
## Expected
The list shows what there is to review and says why when there is nothing; counts and progress are always exact; keys act only outside text fields; marks survive a reload and an edited file is flagged; folded files say why and can be opened; missing branches and unrelated histories are said plainly; nothing is written to the repository; no unexpected error is logged.
