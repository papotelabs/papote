// Builds the Calendar's backend (a Rust crate in backend/) into the WebAssembly component that
// plugin.json names. Run by `pnpm build` in this folder.

import { buildBackend } from "@papote/plugin-common/build-backend";

buildBackend({ root: new URL("..", import.meta.url), name: "calendar", wasm: "papote_plugin_calendar.wasm", out: "dist/backend/calendar.wasm" });
