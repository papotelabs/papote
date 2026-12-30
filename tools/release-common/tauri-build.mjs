// The signed Tauri build: `tauri build` from crates/papote-app (the release test, with its
// beforeBuildCommand), or the production release's own steps ending in `tauri bundle`
// (tools/release/build.mjs); then the checks of what it made and a copy of the installer and its
// .sig into `installersDir` (takeInstaller).

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { cargoTargetDir, configuredTargetDir } from "../cargo-target-dir.mjs";
import { bundleProblems } from "../release-plugins/bundle.mjs";
import { bundleDir } from "../release-plugins/list.mjs";
import { checkCargoAbout } from "../notices/notices.mjs";
import { checkout, fail, installerName } from "./common.mjs";
import { shippedLibraryProblems } from "./shipped-libraries.mjs";
import { tool } from "./which.mjs";

export const appDir = path.join(checkout, "crates", "papote-app");
export const tauriCli = path.join(checkout, "shell", "node_modules", "@tauri-apps", "cli", "tauri.js");
/** Cargo's release folder, the one installer-hooks.nsh and tauri.conf.json name. */
export const releaseDir = path.join(configuredTargetDir(checkout), "release");
export const nsisDir = path.join(releaseDir, "bundle", "nsis");
/**
 * Merged over tauri.conf.json (`--config`) so `tauri build` and `tauri bundle` run no
 * beforeBuildCommand: the production release runs those steps itself, without the signing key and
 * its password in their environment. `null` is "no hook" in Tauri's schema.
 */
export const NO_BUILD_HOOK = JSON.stringify({ build: { beforeBuildCommand: null } });

/** Refuses what would make the build fail late or wrong, before it starts. */
export function checkBuildTools() {
  if (!fs.existsSync(tauriCli)) fail(`${tauriCli} is missing: run \`pnpm --dir shell install\``);
  // The third-party notices (tools/notices/build.mjs) need the pinned cargo-about: say so now, not mid-build.
  try {
    checkCargoAbout({ cargo: tool("cargo").command, cwd: checkout });
  } catch (e) {
    fail(e instanceof Error ? e.message : String(e));
  }
  // installer-hooks.nsh takes papote-server from <repo>/../papote-target/release, and
  // tauri.conf.json the plugins from papote-target/builtin-plugins: cargo must build there.
  const actual = cargoTargetDir(checkout);
  const same = (/** @type {string} */ a, /** @type {string} */ b) => process.platform === "win32" ? a.toLowerCase() === b.toLowerCase() : a === b;
  if (!same(actual, configuredTargetDir(checkout))) {
    fail(`cargo builds into ${actual}, but the installer takes papote-server from ${releaseDir}: unset CARGO_TARGET_DIR, and keep build.target-dir of .cargo/config.toml`);
  }
}

/** Runs the Tauri CLI from crates/papote-app with `args`. @param {string[]} args @param {NodeJS.ProcessEnv} env */
export function tauri(args, env) {
  return spawnSync(process.execPath, [tauriCli, ...args], { cwd: appDir, stdio: "inherit", env });
}

/**
 * Builds Papote `version`, signed, with `env` (the signing key's path and password among it),
 * checks the bundled plugins are exactly the listed ones, and copies the installer and its .sig
 * into `installersDir`.
 * @param {{ version: string, env: NodeJS.ProcessEnv, installersDir: string, config?: string, describe: string }} o
 * @returns {{ installer: string, minutes: string }} The copied installer.
 */
export function tauriBuild({ version, env, installersDir, config, describe }) {
  checkBuildTools();
  console.log(`Building Papote ${version}, signed, ${describe}.`);
  const started = Date.now();
  const r = tauri(["build", ...(config ? ["--config", config] : [])], env);
  const minutes = ((Date.now() - started) / 60000).toFixed(1);
  if (r.error) fail(`could not start the Tauri CLI: ${r.error.message}`);
  if (r.status !== 0) fail(`tauri build failed (exit ${r.status}) after ${minutes} min`);
  return { installer: takeInstaller(version, started, installersDir), minutes };
}

/**
 * After the bundling: checks the bundled plugins are exactly the listed ones, that no shipped
 * program needs a library a fresh Windows lacks (shipped-libraries.mjs), and that the installer and its .sig were written since `started`, then copies both into `installersDir`.
 * @param {string} version @param {number} started @param {string} installersDir
 * @returns {string} The copied installer.
 */
export function takeInstaller(version, started, installersDir) {
  // The plugins the installer carries: exactly the bundled ones tools/catalogue/catalogue.json lists.
  const bundled = path.join(releaseDir, "builtin-plugins");
  const wrong = bundleProblems(bundled);
  if (wrong.length > 0) fail(`the bundle in ${bundled} is not the listed plugins:\n  ${wrong.join("\n  ")}`);

  // The export the installer embeds, not Tauri's copy, which keeps packages of earlier builds.
  const missing = shippedLibraryProblems(releaseDir, bundleDir);
  if (missing.length > 0) fail(`the installer would carry programs that do not start on a fresh Windows:\n  ${missing.join("\n  ")}`);

  const name = installerName(version);
  const installer = path.join(nsisDir, name);
  for (const f of [installer, `${installer}.sig`]) {
    if (!fs.existsSync(f) || fs.statSync(f).mtimeMs < started) fail(`the build did not write ${f}`);
  }
  fs.mkdirSync(installersDir, { recursive: true });
  const copy = path.join(installersDir, name);
  fs.copyFileSync(installer, copy);
  fs.copyFileSync(`${installer}.sig`, `${copy}.sig`);
  return copy;
}
