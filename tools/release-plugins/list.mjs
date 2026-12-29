// The plugins the release carries (the bundled entries of tools/catalogue/catalogue.json) and where the export holding them is made.
// Shared by build.mjs and bundle.mjs, so the list lives in one place.

import { readdirSync, statSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { configuredTargetDir } from "../cargo-target-dir.mjs";
import { CATALOGUE_FILE, NEVER, bundledIds } from "../catalogue/list.mjs";

const here = dirname(fileURLToPath(import.meta.url));

/** The repository's root. */
export const repo = resolve(here, "..", "..");
/** Plugins that must never be bundled: they exist to test Papote (the catalogue list refuses them too). */
export { NEVER };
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
 * The ids the installer carries: the `bundled` entries of tools/catalogue/catalogue.json, in its
 * order. Throws when the catalogue list is invalid (tools/catalogue/list.mjs).
 * @param {string} [file] A catalogue list; the repository's by default.
 * @returns {string[]}
 */
export function loadList(file = CATALOGUE_FILE) {
  return bundledIds(file);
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
