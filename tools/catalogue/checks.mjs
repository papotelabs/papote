// The checks a package must pass before the catalogue accepts it, on its parsed plugin.json.

import { readFileSync } from "node:fs";
import { join } from "node:path";
import { fail } from "../release-common/common.mjs";

/**
 * A manifest permission as one comparable string: `item`, or `item (optional)`.
 * @param {unknown} p A string, or `{ item, optional? }`.
 * @returns {string}
 */
export function permissionKey(p) {
  if (typeof p === "string") return p;
  if (typeof p === "object" && p !== null && typeof (/** @type {{ item?: unknown }} */ (p).item) === "string") {
    const { item, optional } = /** @type {{ item: string, optional?: unknown }} */ (p);
    return optional === true ? `${item} (optional)` : item;
  }
  throw new Error(`a permission that is neither a string nor { item }: ${JSON.stringify(p)}`);
}

/**
 * What is wrong with a built outside plugin's manifest against its catalogue entry; empty when
 * it can be accepted: its `id` is the entry's, its permissions are exactly the reviewed ones (a
 * missing one too, so the list is the manifest's), and it is not a `power` plugin.
 * @param {{ id: string, permissions: unknown[] }} entry
 * @param {unknown} manifest The parsed plugin.json.
 * @returns {string[]}
 */
export function manifestProblems(entry, manifest) {
  if (typeof manifest !== "object" || manifest === null || Array.isArray(manifest)) return ["plugin.json is not an object"];
  const m = /** @type {{ id?: unknown, version?: unknown, power?: unknown, permissions?: unknown }} */ (manifest);
  /** @type {string[]} */
  const problems = [];
  if (m.id !== entry.id) problems.push(`the manifest's id is ${JSON.stringify(m.id)}, the catalogue's is ${JSON.stringify(entry.id)}`);
  if (typeof m.version !== "string" || m.version === "") problems.push("the manifest has no version");
  if (m.power !== undefined && m.power !== false) {
    problems.push('"power" is set: a native backend runs outside every sandbox, so an outside plugin may not have it');
  }
  if (m.permissions !== undefined && !Array.isArray(m.permissions)) return [...problems, '"permissions" is not a list'];
  try {
    const actual = new Set((m.permissions ?? []).map(permissionKey));
    const reviewed = new Set(entry.permissions.map(permissionKey));
    for (const p of actual) if (!reviewed.has(p)) problems.push(`permission ${p} was not reviewed: add it to the entry through a new review`);
    for (const p of reviewed) if (!actual.has(p)) problems.push(`the reviewed permission ${p} is not in the manifest`);
  } catch (e) {
    problems.push(e instanceof Error ? e.message : String(e));
  }
  return problems;
}

/**
 * Reads the plugin.json in `plugin` and refuses it (a ReleaseError naming every problem) unless
 * manifestProblems finds none. Returns the manifest.
 * @param {{ id: string, permissions: unknown[] }} entry @param {string} plugin The plugin's folder.
 * @returns {{ id: string, version: string }}
 */
export function acceptManifest(entry, plugin) {
  const file = join(plugin, "plugin.json");
  /** @type {unknown} */
  let manifest;
  try {
    manifest = JSON.parse(readFileSync(file, "utf8"));
  } catch (e) {
    fail(`${file} cannot be read: ${e instanceof Error ? e.message : String(e)}`);
  }
  const problems = manifestProblems(entry, manifest);
  if (problems.length > 0) fail(`${entry.id}: ${problems.join("; ")}`);
  return /** @type {{ id: string, version: string }} */ (manifest);
}

/**
 * What is wrong with building `id`: it is not in the list, or another entry could clash with it
 * (an id listed twice; case-insensitive, as a file system sees it).
 * @param {{ id: string }[]} entries @param {string} id
 * @returns {string[]}
 */
export function idProblems(entries, id) {
  const same = entries.filter((e) => e.id.toLowerCase() === id.toLowerCase());
  if (same.length === 0) return [`${id} is not in the catalogue list`];
  if (same.length > 1) return [`${id} clashes with another entry: ${same.map((e) => e.id).join(", ")}`];
  return [];
}
