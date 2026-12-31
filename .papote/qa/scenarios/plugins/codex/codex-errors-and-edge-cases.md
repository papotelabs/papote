---
name: Codex – errors and edge cases
script: worktree-preview
tags: [plugin, provider, codex, unhappy]
proposedBy: agent
---
## Goal
Check the Codex plugin when the codex CLI is not installed or not logged in, its program permission is not granted, the network is unreachable, and the refresh setting is invalid.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Codex tab.
2. If codex is not installed on this machine, check 'Codex CLI' reads 'Not found' with 'The Codex CLI is not found.' / 'No codex program was found for this plugin. Install the Codex CLI…' and that 'Look again' returns the same without an error; if it is installed, say this state cannot be reached.
3. If codex is installed but not logged in, check Settings › Providers & models says it is not signed in and the tab says 'The Codex CLI is not signed in: Papote's Codex provider will not answer until it is.' with 'Run codex login in a terminal, then press Detect…'.
4. In Settings › Marketplace › Codex, if the optional 'program:codex' permission is shown, deny or revoke it; press 'Look again'; check a clear reason (program not granted) shows and nothing crashes. Grant it back as it was.
5. Set 'Refresh (minutes)' to 0, 61 and 'abc'; check each is refused or clamped to 1–60 with a clear message; set it back to 5.
6. Block the network if the preview allows it (or note it cannot be): press 'Refresh'; check 'Could not read OpenAI's status: …' shows and the 'Codex CLI' section still draws.
7. Start a new conversation and pick a Codex model while the CLI is missing or signed out; do NOT send; check a clear 'not set up' message, nothing sent.
8. Press 'Look again' twice quickly; check no stuck 'Running codex --version again…' text remains.
9. Check the page text and logs never show tokens or the contents of ~/.codex/auth.json.
10. Read the browser logs for errors; stop the Runner run.
## Expected
Missing CLI, signed-out CLI, refused permission, bad setting and no network each give a clear message and a safe state; nothing crashes or hangs; no token or auth file content is shown or logged.
