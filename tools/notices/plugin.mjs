// The third-party notices of one built-in plugin. Its package carries them as
// THIRD-PARTY-NOTICES.txt at the zip's root (tools/release-plugins/build.mjs), so a plugin
// installed or updated apart from the app keeps its own.
//
// A plugin's sources:
// - its backend's crates, when it has backend/Cargo.toml: cargo-about on that manifest with the
//   root about.toml. The backend is a member of the plugins' Cargo workspace (Monitor's is a
//   workspace of its own), so cargo reads that workspace's Cargo.lock (`--locked`). Target wasm32-wasip2 for a wasm backend; about.toml's Windows x64 for a native
//   one (Monitor's). The plugin's crate, papote-plugin-sdk, papote-plugin-common and
//   plugins/shared/* are `publish = false`: about.toml's `private.ignore` leaves them out.
// - its npm packages: the production dependencies of its package.json (type-only `@types/*`
//   left out; the workspace's @papote/plugin is Papote's own, and pnpm does not list it). A
//   dependency the bundle tree-shakes away is still listed: the list errs on the side of more.
//   Each comes with its licence and NOTICE files and its own third-party notices (Mermaid's
//   packages ship THIRD_PARTY_NOTICES for the d3 code they ported).
//   A package under the EPL gets a statement of where its Source Code is (SOURCES, EPL-2.0 §3.1),
//   shown under its entry; one without it fails the build.
// - esbuild, when the plugin has any npm package: esbuild bundles them into the view or frame
//   with its runtime helpers (CommonJS interop), as Vite's preload helper is in the app's list.
// Nothing is vendored in a released plugin (checked 2026-12-12: no copied script, icon set, font
// or blob; icons are Lucide names the shell draws; Browser's audit runs the server's axe-core,
// listed in the app's notices). A vendored file would be added here with fileNotices.

import fs from "node:fs";
import path from "node:path";
import { checkout, fail } from "../release-common/common.mjs";
import { cargoNotices, mergeNotices, pnpmNotices, renderNotices, runProgram } from "./notices.mjs";

/**
 * Licences of package versions whose package.json names none, read from their licence file by a
 * person, by name@version (`"name@1.2.3": "MIT"`). None today: Mermaid 13 no longer depends on
 * khroma, the one package that needed it (checked 2026-12-27 against pnpm-lock.yaml).
 * @type {Record<string, string>}
 */
export const NPM_LICENCES = {};

/**
 * Where the Source Code of a package under the EPL is, by name@version (EPL-2.0 §3.1: say it is
 * available under the EPL and how to get it, at the tag of that version). None today: Mermaid 13
 * no longer depends on elkjs, the one package under the EPL (checked 2026-12-27 against
 * pnpm-lock.yaml). A package under the EPL that comes back without an entry fails the build.
 * @type {Record<string, string>}
 */
export const SOURCES = {};

/**
 * @typedef {{ id: string, name: string, version: string, backend?: { kind?: string } }} PluginManifest
 */

/** The Rust target of a plugin's backend: undefined (about.toml's) for a native one. @param {PluginManifest} m */
export function backendTarget(m) {
  return (m.backend?.kind ?? "wasm") === "wasm" ? "wasm32-wasip2" : undefined;
}

/** The name the notices file gives a plugin. @param {PluginManifest} m */
export function pluginProduct(m) {
  return `Papote's ${m.name} plugin ${m.version}`;
}

/** A plugin folder's plugin.json and its package.json's name. @param {string} dir */
export function readPlugin(dir) {
  /** @type {PluginManifest} */
  const manifest = JSON.parse(fs.readFileSync(path.join(dir, "plugin.json"), "utf8"));
  /** @type {{ name?: unknown }} */
  const pkg = JSON.parse(fs.readFileSync(path.join(dir, "package.json"), "utf8"));
  if (typeof pkg.name !== "string") throw new Error(`${dir}/package.json has no name`);
  return { manifest, packageName: pkg.name };
}

/**
 * The Notices of the plugin in `dir` (see the file's header).
 * @param {string} dir @param {{ env?: NodeJS.ProcessEnv, run?: import("./notices.mjs").Run }} [o]
 */
export function pluginNotices(dir, { env = process.env, run = (c, a, cwd) => runProgram(c, a, cwd, env) } = {}) {
  const { manifest, packageName } = readPlugin(dir);
  // Bare names: the default run finds them on PATH when it starts them; a fake run looks nothing up.
  const pnpm = "pnpm";
  const parts = [];
  const cargoManifest = path.join(dir, "backend", "Cargo.toml");
  if (fs.existsSync(cargoManifest)) {
    parts.push(cargoNotices({
      cargo: "cargo", cwd: checkout, run,
      config: path.join(checkout, "about.toml"), manifests: [cargoManifest], target: backendTarget(manifest),
    }));
  }
  const npm = pnpmNotices({ pnpm, cwd: checkout, filter: packageName, exclude: [/^@types\//], licences: NPM_LICENCES, sources: SOURCES, run });
  parts.push(npm);
  if (npm.components.length > 0) parts.push(pnpmNotices({ pnpm, cwd: checkout, filter: packageName, dev: true, only: ["esbuild"], run }));
  return { manifest, notices: mergeNotices(parts) };
}

/**
 * The plugin's THIRD-PARTY-NOTICES.txt, with what it lists.
 * @param {string} dir @param {{ env?: NodeJS.ProcessEnv, run?: import("./notices.mjs").Run }} [o]
 */
export function pluginNoticesText(dir, o) {
  const { manifest, notices } = pluginNotices(dir, o);
  return { manifest, notices, text: renderNotices(notices, { product: pluginProduct(manifest) }) };
}

/**
 * Writes the notices of the plugin in `dir` to `out`. Any failure (a licence not in about.toml,
 * a package without a licence file, cargo-about missing) is a ReleaseError naming the plugin.
 * @param {string} dir @param {string} out @param {{ env?: NodeJS.ProcessEnv, run?: import("./notices.mjs").Run }} [o]
 */
export function writePluginNotices(dir, out, o) {
  let made;
  try {
    made = pluginNoticesText(dir, o);
  } catch (e) {
    fail(`the third-party notices of ${path.basename(dir)}: ${e instanceof Error ? e.message : String(e)}`);
  }
  fs.mkdirSync(path.dirname(out), { recursive: true });
  fs.writeFileSync(out, made.text);
  return made;
}
