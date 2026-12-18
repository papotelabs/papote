// Builds a plugin's backend, a Rust crate, into the WebAssembly component its plugin.json names.
// Needs Rust and its wasm32-wasip2 target (`rustup target add wasm32-wasip2`). Each plugin's
// scripts/build-backend.mjs calls this; `pnpm build` runs it.

import { spawnSync } from "node:child_process";
import { copyFileSync, mkdirSync, readFileSync, statSync } from "node:fs";
import { basename, dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

/**
 * @typedef {object} BuildBackendOptions
 * @property {URL | string} root The plugin's folder (a `file:` URL, or a path).
 * @property {string} name The plugin's name, as the messages say it (`wiki`).
 * @property {string} wasm The file cargo builds (`papote_plugin_wiki.wasm`): the artifact is found by this name.
 * @property {string} out Where the component goes, relative to `root` and `/`-separated (`dist/backend/wiki.wasm`).
 * @property {string} [crate] The crate's folder, relative to `root`; `backend` by default.
 */

/**
 * The `version` of a Cargo.toml's `[package]` table, or null when it has no literal one.
 * @param {string} text
 * @returns {string | null}
 */
function crateVersion(text) {
  let inPackage = false;
  for (const line of text.split(/\r?\n/)) {
    const table = /^\s*\[([^\]]*)\]\s*(?:#.*)?$/.exec(line);
    if (table) {
      inPackage = table[1]?.trim() === "package";
      continue;
    }
    const version = inPackage ? /^\s*version\s*=\s*"([^"]*)"/.exec(line) : null;
    if (version) return version[1] ?? null;
  }
  return null;
}

/**
 * Stops the build, saying why, when the crate's version is not the plugin's.
 * @param {string} name
 * @param {string} pluginJson
 * @param {string} cargoToml
 * @returns {void}
 */
function checkVersions(name, pluginJson, cargoToml) {
  /** @type {unknown} */
  let plugin;
  /** @type {string | null} */
  let crate;
  try {
    plugin = JSON.parse(readFileSync(pluginJson, "utf8")).version;
    crate = crateVersion(readFileSync(cargoToml, "utf8"));
  } catch (e) {
    console.error(`${name}: cannot read the versions of ${pluginJson} and ${cargoToml}: ${e instanceof Error ? e.message : e}`);
    process.exit(1);
  }
  if (crate !== plugin) {
    console.error(
      `${name}: version mismatch: plugin.json says ${JSON.stringify(plugin)} but ${cargoToml} says ${JSON.stringify(crate)}; make them equal`,
    );
    process.exit(1);
  }
}

/**
 * Checks that Cargo.toml's version is plugin.json's, runs
 * `cargo build --release --target wasm32-wasip2` on the plugin's crate and copies the component to
 * `out`. Cargo's stderr goes straight to ours. The component is found in cargo's
 * `--message-format=json-render-diagnostics` output, so `CARGO_TARGET_DIR` and `build.target-dir`
 * are honoured. With `PAPOTE_CARGO_LOCKED=1` (the release build, tools/release-plugins/build.mjs)
 * cargo runs with `--locked`: its workspace's Cargo.lock (plugins/Cargo.lock) must already hold every
 * dependency. A crate that is a member of a workspace builds alone (`--manifest-path`). Exits the process with 1 when the versions differ or cargo cannot run or built no
 * such file, with cargo's own status when it fails; prints the size on stderr when done.
 *
 * @param {BuildBackendOptions} options
 * @returns {void}
 */
export function buildBackend({ root, name, wasm, out, crate = "backend" }) {
  const here = typeof root === "string" ? root : fileURLToPath(root);
  const manifest = join(here, crate, "Cargo.toml");
  const output = join(here, ...out.split("/"));

  checkVersions(name, join(here, "plugin.json"), manifest);

  const cargo = spawnSync(
    "cargo",
    [
      "build", "--release", ...(process.env.PAPOTE_CARGO_LOCKED === "1" ? ["--locked"] : []),
      "--target", "wasm32-wasip2", "--message-format=json-render-diagnostics", "--manifest-path", manifest,
    ],
    { stdio: ["ignore", "pipe", "inherit"], encoding: "utf8", maxBuffer: 1024 * 1024 * 1024 },
  );
  if (cargo.error) {
    console.error(`${name}: could not run cargo (${cargo.error.message}); install Rust from https://rustup.rs`);
    process.exit(1);
  }
  if (cargo.status !== 0) {
    const how = cargo.status === null ? `signal ${cargo.signal}` : `exit ${cargo.status}`;
    console.error(`${name}: cargo build failed (${how})`);
    process.exit(cargo.status ?? 1);
  }

  /** @type {string | undefined} */
  let built;
  for (const line of cargo.stdout.split("\n")) {
    if (!line.startsWith("{")) continue;
    /** @type {{ reason?: string, filenames?: string[] }} */
    let message;
    try {
      message = JSON.parse(line);
    } catch {
      continue;
    }
    if (message.reason === "compiler-artifact") {
      built = (message.filenames ?? []).find((f) => basename(f) === wasm) ?? built;
    }
  }
  if (!built) {
    console.error(`${name}: cargo built no ${wasm}; check the crate's name and that its crate-type is cdylib`);
    process.exit(1);
  }
  mkdirSync(dirname(output), { recursive: true });
  copyFileSync(built, output);
  console.error(`${name}: ${out} (${Math.round(statSync(output).size / 1024)} KiB)`);
}
