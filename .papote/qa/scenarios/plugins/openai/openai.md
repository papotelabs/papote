---
name: OpenAI
script: worktree-preview
tags: [plugin, provider, openai]
proposedBy: agent
---
## Goal
Check the OpenAI plugin (API key provider, not Codex) without spending money: the provider and its models in Settings › Providers & models, the 'OpenAI API key' secret field, the OpenAI tab, its Dashboard panel and the model picker.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its OpenAI tab.
2. Open Settings › Providers & models; check an 'OpenAI' provider is listed with its state, models and tiers (Fast, Balanced, Best), separate from 'Codex'.
3. Open Settings › Marketplace › OpenAI; check the secret field 'OpenAI API key' shows its description (key from platform.openai.com, used when OPENAI_API_KEY is not set, kept in Papote's secret store, never in the settings file) and holds no visible value.
4. Open the 'OpenAI' tab; check the header 'OpenAI', the intro, 'Refresh', and the sections 'Provider', 'API key', 'Models', 'Tiers' and 'Service status'.
5. Check 'Provider' reads 'Available' or 'Not configured' with 'Not the default provider' or 'Runs new conversations'; with no key, 'API key' reads 'No key found' with 'Set OPENAI_API_KEY before starting Papote, or type the key in the OpenAI plugin's settings, then press Refresh.' (never enter a real key).
6. Check 'Models' shows the count, the source note, columns Model, Id, Input, Output and the prices note; check 'Tiers' lists Fast, Balanced, Best.
7. Check 'Service status' has the link 'status.openai.com' (do not follow it). Press 'Refresh'; check 'Detecting the providers again: this can take a few seconds.' then 'Detected <age>'.
8. Open the Dashboard tab and add the 'OpenAI' panel; check it shows the state, whether a key was found, the model count and 'Default model', and 'Open the OpenAI tab' opens the tab; remove the panel.
9. Start a new conversation and open its model picker; check OpenAI models are listed (or marked as not set up); send nothing.
10. Read the browser logs for errors; stop the Runner run.
## Expected
The provider, key field, tab and panel use the labels above; with no key the state is 'Not configured' / 'No key found' with the matching help; no message is sent; no error is logged; nothing is left changed.
