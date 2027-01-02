---
name: Ollama
script: worktree-preview
tags: [plugin, provider, ollama]
proposedBy: agent
---
## Goal
Check the Ollama plugin's tab (server state, models, Add model's catalogue) and its Dashboard panel against the Ollama of this computer, read only: never press Download, Update, Load, Unload, Stop Ollama, or the confirmation of Delete, since they act on the person's own Ollama.
## Steps
1. Start worktree-preview and open its URL; open a workspace, add the Ollama plugin if it is missing, and open its Ollama tab (shown by default).
2. Open Settings › Marketplace › Ollama; check it lists the network permissions for http://127.0.0.1:11434, https://ollama.com and https://registry.ollama.ai, and the two to start and stop runs.
3. In the tab's header, check 'Running' with the address, the version and who started it, and 'Refresh' and 'Add model'. When Ollama was not started from this workspace, check the notice that says so and that there is no 'Stop Ollama'. When it is not running, check 'Start Ollama' is offered and 'Add model' is disabled, do not press Start, and skip steps 4 to 8.
4. In 'Models', compare the rows with `ollama list`: name, size, 'Loaded' or 'On disk', 'Load' or 'Unload', and the total. Open a row's menu; check 'Update (download again)' and 'Delete…'; close it with Escape.
5. Press 'Add model' and search 'qwen3'; check the results, none chosen in advance, community models marked, and the exact-name field above them.
6. Choose 'qwen3'; check its description, its page, its sizes (those on this computer marked 'on disk') and the exact size of the chosen one, all visible at 1280 x 800. Press 'Back to results'; check the search and its results are kept.
7. Type 'qwen3:nosuchtag' as the exact name; check it says there is no such model and 'Download' is disabled. Close the dialog with Escape.
8. Open the Dashboard tab and add the 'Ollama' panel; check it shows up or down, the version, the models and those loaded now; remove the panel.
9. Read the browser logs for errors; stop the Runner run.
## Expected
The tab and the panel match the real Ollama; the catalogue answers, or says it could not be read and still takes an exact name; no error is logged; no model is downloaded, loaded, updated or deleted, and Ollama is left as it was.
