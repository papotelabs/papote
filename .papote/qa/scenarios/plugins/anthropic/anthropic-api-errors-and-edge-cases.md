---
name: Anthropic API – errors and edge cases
script: worktree-preview
tags: [plugin, provider, anthropic, unhappy]
proposedBy: agent
---
## Goal
Check the Anthropic API plugin copes with no key, a made-up (invalid) key, an unreachable network and picking the provider while it is not set up, never leaking the key into the UI or logs.
## Steps
1. Start worktree-preview and open its URL; open a workspace, then Settings › Marketplace › Anthropic API and turn 'Show the tab' on.
2. With no key saved, open the 'Anthropic API' tab; check 'Provider' reads 'Not configured', 'Rate limits' says 'Shown once a key saved in Papote is accepted.', 'Models' is not an error, and nothing crashes or hangs on 'Reading…'.
3. In the 'Anthropic API key' field type a made-up value (the prefix 'sk-ant-' followed by 'QA-not-a-real-key-0000', as one word) and save; check the field never shows the value back (masked or 'set'), then in the tab press 'Refresh'; check 'Provider' reads 'Key refused' with 'The API refused the key saved in Papote: …. Save a valid key in the plugin's settings.' and 'Rate limits' stays empty or explained.
4. Check the made-up key appears nowhere on the page (read the page text and the Settings page), nor in the browser logs.
5. Open Settings › Providers & models, press Detect for 'Anthropic API'; check the provider says the key was refused (or not configured) with a clear message and no crash.
6. Start a new conversation, pick an 'Anthropic API' model in its picker and look at what the picker or composer says about the provider not being usable; do NOT send a message; check a clear 'not set up' / refused message, not a silent failure.
7. Clear the saved key (remove the secret); press 'Refresh'; check the state goes back to 'Not configured' and 'None' under 'Key used'.
8. Block the network if the preview allows it (or note it cannot be): press 'Refresh'; check 'Could not reach the Anthropic API: …' and 'Could not read the API's status: …' show without a blank tab.
9. Reload the page while the tab shows 'Reading…'; check the tab comes back and no half-state remains.
10. Set 'Show the tab' back to off and delete the made-up key.
11. Read the browser logs for errors (and check no key text in them); stop the Runner run.
## Expected
Each failure shows its clear message ('Not configured', 'Key refused', 'Could not reach the Anthropic API: …'); no crash or endless 'Reading…'; the made-up key is never displayed or logged; nothing is left set.
