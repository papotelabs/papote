// Builds the dice-faces' backend (a Rust crate in backend/) into the WebAssembly component that
// plugin.json names. Run by `pnpm build` in this folder.

import { buildBackend } from "@papote/plugin-common/build-backend";

buildBackend({ root: new URL("..", import.meta.url), name: "dice-faces", wasm: "papote_plugin_dice_faces.wasm", out: "dist/backend/dice-faces.wasm" });
