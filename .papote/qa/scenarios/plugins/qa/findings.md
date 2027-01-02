---
name: Findings
script: worktree-preview
tags: [plugin, qa, findings]
proposedBy: agent
---
## Goal
Check the findings view: the table and its filters, a finding's detail and evidence, ignoring with a reason, restoring, fixing and marking fixed.
## Steps
1. Start worktree-preview and open its URL; open a workspace that has QA findings (the preview's copy of the Papote workspace has some); if none has any, report a blocker and stop.
2. Open the QA tab and press 'All findings (N)'; check the table's Title, Kind, Severity, State and Actions columns and that N matches the rows.
3. Filter by state (New, Fixing, Fixed); check the rows match; 'All states' brings them back.
4. Open a finding; check Expected, What happened, its steps and its evidence (screenshot opens with 'Open image', a log shows its text); press 'Copy steps' and check 'Copied'.
5. Press Ignore; try to confirm with no reason and check 'Give a reason to ignore this finding.'; pick the 'Works as intended' chip and confirm; check it leaves the table and 'Show ignored (1)' appears.
6. Press Show ignored; Restore the finding; check it comes back as it was.
7. With the demo provider (echo) as default, press Fix on one finding; check 'Started 1 fix conversation.', its state turns Fixing and 'Fixing in:' links the conversation.
8. Press Mark fixed on it; check its state turns Fixed. Then stop the fix conversation.
9. Read the browser logs for errors; stop the Runner run.
## Expected
Findings filter by state, show their full detail and evidence, can be ignored only with a reason, restored, sent to a fix conversation and marked fixed, with each change shown at once and no errors logged.
