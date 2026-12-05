// Builds the TypeScript plugin's backend (a Rust crate in backend/) into the WebAssembly
// component that plugin.json names. Run by `pnpm build` in this folder.

import { buildBackend } from "@papote/plugin-common/build-backend";

buildBackend({ root: new URL("..", import.meta.url), name: "typescript", wasm: "papote_plugin_typescript.wasm", out: "dist/backend/typescript.wasm" });
