---
name: Gemini – errors and edge cases
script: worktree-preview
tags: [plugin, provider, gemini, unhappy]
proposedBy: agent
---
## Goal
Check the Gemini plugin when the gemini CLI is not installed or signed out, ~/.gemini is missing or unreadable, the program permission is refused, the network is unreachable and the refresh setting is invalid.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Gemini tab.
2. If gemini is not installed, check 'Gemini CLI' reads 'Not found' with the install hint 'npm install -g @google/gemini-cli' and that 'Look again' keeps the same message without an error; if it is installed, say so.
3. If ~/.gemini is missing or no method is chosen, check 'Sign-in' says 'No method chosen' with 'settings.json chooses no sign-in method. Run gemini in a terminal once to choose one…' (or 'Not signed in' with 'A Google account is chosen but no sign-in is cached…'); nothing crashes.
4. In Settings › Marketplace › Gemini, if the optional 'program:gemini' permission is shown, revoke it; press 'Look again'; check a clear reason shows ('Version not read' or 'The version could not be read: …'). Grant it back as it was.
5. Set 'Refresh (minutes)' to 0, 61 and 'abc'; check each is refused or clamped to 1–60 with a clear message; set it back to 5.
6. Block the network if the preview allows it (or note it cannot be): press 'Refresh'; check 'Could not read Google's status: …' shows and 'Sign-in' still draws.
7. Start a new conversation and pick a Gemini model while the CLI is missing or signed out; do NOT send; check a clear 'not set up' message and nothing sent.
8. Check the page text and logs never show a key value or the contents of oauth_creds.json / .env (names of variables only).
9. Reload during 'Reading…'; check the tab comes back with no half-state.
10. Read the browser logs for errors; stop the Runner run.
## Expected
Missing CLI, missing or odd ~/.gemini, refused permission, bad setting and no network each show their clear message and a safe state; no crash or hang; no key or credential content is shown or logged.
