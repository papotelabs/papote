---
name: Ollama
script: worktree-preview
tags: [plugin, provider, ollama]
proposedBy: agent
---
## Goal
Check the Ollama plugin (a status page, not a conversation provider yet): the Ollama tab with its Server, Local models and Loaded now sections, and its Dashboard panel; no message is sent.
## Steps
1. Start worktree-preview and open its URL; open a workspace and its Ollama tab.
2. Open Settings › Providers & models; note whether Ollama is listed as a provider (the plugin says Papote does not run conversations on Ollama yet) and check nothing is broken either way.
3. Open Settings › Marketplace › Ollama; check it lists the network permission for http://127.0.0.1:11434 and no setting or secret field.
4. Open the 'Ollama' tab; check the header 'Ollama', the intro 'The Ollama server on this computer…', the 'Refresh' button and the sections 'Server', 'Local models' and 'Loaded now'.
5. In 'Server', check 'Running' with 'Address' http://127.0.0.1:11434 and 'Version', or 'Not running' with 'Ollama is not running.' and 'Open the Ollama app, or run ollama serve in a terminal. Papote looks for it at http://127.0.0.1:11434.' Press 'Refresh'; check 'Reading…' then 'Read at <time>'.
6. If Ollama runs: check 'Local models' shows the table 'The models on this computer' (Model, Parameters, Quantization, Size, Modified) and the total '<n> models · <size> on disk', or 'No model yet' with 'Pull one in a terminal, for instance ollama pull llama3.2.'; check 'Loaded now' shows Memory, Processor, Unloads or 'No model is loaded. Ollama loads one when a program asks it for an answer.' Do not load a model.
7. Open the Dashboard tab and add the 'Ollama' panel; check it shows up or down, the version, 'Models' and 'Loaded now' ('None' when none), and 'Open the Ollama tab' opens the tab; remove the panel.
8. Start a new conversation and open its model picker; check what it lists for Ollama (nothing, or models) and that no message is sent.
9. Read the browser logs for errors; stop the Runner run.
## Expected
The tab and panel match the real Ollama state with the exact labels; the 'Not running' state gives its help; nothing is sent; no error is logged; nothing is left changed.
