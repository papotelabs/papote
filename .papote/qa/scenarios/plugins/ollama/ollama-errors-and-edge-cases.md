---
name: Ollama – errors and edge cases
script: worktree-preview
tags: [plugin, provider, ollama, unhappy]
proposedBy: agent
---
## Goal
Check the Ollama plugin when the server is not running, something else answers on its port, the sandbox refuses the address, the model lists fail, and no model is pulled or loaded.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Ollama tab.
2. With the Ollama server stopped (if it runs on this machine, do not stop it; say the state cannot be reached and go on), check 'Server' reads 'Not running' with 'Ollama is not running.' and the 'ollama serve' hint; check 'Local models' and 'Loaded now' show a clear message or nothing, never a blank tab or an endless 'Reading…'.
3. Press 'Refresh' several times quickly; check no duplicate rows or stuck 'Reading…' remain.
4. In the Dashboard, add the 'Ollama' panel while Ollama is not running; check it shows the down state and no crash; remove it.
5. If a different server answers at 127.0.0.1:11434 (unlikely; skip otherwise), check 'Not Ollama' with 'Something answered at http://127.0.0.1:11434, but not as Ollama does: …'.
6. If the permission for http://127.0.0.1:11434 is revoked in Settings › Marketplace › Ollama, check 'Blocked' with 'Papote's sandbox refused to reach …: …'; grant it back as it was.
7. If Ollama runs with no model, check 'No model yet' and 'No model is loaded.'; check a failed list shows 'Could not read the local models: …' or 'Could not read the models loaded now: …', not a blank section.
8. Start a new conversation and look for Ollama in the model picker; if it is not offered (not a provider yet), check nothing suggests it works; if it is, pick it WITHOUT sending and check a clear 'not set up' message.
9. Reload during 'Reading…'; check the tab comes back with no half-state.
10. Read the browser logs for errors; stop the Runner run.
## Expected
A stopped server, a foreign server, a refused address and failing lists each show their clear message and a safe state; no crash, blank view or hang; no message is sent.
