// Builds the Docker plugin's backend (a Rust crate in backend/) into the WebAssembly component
// that plugin.json names. Run by `pnpm build` in this folder.

import { buildBackend } from "@papote/plugin-common/build-backend";

buildBackend({ root: new URL("..", import.meta.url), name: "docker", wasm: "papote_plugin_docker.wasm", out: "dist/backend/docker.wasm" });
