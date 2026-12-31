---
name: Codex
script: worktree-preview
tags: [plugin, provider, codex]
proposedBy: agent
---
## Goal
Check the Codex plugin without sending any turn: the Codex provider and its models in Settings › Providers & models, the 'Refresh (minutes)' setting, the Codex tab (CLI, usage limits, service status), its Dashboard panel and the model picker.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Codex tab.
2. Open Settings › Providers & models; check a Codex provider is listed with its state and models.
3. Open Settings › Marketplace › Codex; check the setting 'Refresh (minutes)' (default 5, 1 to 60) and the optional program permission for 'codex' with 'Detect again'.
4. Open the 'Codex' tab; check the header 'Codex', the intro, 'Refresh', 'Look again' and the sections 'Codex CLI', 'Usage limits' and 'Service status'.
5. In 'Codex CLI', check 'Found' with Version and Program, or 'Not found' with 'No codex program was found for this plugin. Install the Codex CLI, use Detect again in Settings › Marketplace › Codex, then look again.'. Check 'Signed in with' and 'Plan' read 'Not read by this plugin' / 'Not reported by the Codex CLI'. Press 'Look again'; check 'Running codex --version again…' then a result.
6. Check 'Usage limits' says the Codex CLI does not report your plan or usage limits and mentions 'codex login status' and '/status'; check 'Service status' shows 'status.openai.com' with 'All systems operational' or incidents.
7. Press 'Refresh'; check 'Reading…' then 'Status read at <time>'.
8. Open the Dashboard tab and add the 'Codex' panel; check it shows the services that are not operational and the CLI's version or 'The Codex CLI is not found.', and 'Usage limits: not reported by the Codex CLI.'; remove the panel.
9. Start a new conversation and open its model picker; check Codex models are listed (or marked unavailable when the CLI is missing); send nothing.
10. Read the browser logs for errors; stop the Runner run.
## Expected
The provider, setting, tab and panel use the labels above and reflect whether `codex` is found; no turn is sent; no error is logged; nothing is left changed.
