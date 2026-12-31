---
name: Running a scenario
script: worktree-preview
tags: [plugin, qa, echo]
proposedBy: agent
---
## Goal
Check that Run and Run all start QA runs from the tab and that their state and results show, using the demo provider (echo) so no model is billed.
## Steps
1. Start worktree-preview and open its URL; open a workspace; in Settings make the demo provider (echo) the default for new conversations.
2. Open the QA tab; create a scenario 'Run test' with one step and Runner script 'worktree-preview'.
3. Select it and press Run; check 'Started 1 QA run.' shows and its row turns 'Running'.
4. In its Results, check the run shows (Starting, then its state) and 'Open conversation' opens the run's conversation.
5. Wait for the run to end (echo will not do real QA, so it may end failed or stopped); check the row and the Results show its final state and no endless spinner.
6. Press Run all (N); check its count matches the scenarios and the message names how many runs started and, when capped, how many remain.
7. Stop or close the runs it started; delete 'Run test'; set the default provider back.
8. Read the browser logs for errors; stop the Runner run.
## Expected
Run and Run all start runs, the list and Results follow each run's state to its end, the run's conversation opens, and no errors are logged.
