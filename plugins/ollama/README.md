# Ollama plugin

Runs the Ollama server on this computer from Papote and manages its models, through its local API at `http://127.0.0.1:11434`. Conversations run on Ollama's models: Papote offers them in the model picker, under Ollama, once it has detected the providers (Settings › Agents & models › Providers, **Detect**).

The Ollama tab, shown by default after ComfyUI's:

- **Header**: Running, Starting or Not running; the address, the version, who started it and when it was read; **Refresh**, **Stop Ollama** (only for an Ollama Papote started) and **Add model**.
- **Not running**: **Start Ollama** runs `ollama serve` as a run of Papote's (the `ollama` program found on the person's PATH), followed until it answers, 30 seconds at most. An Ollama Papote started ends when Papote closes. One started outside Papote is shown with how to stop it, never stopped from here.
- **Models**: each model (`/api/tags`), its state (`/api/ps`: loaded, with its memory, GPU share and unload time; or on disk), size and age; **Load** (`/api/generate` with no prompt, `/api/embed` for an embedding model) and **Unload** (`keep_alive: 0`); in its menu **Update (download again)** and **Delete…** (`ollama rm`, after a confirmation that says "up to" the space freed, since layers another model shares stay).
- **Add model**: ollama.com's search page, read as untrusted text (at most 2 MiB, 50 results, every field cleaned and bounded); the chosen tag's size from its manifest on registry.ollama.ai (the sum of its layers); an exact-name field. Names are checked before any URL or argument is built from them. The dialog has two steps, since `ui-dialog` is at most `regular` wide: the search, with the exact name and its Download under the field and the results below; then the chosen model, its sizes and Download, with Back to results.
- **Downloads**: `ollama pull <name>` as a run of Papote's, its output read every second by the backend's timer, shown in the tab and in the status bar (a background activity), with Cancel. The download lives in the run, not in the tab: closing the tab or the plugin stopping for idleness does not stop it, and the backend follows it again from `download.json` in its data when it runs again. Papote closing ends it. A cancelled pull leaves Ollama's `sha256-…-partial` files in its models folder: a new pull of the same model resumes from them (`server/download.go`, `Prepare`), and Ollama deletes them when it next starts (`PruneLayers`, `server/images.go`), unless `OLLAMA_NOPRUNE` is set. The plugin deletes none of them; the tab says so after Cancel.

A Dashboard panel, Ollama, shows the essentials (up or down, the version, the models and those loaded now); it only reads.

Permissions: `network:http://127.0.0.1:11434`, `network:https://ollama.com`, `network:https://registry.ollama.ai`, `capability:run` and `capability:run.person` (the tab is marked `actsForPerson`: runs are started only from its buttons). It has no tool and reads no file.

Build with `pnpm build` (the views with esbuild, the backend for `wasm32-wasip2`); test with `pnpm test` (vitest, then `cargo test` on `backend/`). The tests use stand-ins for the shell, the core's runs and the network: none reaches ollama.com or a real Ollama.
