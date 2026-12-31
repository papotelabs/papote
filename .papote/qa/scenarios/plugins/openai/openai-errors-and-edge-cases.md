---
name: OpenAI – errors and edge cases
script: worktree-preview
tags: [plugin, provider, openai, unhappy]
proposedBy: agent
---
## Goal
Check the OpenAI plugin with no key, a made-up key, a locked secret store, an unreachable network and picking OpenAI while it is not set up, never leaking the key.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its OpenAI tab.
2. With no key saved, check 'Provider' reads 'Not configured', 'API key' reads 'No key found' with the 'Set OPENAI_API_KEY…' help, 'Models' shows Papote's built-in list and nothing crashes or hangs on 'Reading…'.
3. In Settings › Marketplace › OpenAI type the made-up value 'oai-QA-not-a-real-key-0000' in 'OpenAI API key' and save; check the field never shows it back. Press 'Refresh' in the tab; check 'Found in Papote's secret store' and 'The key typed in the OpenAI plugin's settings… Papote never shows it.'
4. In Settings › Providers & models press Detect for OpenAI; back in the tab press 'Refresh'; if the API refuses the key, check 'Refused by OpenAI: the key in Papote's secret store' with 'OpenAI refused the key typed in the OpenAI plugin's settings. Type a working one there, then press Refresh.' and 'Make a new key in your OpenAI account's API settings.'; if the list cannot be read, check 'OpenAI's model list could not be read: …. Papote's built-in list is shown.'
5. Check the made-up key appears nowhere in the page text, the Settings pages or the browser logs.
6. Start a new conversation and pick an OpenAI model with the invalid key; do NOT send; check the picker or composer gives a clear not-set-up or refused message; check the Codex provider is unaffected.
7. If the secret store can be locked in this preview, lock it and check 'Secret store locked' with 'OPENAI_API_KEY is not set and Papote's secret store is locked… Unlock it, then press Refresh.'; unlock it after.
8. Block the network if the preview allows it (or note it cannot be): press 'Refresh'; check 'Could not read the OpenAI provider's state: …' or the built-in-list note shows without a blank tab.
9. Remove the made-up key; press 'Refresh'; check 'No key found' returns.
10. Read the browser logs for errors (no key text in them); stop the Runner run.
## Expected
No key, a refused key, a locked store and no network each show their clear message and a safe state; no crash or hang; the made-up key is never displayed or logged; nothing is left set.
