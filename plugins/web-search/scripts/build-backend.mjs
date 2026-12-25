// Builds the Web search plugin's backend (a Rust crate in backend/) into the WebAssembly component
// that plugin.json names. Run by `pnpm build` in this folder.

import { buildBackend } from "@papote/plugin-common/build-backend";

buildBackend({ root: new URL("..", import.meta.url), name: "web-search", wasm: "papote_plugin_web_search.wasm", out: "dist/backend/web-search.wasm" });
