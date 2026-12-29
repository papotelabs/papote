// The catalogue list, tools/catalogue/catalogue.json: one entry per plugin, Papote's own and
// reviewed outside ones. Read and checked here; the release (tools/release-plugins) takes its
// bundled entries, tools/catalogue/build.mjs any entry.

import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const here = dirname(fileURLToPath(import.meta.url));

/** The catalogue list's default file. */
export const CATALOGUE_FILE = join(here, "catalogue.json");
/** Plugins that must never be bundled with the installer: they exist to test Papote. They may be listed as outside entries. */
export const NEVER = ["demo", "dice-faces"];

/**
 * @typedef {{ id: string, path: string, bundled: boolean }} PapoteEntry
 * @typedef {{ id: string, repository: string, commit: string, path: string, publisher: string,
 *   reviewedBy: string, reviewedOn: string, permissions: unknown[] }} OutsideEntry
 * @typedef {PapoteEntry | OutsideEntry} Entry
 */

const ID = /^[a-z][a-z0-9-]*$/;
const PAPOTE_KEYS = ["id", "path", "bundled"];
const OUTSIDE_KEYS = ["id", "repository", "commit", "path", "publisher", "reviewedBy", "reviewedOn", "permissions"];

/** Whether an entry is an outside plugin (it names a repository). @param {Entry} entry @returns {entry is OutsideEntry} */
export function isOutside(entry) {
  return "repository" in entry;
}

/** @param {unknown} v @returns {v is string} */
const text = (v) => typeof v === "string" && v.trim() !== "";

/** Whether `p` is a relative path of plain segments (no `..`, no absolute path, no backslash), or `.`. @param {string} p */
function safeRelative(p) {
  if (p === ".") return true;
  return p !== "" && !p.startsWith("/") && !p.includes("\\") && !p.includes(":") && p.split("/").every((s) => s !== "" && s !== "." && s !== "..");
}

/** Whether `s` is a real YYYY-MM-DD date. @param {string} s */
function isDate(s) {
  if (!/^\d{4}-\d{2}-\d{2}$/.test(s)) return false;
  const d = new Date(`${s}T00:00:00Z`);
  return !Number.isNaN(d.getTime()) && d.toISOString().startsWith(s);
}

/** Whether `s` is an https URL with a host, no credentials. @param {string} s */
function isHttpsUrl(s) {
  try {
    const u = new URL(s);
    return u.protocol === "https:" && u.hostname !== "" && u.username === "" && u.password === "";
  } catch {
    return false;
  }
}

/**
 * The problems of one entry; empty when it is valid. @param {unknown} e @param {number} index
 * @returns {string[]}
 */
function entryProblems(e, index) {
  if (typeof e !== "object" || e === null || Array.isArray(e)) return [`entry ${index} is not an object`];
  const o = /** @type {Record<string, unknown>} */ (e);
  const name = typeof o.id === "string" ? o.id : `entry ${index}`;
  /** @type {string[]} */
  const out = [];
  const bad = (/** @type {string} */ m) => out.push(`${name}: ${m}`);
  if (typeof o.id !== "string" || !ID.test(o.id)) bad(`${JSON.stringify(o.id)} is not a plugin id`);
  else if (NEVER.includes(o.id) && o.bundled === true) bad("is a test plugin and must never be bundled");
  const outside = "repository" in o || "commit" in o;
  const keys = outside ? OUTSIDE_KEYS : PAPOTE_KEYS;
  for (const k of Object.keys(o)) if (!keys.includes(k)) bad(`unknown field ${k}`);
  if (!text(o.path) || !safeRelative(o.path)) bad(`"path" must be a relative path with no "..": ${JSON.stringify(o.path)}`);
  if (!outside) {
    if (o.bundled !== undefined && typeof o.bundled !== "boolean") bad('"bundled" must be true or false');
    else if (typeof o.id === "string" && text(o.path) && o.path !== o.id) bad(`a Papote plugin's path is its id (plugins/${o.id}), not ${JSON.stringify(o.path)}`);
    return out;
  }
  if (!text(o.repository) || !isHttpsUrl(o.repository)) bad('"repository" must be an https URL with no credentials');
  if (typeof o.commit !== "string" || !/^[0-9a-f]{40}$/.test(o.commit)) bad('"commit" must be a full 40-hex lowercase commit hash, never a branch or a tag');
  for (const k of ["publisher", "reviewedBy"]) if (!text(o[k])) bad(`"${k}" is missing: an outside plugin needs its review record`);
  if (typeof o.reviewedOn !== "string" || !isDate(o.reviewedOn)) bad('"reviewedOn" must be a date, YYYY-MM-DD');
  const perms = o.permissions;
  if (!Array.isArray(perms)) bad('"permissions" is missing: the list the reviewer accepted (an empty list when none)');
  else if (!perms.every((p) => text(p) || (typeof p === "object" && p !== null && text(/** @type {{ item?: unknown }} */ (p).item)))) bad('"permissions" holds an entry that is neither a string nor { item }');
  return out;
}

/**
 * The problems of a parsed catalogue document: each entry's, and the ids listed twice.
 * @param {unknown} doc
 * @returns {string[]}
 */
export function catalogueProblems(doc) {
  const list = typeof doc === "object" && doc !== null && "plugins" in doc ? doc.plugins : null;
  if (!Array.isArray(list) || list.length === 0) return ['"plugins" must be a list of plugin entries'];
  /** @type {string[]} */
  const problems = [];
  /** @type {Set<string>} */
  const seen = new Set();
  list.forEach((e, i) => {
    problems.push(...entryProblems(e, i));
    const id = typeof e === "object" && e !== null ? /** @type {{ id?: unknown }} */ (e).id : undefined;
    if (typeof id !== "string") return;
    if (seen.has(id)) problems.push(`${id}: is listed twice`);
    seen.add(id);
  });
  return problems;
}

/**
 * The entries of the catalogue list, in its order. Throws, naming every problem, when the list
 * is invalid: a bad or repeated id, a bundled test plugin, an outside entry that is not https, pinned to
 * a full hash or fully reviewed.
 * @param {string} [file]
 * @returns {Entry[]}
 */
export function loadCatalogue(file = CATALOGUE_FILE) {
  /** @type {unknown} */
  const doc = JSON.parse(readFileSync(file, "utf8"));
  const problems = catalogueProblems(doc);
  if (problems.length > 0) throw new Error(`${file}: ${problems.join("; ")}`);
  return /** @type {{ plugins: Entry[] }} */ (doc).plugins;
}

/**
 * The ids of the plugins the installer carries (`bundled: true`), in list order.
 * @param {string} [file]
 * @returns {string[]}
 */
export function bundledIds(file = CATALOGUE_FILE) {
  const ids = loadCatalogue(file).filter((e) => !isOutside(e) && e.bundled).map((e) => e.id);
  if (ids.length === 0) throw new Error(`${file}: no entry is bundled`);
  return ids;
}
