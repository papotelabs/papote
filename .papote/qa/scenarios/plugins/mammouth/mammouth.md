---
name: Mammouth
script: worktree-preview
tags: [plugin, provider, mammouth]
proposedBy: agent
---
## Goal
Check the Mammouth plugin without spending money: the provider and its models in Settings › Providers & models, the 'Mammouth API key' secret field, the Mammouth tab (Provider, API key, Models, Tiers), its Dashboard panel and the model picker.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Mammouth tab.
2. Open Settings › Providers & models; check a 'Mammouth' provider is listed with its state and models, and that tiers (Fast, Balanced, Best) can be chosen.
3. Open Settings › Marketplace › Mammouth; check the secret field 'Mammouth API key' shows its description (key from mammouth.ai/app/account/settings/api, API credits separate from the chat subscription, MAMMOUTH_API_KEY first, kept in Papote's secret store) and holds no visible value.
4. Open the 'Mammouth' tab; check the header 'Mammouth', the intro 'Papote's Mammouth provider as it last detected it…', 'Refresh', and the sections 'Provider', 'API key', 'Models' and 'Tiers'.
5. Check 'Provider' reads 'Available' or 'Not configured' with 'Not the default provider' or 'Runs new conversations'; with no key, 'API key' reads 'No key found' with 'Set MAMMOUTH_API_KEY before starting Papote, or type the key in the Mammouth plugin's settings, then press Refresh.' and 'Get a key in your Mammouth account's API settings.' (never enter a real key).
6. Check 'Models' shows the count ('<n> models'), the note 'from Papote's built-in list' or 'as Mammouth's API listed them', the columns Model, Id, Input, Output and 'Not known' for unpriced models, and the prices note 'Prices in US dollars per million tokens…'; check 'Tiers' lists Fast, Balanced, Best with a model and 'You' / 'Papote's default'.
7. Press 'Refresh'; check 'Detecting the providers again: this can take a few seconds.' then 'Detected <age>'. Check the link at the bottom opens Mammouth's API documentation (do not follow it).
8. Open the Dashboard tab and add the 'Mammouth' panel; check it shows the state, whether a key was found, the model count and 'Default model', and 'Open the Mammouth tab' opens the tab; remove the panel.
9. Start a new conversation and open its model picker; check Mammouth models are listed (or marked as not set up); send nothing.
10. Read the browser logs for errors; stop the Runner run.
## Expected
The provider, key field, tab and panel use the labels above; with no key the state is 'Not configured' / 'No key found' with the matching help; no message is sent; no error is logged; nothing is left changed.
