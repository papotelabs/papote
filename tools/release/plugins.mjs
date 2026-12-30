// `release.mjs plugins`: what is published without an app release, decided before anything is
// signed. Arguments, the package found, its manifest read from the zip, its catalogue entry and the
// `papote-publish add-plugin` arguments that follow from them. No key is read or named here.

import fs from "node:fs";
import path from "node:path";
import { ReleaseError, fail, isFile } from "../release-common/common.mjs";
import { isOutside, loadCatalogue } from "../catalogue/list.mjs";
import { manifestProblems } from "../catalogue/checks.mjs";
import { targetDir } from "../release-plugins/list.mjs";
import { readSigned, sha256 } from "./metadata.mjs";
import { entryData, manifestEntry, readEntries } from "./plugins-zip.mjs";

/** The folder `tools/catalogue/build.mjs` writes its packages in. */
export const PACKAGES_DIR = path.join(targetDir, "catalogue-packages");
/** The publisher every Papote plugin carries, signed with its package. */
export const PAPOTE_PUBLISHER = "Papote";
/** The largest plugin.json read from a package. */
const MAX_MANIFEST = 1024 * 1024;

/**
 * The packages, channel and flags of `plugins <zip|id>... [--channel stable|beta] [--offline] [--keys D]`.
 * Throws a ReleaseError on an unknown option, a missing value, a repeated package or no package.
 * @param {string[]} args
 * @returns {{ targets: string[], channel: "stable" | "beta", offline: boolean }}
 */
export function parsePluginsArgs(args) {
  /** @type {string[]} */
  const targets = [];
  let channel = "stable";
  let offline = false;
  for (let i = 0; i < args.length; i++) {
    const a = args[i] ?? "";
    if (a === "--keys") {
      if (args[i + 1] === undefined || args[i + 1]?.startsWith("--")) fail("--keys needs a value");
      i++;
    } else if (a === "--channel") {
      const v = args[++i];
      if (v !== "stable" && v !== "beta") fail(`--channel ${v ?? ""}: stable or beta`);
      channel = v;
    } else if (a === "--offline") offline = true;
    else if (a.startsWith("--")) fail(`unknown argument ${a}`);
    else targets.push(a);
  }
  if (targets.length === 0) fail("give the packages: plugins <zip|id>... [--channel stable|beta] [--offline] (zips from tools/catalogue/build.mjs, or ids found in its output folder)");
  if (new Set(targets).size !== targets.length) fail("a package is given twice");
  return { targets, channel: /** @type {"stable" | "beta"} */ (channel), offline };
}

/**
 * The zip a command-line target names: an existing file, or a plugin id whose one package
 * `<id>-<version>.zip` sits in `dir`. Refuses a missing file, an id with no package and an id with
 * several (name the zip).
 * @param {string} target @param {string} [dir]
 * @returns {string}
 */
export function resolvePackage(target, dir = PACKAGES_DIR) {
  if (isFile(target)) return path.resolve(target);
  if (target.endsWith(".zip") || /[\\/]/.test(target)) fail(`${target} does not exist`);
  const found = fs.existsSync(dir) ? fs.readdirSync(dir).filter((f) => f.endsWith(".zip") && f.startsWith(`${target}-`) && /^\d/.test(f.slice(target.length + 1))) : [];
  if (found.length === 0) fail(`no package for ${target} in ${dir}: build it (node tools/catalogue/build.mjs ${target}) or give its zip`);
  if (found.length > 1) fail(`${target} has several packages in ${dir} (${found.sort().join(", ")}): give the one zip`);
  return path.join(dir, found[0] ?? "");
}

/**
 * Reads, parsed whole, the `plugin.json` of a zip that Papote's installer would install: picked
 * by the installer's rules (plugins-zip.mjs: Finder litter skipped, the root's, else the one top
 * folder's). Refuses (a ReleaseError) a zip that cannot be read, has no single such manifest
 * (two entries of one path, names that differ only by case, two top items), holds what the
 * installer could read otherwise, or whose manifest is oversized or without id and version.
 * @param {string} file
 * @returns {{ id: string, version: string, [key: string]: unknown }}
 */
