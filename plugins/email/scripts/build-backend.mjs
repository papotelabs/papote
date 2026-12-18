// Builds the Email plugin's backend (a Rust crate in backend/) into the WebAssembly component
// that plugin.json names. Run by `pnpm build` in this folder.

import { buildBackend } from "@papote/plugin-common/build-backend";

buildBackend({ root: new URL("..", import.meta.url), name: "email", wasm: "papote_plugin_email.wasm", out: "dist/backend/email.wasm" });
