# Ollama plugin

Shows the state of the Ollama server on this computer, read from its local API at `http://127.0.0.1:11434`. Its Ollama tab has three sections: Server (running or not, the address, the version), Loaded now (`/api/ps`: each model's memory, its share on the GPU, when Ollama unloads it) and Local models (`/api/tags`: parameters, quantization, size, when it changed). A Dashboard panel, Ollama, shows the same in small.

It only shows Ollama's state: Papote does not run conversations on Ollama yet. Its one permission is `network:http://127.0.0.1:11434`; it reads no file, runs no program and has no tool. The views read again every 30 seconds while shown, and on Refresh.

Build with `pnpm build` (the views with esbuild, the backend for `wasm32-wasip2`); test with `pnpm test` (vitest, then `cargo test` on `backend/`).
