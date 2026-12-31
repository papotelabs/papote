---
name: Gemini
script: worktree-preview
tags: [plugin, provider, gemini]
proposedBy: agent
---
## Goal
Check the Gemini plugin without sending any turn: the Gemini provider and models in Settings › Providers & models, the 'Refresh (minutes)' setting, the Gemini tab (CLI, sign-in, quota, service status), its Dashboard panel and the model picker.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Gemini tab.
2. Open Settings › Providers & models; check a Gemini provider is listed with its state and models.
3. Open Settings › Marketplace › Gemini; check 'Refresh (minutes)' (default 5, 1 to 60), the optional 'program:gemini' permission and the read access to '~/.gemini'.
4. Open the 'Gemini' tab; check the header 'Gemini', the intro, 'Refresh', 'Look again' and the sections 'Gemini CLI', 'Sign-in', 'Quota' and 'Service status'.
5. In 'Gemini CLI', check 'Found' with Version, Program and Detected, or 'Not found' with 'Papote found no gemini program for this plugin. Install the Gemini CLI (npm install -g @google/gemini-cli), then press Detect again…'. Press 'Look again'; check 'Running gemini --version again…' then a result.
6. In 'Sign-in', check one of 'Signed in', 'Not signed in', 'Not checked', 'No method chosen' or 'settings.json unreadable' with its text, the 'Method' (Google account, Gemini API key, Vertex AI) and 'Set in ~/.gemini/.env' by variable name only; check the note 'No key's value is ever shown.'
7. Check 'Quota' says 'None reported'; check 'Service status' shows 'status.cloud.google.com', 'No open incident' or the open incidents and the scope note about Gemini Code Assist and the Vertex Gemini API.
8. Press 'Refresh'; check 'Reading…' then 'Status read at <time>'.
9. Open the Dashboard tab and add the 'Gemini' panel; check it shows 'Gemini CLI <version>' or 'The Gemini CLI is not found.' and 'Quota: none reported by the CLI'; remove the panel.
10. Start a new conversation and open its model picker; check Gemini models are listed (or marked unavailable); send nothing.
11. Read the browser logs for errors; stop the Runner run.
## Expected
The provider, setting, tab and panel use the labels above and match the real CLI and sign-in state; no key value is shown; no turn is sent; no error is logged; nothing is left changed.
