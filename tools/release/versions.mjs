// The plugin versions other builds already use, so that preparing a release (prepare.mjs) never
// gives a plugin a number another build of it has. A beta prepared on `dev` and a patch prepared
// on `main` both start from their own branch's manifests, so each must also see the other's:
// - origin/dev and origin/main, both always, fetched first (an unpushed preparation is not seen);
// - the catalogue GitHub Pages serves (<PAGES_URL>/metadata/targets.json), yanked versions included;
// - the local release repository, once made: `publish` signs versions there before `pages` serves them.
// When one of them cannot be read it stops rather than guess.

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fail } from "../release-common/common.mjs";
import { programPath } from "../release-common/which.mjs";
import { bumpPatch } from "./changelog.mjs";
import { fetchBytes } from "./metadata.mjs";
import { hasRepository, PAGES_URL, settings } from "./paths.mjs";

/** The branches whose plugin versions are read, as origin has them. */
export const BRANCHES = ["dev", "main"];

/** @typedef {Map<string, Map<string, string[]>>} Used Plugin id → version → where it is used. */

const STOP = "Nothing was written: fix that, then run prepare.mjs again (RELEASING.md, step 0)";

/** git in `root`, never failing by itself. @param {string} root @param {string[]} args */
function run(root, args) {
  const r = spawnSync(programPath("git"), ["-C", root, ...args], { encoding: "utf8" });
  return { ok: !r.error && r.status === 0, out: r.stdout ?? "", err: (r.stderr || String(r.error ?? "")).trim().replace(/\.$/, "") };
}

/** Records `version` of `id` as used `where`. @param {Used} used @param {string} id @param {string} version @param {string} where */
function add(used, id, version, where) {
  const versions = used.get(id) ?? new Map();
  used.set(id, versions);
  const list = versions.get(version) ?? [];
  if (!list.includes(where)) list.push(where);
  versions.set(version, list);
}

/** JSON.parse, or a refusal naming `label`. @param {string} text @param {string} label */
function parse(text, label) {
  try {
    return JSON.parse(text);
  } catch (e) {
    return fail(`${label} is not JSON (${e instanceof Error ? e.message : String(e)}). ${STOP}`);
  }
}

/**
 * Records in `used` the plugin versions a signed targets.json lists (`plugins/<id>/<version>/<file>`;
 * yanked ones and betas too). Refuses a text that is not JSON or has no `signed.targets` object.
 * @param {string} text @param {string} where Recorded with each version. @param {string} label For errors. @param {Used} used
 */
export function catalogueVersions(text, where, label, used) {
  const targets = parse(text, label)?.signed?.targets;
  if (typeof targets !== "object" || targets === null || Array.isArray(targets)) fail(`${label} has no signed.targets object. ${STOP}`);
  for (const name of Object.keys(targets)) {
    const m = name.match(/^plugins\/([^/]+)\/([^/]+)\/[^/]+$/);
    if (m) add(used, m[1], m[2], where);
  }
}

/**
 * Records the version each of `ids` has on origin/<branch>. A plugin absent from the branch is
 * skipped; a manifest that cannot be read, is not JSON or has no version is refused.
 * @param {string} root @param {string} branch @param {string[]} ids @param {Used} used
 */
function branchVersions(root, branch, ids, used) {
  const ref = `origin/${branch}`;
  for (const id of ids) {
    const file = `plugins/${id}/plugin.json`;
    const listed = run(root, ["ls-tree", "--full-tree", "--name-only", ref, "--", file]);
    if (!listed.ok) fail(`git ls-tree ${ref} -- ${file} failed: ${listed.err}. ${STOP}`);
    if (listed.out.trim() === "") continue;
    const shown = run(root, ["show", `${ref}:${file}`]);
    if (!shown.ok) fail(`${ref}:${file} cannot be read: ${shown.err}. ${STOP}`);
    const version = parse(shown.out, `${ref}:${file}`)?.version;
    if (typeof version !== "string" || version === "") fail(`${ref}:${file} has no version. ${STOP}`);
    add(used, id, version, ref);
  }
}

/**
 * The plugin versions used by origin/dev and origin/main (after fetching both), the published
 * catalogue and the local release repository (when made). Fails, writing nothing, when one of them
 * cannot be read: the fetch, a branch, a manifest, the catalogue (a 404 included) or the local
 * repository's targets.json.
 * @param {{ root: string, ids: string[], fetch?: (url: string) => Promise<Buffer | null>, pagesUrl?: string,
 *   release?: import("./paths.mjs").Settings, now?: () => number }} o
 * @returns {Promise<Used>}
 */
export async function usedVersions({ root, ids, fetch = fetchBytes, pagesUrl = PAGES_URL, release = settings([], process.env), now = Date.now }) {
  const fetched = run(root, ["fetch", "-q", "origin", ...BRANCHES.map((b) => `+refs/heads/${b}:refs/remotes/origin/${b}`)]);
  if (!fetched.ok) {
    fail(`git fetch origin ${BRANCHES.join(" ")} failed: ${fetched.err}. A plugin's new version must be one neither branch uses, so both are read from origin: check the network and that origin has both branches. ${STOP}`);
  }
  /** @type {Used} */
  const used = new Map();
  for (const b of BRANCHES) branchVersions(root, b, ids, used);

  const url = `${pagesUrl}/metadata/targets.json`;
  const label = `the published catalogue (${url})`;
  /** @type {Buffer | null} */
  let bytes;
  try {
    bytes = await fetch(`${url}?t=${now()}`);
  } catch (e) {
    return fail(`${label} cannot be read: ${e instanceof Error ? e.message : String(e)}. Check the network. ${STOP}`);
  }
  if (bytes === null) fail(`${label} answers 404: the published plugin versions cannot be known. ${STOP}`);
  catalogueVersions(bytes.toString("utf8"), "the published catalogue", label, used);

  if (hasRepository(release)) {
    const file = path.join(release.repoDir, "metadata", "targets.json");
    const local = `the local release repository (${file})`;
    /** @type {string} */
    let text;
    try {
      text = fs.readFileSync(file, "utf8");
    } catch (e) {
      return fail(`${local} cannot be read: ${e instanceof Error ? e.message : String(e)}. ${STOP}`);
    }
    catalogueVersions(text, "the local release repository", local, used);
  }
  return used;
}

/**
 * The version a plugin at `from` (x.y.z) takes: the patch above `from` and above every used x.y.z
 * of the same x.y line, compared as numbers (versions of another form are ignored), and the used
 * versions above `from` it skips. Fails when `from` is not x.y.z.
 * @param {string} from @param {Map<string, string[]> | undefined} used Version → where.
 */
export function pickVersion(from, used) {
  bumpPatch(from);
  const [x, y, z] = from.split(".").map(Number);
  let top = z;
  /** @type {{ version: string, where: string[], patch: number }[]} */
  const above = [];
  for (const [version, where] of used ?? []) {
    const m = version.match(/^(\d+)\.(\d+)\.(\d+)$/);
    if (!m || Number(m[1]) !== x || Number(m[2]) !== y) continue;
    const patch = Number(m[3]);
    top = Math.max(top, patch);
    if (patch > z) above.push({ version, where, patch });
  }
  above.sort((a, b) => a.patch - b.patch);
  return { version: `${x}.${y}.${top + 1}`, skipped: above.map(({ version, where }) => ({ version, where })) };
}
