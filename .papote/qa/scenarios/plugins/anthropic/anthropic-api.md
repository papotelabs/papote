---
name: Anthropic API
script: worktree-preview
tags: [plugin, provider, anthropic]
proposedBy: agent
---
## Goal
Check the Anthropic API plugin without spending money: the provider and its models in Settings › Providers & models, the 'Anthropic API key' secret field, the 'Show the tab' setting and the tab it reveals, the Dashboard panel, and the model picker of a new conversation.
## Steps
1. Start worktree-preview and open its URL; open a workspace (the plugin needs the key and the 'Anthropic API' tab to be reachable from it).
2. Open Settings › Providers & models; check an 'Anthropic API' provider is listed with its state and its models (a built-in list when no key is set), and that it is distinct from 'Claude Code'.
3. Open the Anthropic API plugin's settings (Settings › Marketplace › Anthropic API); check the secret field 'Anthropic API key' shows its description (billed per token, kept in Papote's secret store, never in the settings file) and holds no visible key, and the switch 'Show the tab' is off.
4. Check no 'Anthropic API' tab shows in the workspace header yet. Turn 'Show the tab' on; check an 'Anthropic API' tab appears right after the 'Claude' tab.
5. Open the 'Anthropic API' tab; check the header 'Anthropic API', the intro, the 'Refresh' button, and the sections 'Provider', 'Rate limits', 'Models' and 'API status'.
6. Without a key, check 'Provider' reads 'Not configured', 'Key used' reads 'None', and the text 'No key is saved in Papote and ANTHROPIC_API_KEY is not set. Save one in the plugin's settings…' shows; check 'Rate limits' says 'Shown once a key saved in Papote is accepted.' (if a key is set in the environment instead, check 'Key from ANTHROPIC_API_KEY' and the note that the models and limits need a saved key). Do not enter a real key.
7. Check 'API status' shows 'status.claude.com' with 'All systems operational' or the open incidents, or 'Could not read the API's status: …' when offline; press 'Refresh' and check 'Reading…' then 'Read at <time>'.
8. Open the Dashboard tab, add the 'Anthropic API' panel; check it shows its state, 'Key: …', 'Set the key in the Anthropic API plugin's settings.' and the 'Open the Anthropic API tab' link, and the link opens the tab. Remove the panel.
9. Start a new conversation and open its model picker; check Anthropic API models are listed under 'Anthropic API' (or marked as not set up) without sending any message.
10. Set 'Show the tab' back to off and check the tab leaves the header.
11. Read the browser logs for errors; stop the Runner run.
## Expected
The provider, its models, the key field and the setting are shown with the exact labels; the tab and panel show 'Not configured' and the 'No key…' help when no key is set; no message is sent; no error is logged; the settings are put back.
