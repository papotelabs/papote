// Builds the Map's backend (a Rust crate in backend/) into the WebAssembly component that
// plugin.json names. Run by `pnpm build` in this folder.

import { buildBackend } from "@papote/plugin-common/build-backend";

buildBackend({ root: new URL("..", import.meta.url), name: "map", wasm: "papote_plugin_map.wasm", out: "dist/backend/map.wasm" });
