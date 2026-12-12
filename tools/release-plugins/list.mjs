// The plugins the release carries (plugins.json) and where the export holding them is made.
// Shared by build.mjs and tools/release-test/bundle.mjs, so the list lives in one place.

import { readFileSync, readdirSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { configuredTargetDir } from "../cargo-target-dir.mjs";

const here = dirname(fileURLToPath(import.meta.url));

/** The repository's root. */
export const repo = resolve(here, "..", "..");
/** Plugins that must never be bundled: they exist to test Papote. */
export const NEVER = ["demo", "dice-faces"];
/** Cargo's target folder beside the repository, which the release's static files name. */
export const targetDir = configuredTargetDir(repo);
/** The Tauri resource's folder: tauri.conf.json's bundle.resources names it. */
export const bundleDir = join(targetDir, "builtin-plugins");
/** Where the build leaves each plugin's third-party notices for its package (tools/notices/plugin.mjs). */
export const noticesDir = join(targetDir, "builtin-plugins-work", "notices");

/** The notices file of one plugin version, in noticesDir. @param {string} id @param {string} version */
export function noticesFile(id, version) {
  return join(noticesDir, `${id}-${version}.txt`);
}

/**
 * The ids in plugins.json, in its order. Throws when one is not a plugin id, is listed twice, or
 * is a test plugin.
 * @param {string} [file]
 * @returns {string[]}
 */
export function loadList(file = join(here, "plugins.json")) {
  /** @type {unknown} */
  const doc = JSON.parse(readFileSync(file, "utf8"));
  const list = typeof doc === "object" && doc !== null && "plugins" in doc ? doc.plugins : null;
  if (!Array.isArray(list) || list.length === 0) throw new Error(`${file}: "plugins" must be a list of plugin ids`);
  /** @type {string[]} */
  const ids = [];
  for (const id of list) {
    if (typeof id !== "string" || !/^[a-z][a-z0-9-]*$/.test(id)) throw new Error(`${file}: ${JSON.stringify(id)} is not a plugin id`);
    if (NEVER.includes(id)) throw new Error(`${file}: ${id} is a test plugin and must not ship`);
    if (ids.includes(id)) throw new Error(`${file}: ${id} is listed twice`);
    ids.push(id);
  }
  return ids;
}

/**
 * The plugin ids an export holds, from its `targets/plugins/<id>/` folders, sorted.
 * @param {string} dir The export's folder.
 * @returns {string[]}
 */
export function exportedPlugins(dir) {
  const plugins = join(dir, "targets", "plugins");
  return readdirSync(plugins)
    .filter((name) => statSync(join(plugins, name)).isDirectory())
    .sort();
}
