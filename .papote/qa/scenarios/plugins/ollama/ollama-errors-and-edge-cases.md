---
name: Ollama – errors and edge cases
script: worktree-preview
tags: [plugin, provider, ollama, unhappy]
proposedBy: agent
---
## Goal
Check the Ollama plugin when the server is not running, the sandbox refuses an address, the catalogue cannot be read or finds nothing, and no model is there. Never stop the person's Ollama, and never press Download, Update, Load, Unload, Stop Ollama or the confirmation of Delete.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Ollama tab.
2. If Ollama is not running (if it runs, do not stop it; say the state cannot be reached and go on), check the tab says so, offers 'Start Ollama', says an Ollama started from Papote stops when Papote closes, and holds 'Add model'. Do not press 'Start Ollama'; skip steps 4 to 6, which need 'Add model'.
3. Press 'Refresh' several times quickly; check no duplicate row and no endless loading remain.
4. In 'Add model', search a word with no match, such as 'zzqxnomodel'; check it says nothing was found, not that the catalogue failed.
5. In the exact-name field, type '../x' then 'a b'; check each is refused as a name and 'Download' is disabled.
6. Revoke the permission for https://ollama.com in Settings › Plugins › Ollama, search again, and check the catalogue says it could not be read, with 'Retry', while the exact-name field still works; grant it back as it was.
7. Revoke the permission for http://127.0.0.1:11434; check the tab says 'Blocked' with the reason; grant it back as it was.
8. If Ollama runs with no model, check 'No model yet' and a way to add one.
9. In the Dashboard, add the 'Ollama' panel; check it shows the same state as the tab and no crash; remove it.
10. Reload while the tab loads; check it comes back whole. Read the browser logs for errors; stop the Runner run.
## Expected
Each state has its own clear message and a safe way on; no crash, blank view or hang; the permissions are as they were; no model is changed and Ollama is left as it was.
