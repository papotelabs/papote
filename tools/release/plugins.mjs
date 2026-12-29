// `release.mjs plugins`: what is published without an app release, decided before anything is
// signed. Arguments, the package found, its manifest read from the zip, its catalogue entry and the
// `papote-publish add-plugin` arguments that follow from them. No key is read or named here.

import fs from "node:fs";
import path from "node:path";
import { inflateRawSync } from "node:zlib";
import { fail, isFile } from "../release-common/common.mjs";
import { isOutside, loadCatalogue } from "../catalogue/list.mjs";
import { manifestProblems } from "../catalogue/checks.mjs";
import { targetDir } from "../release-plugins/list.mjs";
import { sha256 } from "./metadata.mjs";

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
 * Reads `plugin.json` from a zip (at its root, or in its one top folder), parsed whole. Refuses a
 * zip that cannot be read, has no manifest, or holds an oversized one or one without id and version.
 * @param {string} file
 * @returns {{ id: string, version: string, [key: string]: unknown }}
 */
export function readPackageManifest(file) {
  const bytes = fs.readFileSync(file);
  let end = -1;
  for (let i = bytes.length - 22; i >= Math.max(0, bytes.length - 22 - 0xffff); i--) {
    if (bytes.readUInt32LE(i) === 0x06054b50) {
      end = i;
      break;
    }
  }
  if (end < 0) fail(`${file} is not a zip`);
  const count = bytes.readUInt16LE(end + 10);
  let at = bytes.readUInt32LE(end + 16);
  /** @type {{ name: string, method: number, size: number, packed: number, local: number }[]} */
  const entries = [];
  for (let n = 0; n < count; n++) {
    if (at + 46 > bytes.length || bytes.readUInt32LE(at) !== 0x02014b50) fail(`${file} has a damaged directory`);
    const nameLength = bytes.readUInt16LE(at + 28);
    entries.push({
      name: bytes.toString("utf8", at + 46, at + 46 + nameLength),
      method: bytes.readUInt16LE(at + 10),
      packed: bytes.readUInt32LE(at + 20),
      size: bytes.readUInt32LE(at + 24),
      local: bytes.readUInt32LE(at + 42),
    });
    at += 46 + nameLength + bytes.readUInt16LE(at + 30) + bytes.readUInt16LE(at + 32);
  }
  const found = entries.find((e) => e.name === "plugin.json") ?? entries.find((e) => /^[^/]+\/plugin\.json$/.test(e.name));
  if (!found) fail(`${file} has no plugin.json at its root or in its top folder`);
  if (found.size > MAX_MANIFEST) fail(`${file}: plugin.json is over ${MAX_MANIFEST} bytes`);
  const data = bytes.subarray(found.local + 30 + bytes.readUInt16LE(found.local + 26) + bytes.readUInt16LE(found.local + 28));
  /** @type {unknown} */
  let manifest;
  if (found.method !== 8 && found.method !== 0) fail(`${file}: plugin.json uses compression method ${found.method}`);
  try {
    const raw = found.method === 8 ? inflateRawSync(data, { maxOutputLength: MAX_MANIFEST }) : data.subarray(0, found.size);
    manifest = JSON.parse(raw.toString("utf8"));
  } catch (e) {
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
 * same or other bytes: a published version is immutable, so publish skips it.
 * @param {string} repoDir @param {string} target `plugins/<id>/<v>/<file>` or `papote/<v>/<file>` @param {string} file
 * @returns {"add" | "same" | "differs"}
 */
export function publishState(repoDir, target, file) {
  const published = path.join(repoDir, "targets", ...target.split("/"));
  if (!fs.existsSync(published)) return "add";
  return sha256(fs.readFileSync(published)) === sha256(fs.readFileSync(file)) ? "same" : "differs";
}

/**
 * What publish does with a plugin package in `state` (publishState): add it, or skip what is
 * published with the same bytes. Throws when the version is published with other bytes: the
 * installer would carry a changed plugin under the same version.
 * @param {"add" | "same" | "differs"} state @param {string} id @param {string} version
 * @returns {"add" | "skip"}
 */
export function pluginAction(state, id, version) {
  if (state === "differs") fail(`${id} ${version} is already published with other bytes: the installer carries a changed plugin under the same version. Raise its version to publish it.`);
  return state === "add" ? "add" : "skip";
}

/**
 * Adds the planned packages through `run` (papote-publish on the repository): a package already
 * published with the same bytes is skipped, one published with other bytes refuses the whole call
 * before any is added; then the metadata is re-signed when something was added. Returns what was added.
 * @param {ReturnType<typeof planPlugins>} planned
 * @param {{ channel: "stable" | "beta", repoDir: string, keys: string[], run: (args: string[]) => void, log?: (line: string) => void }} o
 */
export function addPlugins(planned, { channel, repoDir, keys, run, log = console.log }) {
  const todo = planned.filter((p) => pluginAction(publishState(repoDir, `plugins/${p.id}/${p.version}/${path.basename(p.file)}`, p.file), p.id, p.version) === "add");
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
