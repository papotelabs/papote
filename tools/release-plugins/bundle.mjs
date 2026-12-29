// Checks that the plugins a Papote release carries are exactly the bundled ones tools/catalogue/catalogue.json lists
// (tools/release-plugins): the export the build makes, the copy Tauri bundles beside the
// executables, and the folder an installed Papote has.
//
//   node tools/release-plugins/bundle.mjs check [folder...]
//
// With no folder: papote-target/builtin-plugins (the export), and papote-target/release/builtin-plugins (the
// copy Tauri made) when it exists. An installed app's is `builtin-plugins` in its install folder,
// e.g. `%LOCALAPPDATA%\Papote\builtin-plugins`. Exits 1 and says what is wrong when a folder is
// not a signed export, lacks a listed plugin, holds another (demo and dice-faces above all), or
// holds a plugin with no package.

import { existsSync, readdirSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { NEVER, bundleDir, exportedPlugins, loadList, targetDir } from "./list.mjs";

/**
 * What is wrong with the export in `dir`; empty when it holds exactly the listed plugins.
 * @param {string} dir
 * @param {string[]} [listed] The ids expected; the catalogue list's bundled ones by default.
 * @returns {string[]}
 */
export function bundleProblems(dir, listed = loadList()) {
  if (!existsSync(dir)) return [`${dir} does not exist`];
  /** @type {string[]} */
  const problems = [];
  for (const file of ["metadata/1.root.json", "metadata/targets.json", "metadata/snapshot.json", "metadata/timestamp.json"]) {
    if (!existsSync(join(dir, ...file.split("/")))) problems.push(`${file} is missing: not a signed export`);
  }
  if (!existsSync(join(dir, "targets", "plugins"))) return [...problems, "targets/plugins is missing: no plugin"];
  const found = exportedPlugins(dir);
  for (const id of listed) if (!found.includes(id)) problems.push(`${id} is missing`);
  for (const id of found) {
    if (listed.includes(id)) continue;
    problems.push(NEVER.includes(id) ? `${id} is a test plugin and must not ship` : `${id} is not in the catalogue list's bundled plugins`);
  }
  for (const id of found.filter((f) => listed.includes(f))) {
    const versions = readdirSync(join(dir, "targets", "plugins", id), { withFileTypes: true }).filter((e) => e.isDirectory());
    const packaged = versions.some((v) => readdirSync(join(dir, "targets", "plugins", id, v.name)).some((f) => f.endsWith(".zip")));
    if (!packaged) problems.push(`${id} has no package`);
  }
  return problems;
}

function main() {
  const [command, ...folders] = process.argv.slice(2);
  if (command !== "check") {
    console.error("usage: node tools/release-plugins/bundle.mjs check [folder...]");
    process.exit(2);
  }
  const copy = join(targetDir, "release", "builtin-plugins");
  const dirs = folders.length > 0 ? folders.map((f) => resolve(f)) : [bundleDir, ...(existsSync(copy) ? [copy] : [])];
  const listed = loadList();
  let bad = false;
  for (const dir of dirs) {
    const problems = bundleProblems(dir, listed);
    if (problems.length === 0) console.log(`ok: ${dir} holds exactly the ${listed.length} listed plugins`);
    for (const p of problems) console.error(`${dir}: ${p}`);
    bad ||= problems.length > 0;
  }
  process.exit(bad ? 1 : 0);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) main();
