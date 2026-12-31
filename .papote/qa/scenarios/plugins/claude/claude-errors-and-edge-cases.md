---
name: Claude – errors and edge cases
script: worktree-preview
tags: [plugin, provider, claude, unhappy]
proposedBy: agent
---
## Goal
Check the Claude plugin when the claude CLI is missing or signed out, a wrong program path is given, the network or status page is unreachable, and the refresh setting gets invalid values.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Claude tab.
2. If claude is not installed or signed out on this machine, check the 'Claude Code' section says 'Not found' with 'Install Claude Code, or give its path in Settings › Providers & models, then look again.', or 'Not signed in' with 'Run claude auth login in a terminal, then press Detect…'; if it is installed, note that this state cannot be reached and go on.
3. In Settings › Providers & models give the Claude Code provider a program path that does not exist ('C:/qa/no-such/claude.exe'), press Detect; back in the Claude tab press 'Look again'; check 'Not found' or 'Cannot be used' with 'Claude Code cannot be used: …' and no crash or endless wait. Restore the path.
4. In Settings › Marketplace › Claude set 'Refresh (minutes)' to 0, then 61, then 'abc'; check each is refused or clamped to 1–60 with a clear message and the saved value stays valid; set it back to 5.
5. Block the network if the preview allows it (or note it cannot be): press 'Refresh'; check 'Could not read Claude's status: …' shows, the 'Claude Code' section is still drawn and nothing blanks.
6. Start a new conversation and choose a Claude Code model while the CLI is missing or signed out; do NOT send; check a clear 'not set up' message and nothing is sent.
7. Press 'Look again' twice quickly; check no duplicate or stuck 'Looking for Claude Code again' text remains.
8. Reload during 'Reading…'; check the tab comes back with no half-state.
9. Read the browser logs for errors; stop the Runner run.
## Expected
Every failure (CLI missing, signed out, bad path, bad setting, no network) shows its clear message and a safe state; nothing crashes or hangs; settings are put back.
