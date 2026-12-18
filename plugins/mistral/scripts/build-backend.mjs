// Builds the Mistral plugin's backend (a Rust crate in backend/) into the WebAssembly component
// that plugin.json names. Run by `pnpm build` in this folder.

import { buildBackend } from "@papote/plugin-common/build-backend";

buildBackend({ root: new URL("..", import.meta.url), name: "mistral", wasm: "papote_plugin_mistral.wasm", out: "dist/backend/mistral.wasm" });
