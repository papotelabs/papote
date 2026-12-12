// Builds the Mockups plugin's backend (a Rust crate in backend/) into the WebAssembly component
// that plugin.json names. Run by `pnpm build` in this folder. CARGO_TARGET_DIR is followed when set.

import { buildBackend } from "@papote/plugin-common/build-backend";

buildBackend({
  root: new URL("..", import.meta.url),
  name: "mockups",
  wasm: "papote_plugin_mockups.wasm",
  out: "dist/backend/mockups.wasm",
  followCargoTargetDir: true,
});