export function readPackageManifest(file) {
  const bytes = fs.readFileSync(file);
  const found = manifestEntry(readEntries(bytes, file), file);
  if (found.size > MAX_MANIFEST) fail(`${file}: plugin.json is over ${MAX_MANIFEST} bytes`);
  /** @type {unknown} */
  let manifest;
  try {
    manifest = JSON.parse(entryData(bytes, found, MAX_MANIFEST, file).toString("utf8"));
  } catch (e) {
    if (e instanceof ReleaseError) throw e;
    fail(`${file}: plugin.json cannot be read: ${e instanceof Error ? e.message : String(e)}`);
  }
  const m = /** @type {{ id?: unknown, version?: unknown }} */ (manifest);
  if (typeof manifest !== "object" || manifest === null || typeof m.id !== "string" || typeof m.version !== "string" || m.id === "" || m.version === "") {
    fail(`${file}: plugin.json has no id and version`);
  }
  return /** @type {{ id: string, version: string }} */ (manifest);
}

/**
 * What to publish for one package: its id and version from its manifest, and the publisher and
 * `reviewed` mark from its catalogue entry, never from the manifest. A Papote plugin is published
 * as "Papote", not reviewed; an outside one under its entry's publisher, reviewed, and only when
 * its manifest still holds exactly the reviewed permissions (and no `power`). Refuses a package
 * with no entry.
 * @param {string} file @param {{ id: string, version: string, [key: string]: unknown }} manifest
 * @param {import("../catalogue/list.mjs").Entry[]} entries
 * @returns {{ id: string, version: string, file: string, publisher: string, reviewed: boolean }}
 */
export function planPackage(file, manifest, entries) {
  const entry = entries.find((e) => e.id === manifest.id);
  if (!entry) fail(`${path.basename(file)}: ${manifest.id} has no entry in tools/catalogue/catalogue.json: add it through a review first`);
  if (!isOutside(entry)) return { id: manifest.id, version: manifest.version, file, publisher: PAPOTE_PUBLISHER, reviewed: false };
  const problems = manifestProblems(entry, manifest);
  if (problems.length > 0) fail(`${path.basename(file)} is refused: ${problems.join("; ")}`);
  return { id: manifest.id, version: manifest.version, file, publisher: entry.publisher, reviewed: true };
}

/**
 * The packages to publish for `targets`, each resolved, read, matched to the catalogue and
 * checked; a package given as an id and as its zip counts once. Nothing is signed here.
 * @param {string[]} targets @param {{ packagesDir?: string, catalogue?: string }} [o]
 */
export function planPlugins(targets, { packagesDir = PACKAGES_DIR, catalogue } = {}) {
  const entries = loadCatalogue(catalogue);
  const plans = targets.map((t) => {
    const file = resolvePackage(t, packagesDir);
    return planPackage(file, readPackageManifest(file), entries);
  });
  const ids = plans.map((p) => p.id);
  const twice = ids.find((id, i) => ids.indexOf(id) !== i);
  if (twice !== undefined) fail(`${twice} is given twice (two packages of one plugin)`);
  return plans;
}

/**
 * Whether `file` is still to be added at `target`, or is published there already with the
 * same or other bytes: a published version is immutable, so publish skips it. By exact target:
 * for the installer, whose file name follows from its version; a plugin package is looked up by
 * its id and version instead (packageAction).
 * @param {string} repoDir @param {string} target `plugins/<id>/<v>/<file>` or `papote/<v>/<file>` @param {string} file
 * @returns {"add" | "same" | "differs"}
 */
export function publishState(repoDir, target, file) {
  const published = path.join(repoDir, "targets", ...target.split("/"));
  if (!fs.existsSync(published)) return "add";
  return sha256(fs.readFileSync(published)) === sha256(fs.readFileSync(file)) ? "same" : "differs";
}

