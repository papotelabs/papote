// Builds Monitor's native backend (the Rust crate in backend/) and copies the program to the
// path plugin.json's `backend` runs: dist/backend/papote-plugin-monitor(.exe). Run by
// `pnpm build` in this folder. @papote/plugin-common's buildBackend builds wasm components
// only, so this native build is the plugin's own.

import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, statSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const root = fileURLToPath(new URL("..", import.meta.url));
const manifest = join(root, "backend", "Cargo.toml");
const program = process.platform === "win32" ? "papote-plugin-monitor.exe" : "papote-plugin-monitor";
const output = join(root, "dist", "backend", program);

/** @param {string} message */
function fail(message) {
  console.error(`monitor: ${message}`);
  process.exit(1);
}

const pluginVersion = JSON.parse(readFileSync(join(root, "plugin.json"), "utf8")).version;
const crateVersion = /^\[package\][^[]*?^version\s*=\s*"([^"]*)"/m.exec(readFileSync(manifest, "utf8"))?.[1];
if (crateVersion !== pluginVersion) {
  fail(`version mismatch: plugin.json says ${JSON.stringify(pluginVersion)} but backend/Cargo.toml says ${JSON.stringify(crateVersion)}; make them equal`);
}

const cargo = spawnSync("cargo", ["build", "--release", "--message-format=json-render-diagnostics", "--manifest-path", manifest], {
  stdio: ["ignore", "pipe", "inherit"],
  encoding: "utf8",
  maxBuffer: 1024 * 1024 * 1024,
});
if (cargo.error) fail(`could not run cargo (${cargo.error.message}); install Rust from https://rustup.rs`);
if (cargo.status !== 0) {
  const how = cargo.status === null ? `signal ${cargo.signal}` : `exit ${cargo.status}`;
  console.error(`monitor: cargo build failed (${how})`);
  process.exit(cargo.status ?? 1);
}

/** @type {string | undefined} */
let built;
for (const line of cargo.stdout.split("\n")) {
  if (!line.startsWith("{")) continue;
  try {
    /** @type {{ reason?: string, executable?: string | null }} */
    const message = JSON.parse(line);
    if (message.reason === "compiler-artifact" && message.executable && basename(message.executable) === program) {
      built = message.executable;
    }
  } catch {
    // not a message of cargo's
  }
}
if (!built) fail(`cargo built no ${program}`);
mkdirSync(dirname(output), { recursive: true });
copyFileSync(built, output);
console.error(`monitor: dist/backend/${program} (${Math.round(statSync(output).size / 1024)} KiB)`);
