---
name: Mistral
script: worktree-preview
tags: [plugin, provider, mistral]
proposedBy: agent
---
## Goal
Check the Mistral plugin without spending money: the provider and its models in Settings › Providers & models, the 'Mistral API key' secret field, the Mistral tab (Provider, API key, Models, Tiers, Service status), its Dashboard panel and the model picker.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Mistral tab.
2. Open Settings › Providers & models; check a 'Mistral' provider is listed with its state and models, and its tiers (Fast, Balanced, Best).
3. Open Settings › Marketplace › Mistral; check the secret field 'Mistral API key' shows its description (key from console.mistral.ai, used when MISTRAL_API_KEY is not set, kept in Papote's secret store, never in the settings file) and holds no visible value.
4. Open the 'Mistral' tab; check the header 'Mistral', the intro, 'Refresh', and the sections 'Provider', 'API key', 'Models', 'Tiers' and 'Service status'.
5. Check 'Provider' reads 'Available' or 'Not configured' with 'Not the default provider' or 'Runs new conversations'; with no key, 'API key' reads 'No key found' with 'Set MISTRAL_API_KEY before starting Papote, or type the key in the Mistral plugin's settings, then press Refresh.' (never enter a real key).
6. Check 'Models' shows the count, the source note (Papote's built-in list or the API's list), columns Model, Id, Input, Output and the 'Prices in US dollars per million tokens…' note; check 'Tiers' lists Fast, Balanced, Best.
7. Check 'Service status' says 'Mistral's own page says whether its API is up. It opens in your browser.' with the link 'status.mistral.ai' (do not follow it). Press 'Refresh'; check 'Detecting the providers again: this can take a few seconds.' then 'Detected <age>'.
8. Open the Dashboard tab and add the 'Mistral' panel; check it shows the state, whether a key was found, the model count and 'Default model', and 'Open the Mistral tab' opens the tab; remove the panel.
9. Start a new conversation and open its model picker; check Mistral models are listed (or marked as not set up); send nothing.
10. Read the browser logs for errors; stop the Runner run.
## Expected
The provider, key field, tab and panel use the labels above; with no key the state is 'Not configured' / 'No key found' with the matching help; no message is sent; no error is logged; nothing is left changed.
