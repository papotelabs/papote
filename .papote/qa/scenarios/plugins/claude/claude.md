---
name: Claude
script: worktree-preview
tags: [plugin, provider, claude]
proposedBy: agent
---
## Goal
Check the Claude (Claude Code) plugin without sending any turn: the 'Claude Code' provider and models in Settings › Providers & models, the 'Refresh (minutes)' setting, the Claude tab, its Dashboard panel and the model picker.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Claude tab.
2. Open Settings › Providers & models; check a 'Claude Code' provider is listed with its state and models, separate from 'Anthropic API'.
3. Open Settings › Marketplace › Claude; check the setting 'Refresh (minutes)' (default 5, between 1 and 60) shows its description.
4. Open the 'Claude' tab; check the header 'Claude', the intro, 'Refresh', 'Look again' and the sections 'Claude Code', 'Plan quota' and 'Service status'.
5. In 'Claude Code', check it reads 'Found' (with Version, Program, Plan, Signed in with, Account, Detected) or 'Not found' with 'Papote's Claude Code provider found no claude program on this computer…', or 'Not signed in' with 'Run claude auth login in a terminal, then press Detect…'. Press 'Look again'; check 'Looking for Claude Code again: this takes up to 10 seconds.' then a result.
6. Check 'Plan quota' shows 'No Claude Code turn yet: the quota shows after your first one.' when none was made (do not make one); check 'Service status' shows 'status.claude.com' and 'All systems operational' or the open incidents; the footer says 'asked every 5 minutes'.
7. Press 'Refresh'; check 'Reading…' then 'Status read at <time>'.
8. Open the Dashboard tab and add the 'Claude' panel; check it shows the services that are not operational and the quota windows, or a clean state, and the link to the Claude tab; remove the panel.
9. Start a new conversation and open its model picker; check Claude Code models are listed (or marked as unavailable when not found / signed out); send nothing.
10. Read the browser logs for errors; stop the Runner run.
## Expected
The provider, setting, tab and panel use the labels above and reflect the real CLI state (found, not found or signed out) with the matching help; no turn is sent; no error is logged; nothing is left changed.