/**
 * The packages published for plugin `id` at `version`, whatever their file names: the `.zip`
 * targets (in any case, as the index counts them) that the signed targets.json lists under
 * `plugins/<id>/<version>/`, and the `.zip` files of that folder, each name once with every
 * SHA-256 known of it (the file's, the metadata's; "" when the metadata gives none). A logo is no package.
 * @param {string} repoDir @param {string} id @param {string} version
 * @returns {{ name: string, hashes: string[] }[]} Sorted by name.
 */
export function publishedPackages(repoDir, id, version) {
  const prefix = `plugins/${id}/${version}/`;
  const isPackage = (/** @type {string} */ rest) => !rest.includes("/") && rest.toLowerCase().endsWith(".zip");
  /** @type {Map<string, string[]>} */
  const found = new Map();
  const add = (/** @type {string} */ name, /** @type {string} */ hash) => found.set(name, [...(found.get(name) ?? []), hash]);
  /** @type {Record<string, { hashes?: { sha256?: unknown } }>} */
  const targets = readSigned(repoDir, "targets.json")?.targets ?? {};
  for (const [name, target] of Object.entries(targets)) {
    if (name.startsWith(prefix) && isPackage(name.slice(prefix.length))) add(name, typeof target?.hashes?.sha256 === "string" ? target.hashes.sha256 : "");
  }
  const folder = path.join(repoDir, "targets", "plugins", id, version);
  if (fs.existsSync(folder)) {
    for (const f of fs.readdirSync(folder)) if (isPackage(f) && isFile(path.join(folder, f))) add(prefix + f, sha256(fs.readFileSync(path.join(folder, f))));
  }
  return [...found].map(([name, hashes]) => ({ name, hashes })).sort((a, b) => (a.name < b.name ? -1 : 1));
}

/**
 * What publish does with the package `file` of plugin `id` at `version`, looked up by id and
 * version, not by file name (publishedPackages): add it when that version has no package, skip
 * it when its one package has the same bytes. Throws a ReleaseError when it has other bytes
 * (naming the published file: a version is immutable) or when the version holds several
 * packages already (the index offers none of them).
 * @param {string} repoDir @param {string} id @param {string} version @param {string} file
 * @returns {"add" | "skip"}
 */
export function packageAction(repoDir, id, version, file) {
  const published = publishedPackages(repoDir, id, version);
  if (published.length > 1) fail(`${id} ${version} has several packages published: ${published.map((p) => p.name).join(", ")}. The index offers none of them: yank the version and publish a new one.`);
  const [one] = published;
  if (!one) return "add";
  const mine = sha256(fs.readFileSync(file));
  if (one.hashes.every((h) => h === mine)) return "skip";
  return fail(`${id} ${version} is already published as ${one.name} with other bytes: the installer would carry a changed plugin under the same version. Raise its version to publish it.`);
}

/**
 * Adds the planned packages through `run` (papote-publish on the repository): a plugin version
 * already published (by id and version, whatever its file name: packageAction) with the same
 * bytes is skipped, with other bytes refuses the whole call before any is added; then the metadata is re-signed when something was added. Returns what was added.
 * @param {ReturnType<typeof planPlugins>} planned
 * @param {{ channel: "stable" | "beta", repoDir: string, keys: string[], run: (args: string[]) => void, log?: (line: string) => void }} o
 */
export function addPlugins(planned, { channel, repoDir, keys, run, log = console.log }) {
  const todo = planned.filter((p) => packageAction(repoDir, p.id, p.version, p.file) === "add");
  for (const p of planned) if (!todo.includes(p)) log(`${p.id} ${p.version} is already published: skipped.`);
  for (const p of todo) run([...addPluginArgs(p, channel), ...keys]);
  if (todo.length > 0) run(["refresh", ...keys]);
  return todo;
}

/**
 * The `papote-publish add-plugin` arguments (keys apart) for a planned package.
 * @param {{ id: string, version: string, file: string, publisher: string, reviewed: boolean }} p @param {"stable" | "beta"} channel
 */
export function addPluginArgs(p, channel) {
  return ["add-plugin", p.file, "--channel", channel, "--id", p.id, "--version", p.version, "--publisher", p.publisher, ...(p.reviewed ? ["--reviewed"] : [])];
}
