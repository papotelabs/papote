---
name: Files search and Go to file
script: worktree-preview
tags: [plugin, files, search, unhappy]
proposedBy: agent
---
## Goal
Check Search in all files with its options and its empty and invalid states, Go to file, Go to symbol, the command palette's file results, and going back and forward through the places visited.
## Steps
1. Start worktree-preview and open its URL. On Home press 'New workspace', name it 'QA files search', set Folder to the full path of a new empty folder outside any repository, start it with Files and Terminal, press Create. Run Terminal commands in Git Bash. Never use a real project's workspace.
2. In Files create and save 'src/one.js' (five lines, 'Needle' on line 2 and 'needle' on line 4), 'src/two.js' (one line 'const needle = 1;') and 'node_modules/skip.js' with 'needle'.
3. Press Ctrl+Shift+F; check the Search side opens with the focus in its field and the start text 'Results appear as you type. Excluded, .gitignored and binary files are skipped.'
4. Type 'needle'; check results come as you type, grouped by file, with the count '3 matches in 2 files' and nothing from node_modules. Click the result of line 4; check one.js opens on that line.
5. Open 'Search options', turn on 'Match case'; check 2 matches are left. Search 'NEEDLE'; check 'No match for “NEEDLE”' with 'Match case is on…' and 'Turn off Match case'; press it and check the matches come back.
6. Turn on 'Regular expression' and search '^const'; check only lines starting with const match. Type '('; check 'Not a valid regular expression: …' with 'Search as plain text'; press it and check the search runs as plain text.
7. Use 'Collapse all', then 'Search again' after adding 'needle' to a new saved file; check the new match shows. Press 'Clear the search'; check 'Recent searches' offers the earlier ones and that a click runs one.
8. Type quickly 'n', 'ne', 'nee', then replace it all by 'const'; check the results end on 'const' and never fall back to an earlier query.
9. Press Ctrl+P (or Ctrl+K, 'Go to file…'); type 'two'; check two.js is listed and Enter opens it. Press Ctrl+P, type 'one.js:4'; check it opens on line 4. Type 'zzzzqqq'; check 'No file matches.'; try 'one.js:9999' and check it opens without an error. Press Escape and check the dialog closes.
10. Press Ctrl+T (or Ctrl+K, 'Go to symbol in workspace…'); check 'Go to symbol in workspace' opens with its hint; type 'zzzz'; check 'No symbol matches.' (or that no plugin answers) in plain words, then Escape.
11. Open Ctrl+K and type 'two'; check Files lists two.js and offers to search the text; choose the text search and check it opens in the Search side.
12. Visit one.js line 4, then two.js, then press Alt+Left and Alt+Right; check each goes to the place visited, with the right line.
13. Delete src/two.js while its result is listed, then click the result; check it says the file is no longer there, leaves the list or offers 'Search again', and shows no blank view.
14. Look at the Search side at about 400px wide; check it fills the window, the field, options and results are usable, a result opens its file alone with 'Back to Search', and going back keeps the results and the focus on the one opened. Resize back.
15. Read the browser logs for errors. On Home delete the workspace with its folder; stop the Runner run.
## Expected
Counts and lines are exact; options apply at once; an empty, invalid or stale search says so in plain words with a way on; the last thing typed always wins; each shortcut opens its dialog and Escape closes it; Back and Forward follow the places visited; no unexpected error is logged.
