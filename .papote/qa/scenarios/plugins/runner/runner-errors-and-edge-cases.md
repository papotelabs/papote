---
name: Runner – errors and edge cases
script: worktree-preview
tags: [plugin, runner, unhappy]
proposedBy: agent
---
## Goal
Check the Runner refuses bad input and unsafe states with clear messages: invalid or duplicate names, a missing program, a script that needs the person's OK, a hand-edited line, and a reload during a run.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Runner tab.
2. Press 'New script' and Save with Name and Command empty; check it is refused with a clear message and nothing is created.
3. Create 'qa-bad' with Command 'no-such-program-qa'; Save; press Start; check it fails with 'qa-bad did not start: …' or ends 'failed' with a readable reason, no crash and no endless 'running'.
4. Create a script 'QA-BAD' (same name, other case); check it is refused: 'a script already has that name (names are unique, ignoring case).'
5. Edit 'qa-bad': add a variable named 'PAPOTE_X'; check it is refused ('Names starting PAPOTE_ are refused') and add the same variable name twice to check 'The variable … is written twice.'; set a Folder of '..' and check it is refused. Cancel the form; check nothing changed.
6. With the Files tab edit .papote/runner/runner.json by hand: add a second script 'qa-hand' with command 'node -v'. Back in Runner, check 'qa-hand' shows 'Needs your OK' with 'It was not written in the Runner tab', and Start is not offered; press Start if present and check it is refused with 'it needs your OK first: choose Allow.'
7. Open 'qa-hand' and check the Command box shows the program and each argument; press Allow; check 'Allowed by you.' shows, then Start and check it succeeds with the version in the log.
8. Hand-edit qa-hand's command to 'node -p 1' in the file; check the Runner shows 'qa-hand changed: it needs your OK again'.
9. Start a long script (create 'qa-long' with 'node -e "setInterval(()=>console.log('tick'),1000)"') and, while it runs, reload the page; check it still shows 'running' and its log continues, then press Stop.
10. Select two scripts (ctrl-click) and check the bulk panel '2 scripts selected' and its Stop/Delete buttons only act on applicable scripts; press Delete…, then Cancel; check nothing is removed.
11. Delete 'qa-bad', 'qa-hand' and 'qa-long' (confirm each, 'Stop and delete' if running); check the list is back as it was and runner.json holds no 'qa-' script.
12. Read the browser logs for errors; stop the Runner run.
## Expected
Invalid input is refused with a clear message and writes nothing; a missing program ends as a readable failure; a script written outside the tab needs Allow before it starts and needs it again when changed; a run survives a reload; cancelled dialogs change nothing; no test script is left. No unexpected errors are logged.
