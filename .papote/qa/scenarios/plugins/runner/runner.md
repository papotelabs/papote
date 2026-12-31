---
name: Runner
script: worktree-preview
tags: [plugin, runner]
proposedBy: agent
---
## Goal
Check the Runner tab end to end: creating, editing, starting, stopping, restarting and deleting a script, its live log, and the History of past runs.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Runner tab.
2. Check the list 'Scripts of this workspace' shows (or 'No scripts yet' with its text) and the 'Kept in .papote/runner/runner.json, shared through git.' note.
3. Press 'New script'; check the form shows Name, Command, Folder, 'Runs in the agent's worktree' and Environment ('Add a variable').
4. Fill Name 'qa-echo', Command 'node -e "console.log('hello qa'); setTimeout(()=>{}, 600000)"', leave Folder empty; press Save; check it appears in the list as 'never run' and can start at once (no 'Needs your OK').
5. Press Start; check its state turns 'running' with a pid, and the Run view's log shows 'hello qa' (use the log's find and follow controls).
6. Press Restart; check it ends and starts again with a new run id, then press Stop; check the state turns 'stopped'.
7. Open the History view; check the past runs table (Run, Started, Took, Exit, Started by 'you', Log), open one run and check its stored log reads 'hello qa'.
8. Press Edit on qa-echo, add the variable QA_X=1 and change the Command to 'node -e "console.log(process.env.QA_X); process.exit(3)"'; Save; Start it; check it ends 'failed' with 'exit code 3', the failure card 'qa-echo failed: exit code 3' and the last output lines '1' show.
9. In History press 'Delete log' on the oldest run; check the dialog 'Delete the log of run …?' and confirm; check it reads 'log removed' and the run stays listed.
10. Press Delete on qa-echo; check the dialog 'Delete qa-echo?' naming .papote/runner/runner.json; confirm; check it leaves the list.
11. Open Settings > Runner; check 'Runs at most', 'Runs kept', 'Log keep days', 'Log keep MiB' and 'Agents may start runs' show; change nothing.
12. Read the browser logs for errors; stop the Runner run.
## Expected
A script can be created, started, restarted, stopped, edited and deleted from the tab, its live and stored logs show what it printed, a failing run shows its exit code and last lines, History keeps the runs, and no script or run is left behind. No errors are logged.
