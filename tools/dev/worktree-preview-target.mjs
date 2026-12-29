// The cargo target folder every worktree preview builds into (worktree-preview.mjs) holds one
// checkout's own crates at a time. Cargo names the units of a crate that lies in the workspace's
// folder from its path relative to that folder, and judges them fresh by file times: in a shared
// target folder, a checkout would reuse what another checkout compiled from other sources (a
// compile error at best, another branch's server or plugin, silently, at worst). Third-party
// crates are the same units for every checkout and stay cached.
//
// So the folder keeps a stamp, preview-owners.json: for each cargo workspace built there (named by
// its folder in the checkout: `.`, `plugins`, `plugins/monitor/backend`), the checkout that built
// it last. Before a build, a workspace whose stamp names another checkout, or none, has its own
// crates cleaned there (`cargo clean -p`), then is stamped. The caller holds the build lock.
// Node built-ins only; the disk and cargo are reached through what claimTarget is given, so the
// tests beside it (worktree-preview-target.test.mjs) run it as it is.

import fs from "node:fs";
import { isAbsolute, join, relative, resolve } from "node:path";
import { sameFolder } from "./worktree-preview-lib.mjs";

/** The stamp's name in the shared target folder: it goes when the folder is deleted. */
export const OWNERS_FILE = "preview-owners.json";

/** `cargo clean`'s arguments for where the server's build writes: the dev profile, for the host. */
export const SERVER_LAYOUTS = [[]];

/** The same for a plugin's backend: a release build, a WebAssembly component or (Monitor) a native program. */
export const PLUGIN_LAYOUTS = [["--release", "--target", "wasm32-wasip2"], ["--release"]];

/** @param {unknown} v @returns {v is Record<string, unknown>} */
const isRecord = (v) => typeof v === "object" && v !== null && !Array.isArray(v);

/** Whether `path` is the folder `dir` or lies in it. @param {string} dir @param {string} path */
function within(dir, path) {
  const rel = relative(resolve(dir), resolve(path));
  return !isAbsolute(rel) && rel.split(/[\\/]/)[0] !== "..";
}

/**
 * The crates of a cargo workspace that cargo names by their place in it, from the output of
 * `cargo metadata --no-deps --format-version 1`: its members (a path dependency in the workspace's
 * folder is one), and the path dependencies in that folder its members name (an excluded one is
 * no member). A path dependency outside the folder is named by its full path: never shared.
 * @param {string} text
 * @returns {{ workspaceRoot: string, names: string[], manifests: string[] } | null} `manifests`:
 *   the members' Cargo.toml. Null when the text is not that output.
 */
export function localCrates(text) {
  /** @type {unknown} */ let meta;
  try { meta = JSON.parse(text); } catch { return null; }
  if (!isRecord(meta) || typeof meta.workspace_root !== "string" || !Array.isArray(meta.packages)) return null;
  const workspaceRoot = meta.workspace_root;
  const members = Array.isArray(meta.workspace_members) ? new Set(meta.workspace_members) : null;
  /** @type {Set<string>} */ const names = new Set();
  /** @type {string[]} */ const manifests = [];
  for (const pkg of meta.packages) {
    if (!isRecord(pkg) || typeof pkg.name !== "string" || (members && !members.has(pkg.id))) continue;
    names.add(pkg.name);
    if (typeof pkg.manifest_path === "string") manifests.push(pkg.manifest_path);
    for (const dep of Array.isArray(pkg.dependencies) ? pkg.dependencies : []) {
      if (isRecord(dep) && typeof dep.name === "string" && typeof dep.path === "string" && within(workspaceRoot, dep.path)) names.add(dep.name);
    }
  }
  return { workspaceRoot, names: [...names].sort(), manifests };
}

/**
 * A workspace's name in the stamp: its folder in the checkout, `/`-separated; `.` for the checkout's own.
 * @param {string} root The checkout. @param {string} workspaceRoot
 */
export function workspaceKey(root, workspaceRoot) {
  return relative(resolve(root), resolve(workspaceRoot)).replace(/\\/g, "/") || ".";
}

/**
 * The stamp's content: for each workspace's key, the checkout that built it last. Empty when the
 * file is missing or is not one, so every workspace is cleaned before its next build.
 * @param {string | null} text
 * @returns {Record<string, string>}
 */
export function ownersOf(text) {
  /** @type {unknown} */ let v = null;
  try { v = JSON.parse(text ?? ""); } catch { /* no stamp */ }
  return Object.fromEntries(Object.entries(isRecord(v) ? v : {}).filter(/** @returns {e is [string, string]} */ (e) => typeof e[1] === "string"));
}

/**
 * Whether a workspace's crates in the shared target folder must be cleaned before `root` builds
 * them: nobody is known to have built them last, or another checkout did.
 * @param {string | undefined} owner The stamp's checkout for that workspace.
 * @param {string} root @param {NodeJS.Platform} [platform]
 */
export function cleanNeeded(owner, root, platform = process.platform) {
  return owner === undefined || !sameFolder(owner, root, platform);
}

/**
 * cargo's arguments to clean the crates `names` in each of `layouts`; none when there is no crate.
 * @param {readonly string[]} names @param {readonly (readonly string[])[]} layouts
 */
export function cleanCommands(names, layouts) {
  return names.length ? layouts.map((layout) => ["clean", ...layout, ...names.flatMap((n) => ["-p", n])]) : [];
}

/** A path as a key: two spellings of one file are the same key. @param {string} path */
const fileKey = (path) => (process.platform === "win32" ? resolve(path).toLowerCase() : resolve(path));

/**
 * The stamp file of a shared target folder.
 * @param {string} sharedTarget
 * @returns {{ read: () => string | null, write: (text: string) => void }}
 */
export function ownersFile(sharedTarget) {
  const file = join(sharedTarget, OWNERS_FILE);
  return {
    read: () => { try { return fs.readFileSync(file, "utf8"); } catch { return null; } },
    write: (text) => { fs.mkdirSync(sharedTarget, { recursive: true }); fs.writeFileSync(file, text); },
  };
}

/**
 * Makes the shared target folder `root`'s for the workspaces of `crateDirs`, before they are
 * built there: a workspace another checkout (or nobody known) built last has its own crates
 * cleaned, then is stamped as `root`'s. The stamp is taken away before the clean and written
 * before the build: cut short, a clean leaves a workspace nobody owns (cleaned again), a build
 * leaves this checkout's units and never another's.
 * @param {object} o
 * @param {string} o.root The checkout about to build.
 * @param {readonly string[]} o.crateDirs The crates about to be built: folders holding a Cargo.toml.
 * @param {readonly (readonly string[])[]} o.layouts `cargo clean`'s arguments for where the build writes.
 * @param {(args: string[], cwd: string) => Promise<string>} o.cargo Runs cargo on the shared
 *   target folder in `cwd`; resolves with its stdout, rejects when it fails.
 * @param {{ read: () => string | null, write: (text: string) => void }} o.stamp
 * @param {(text: string) => void} o.say
 */
export async function claimTarget({ root, crateDirs, layouts, cargo, stamp, say }) {
  /** @type {Set<string>} */ const known = new Set();
  for (const dir of crateDirs) {
    const manifest = fileKey(join(dir, "Cargo.toml"));
    if (known.has(manifest)) continue; // a member of a workspace already seen
    const crates = localCrates(await cargo(["metadata", "--no-deps", "--format-version", "1"], dir));
    if (!crates) throw new Error(`cargo metadata named no workspace for ${dir}`);
    known.add(manifest);
    for (const m of crates.manifests) known.add(fileKey(m));
    const key = workspaceKey(root, crates.workspaceRoot);
    const owners = ownersOf(stamp.read());
    const owner = owners[key];
    if (!cleanNeeded(owner, root)) continue;
    delete owners[key];
    stamp.write(JSON.stringify(owners, null, 2));
    const what = key === "." ? "the workspace" : key;
    say(`cleaning the ${crates.names.length} crates of ${what} in the shared target folder (last built by ${owner ?? "an unknown checkout"})…`);
    for (const args of cleanCommands(crates.names, layouts)) await cargo(args, crates.workspaceRoot);
    stamp.write(JSON.stringify({ ...ownersOf(stamp.read()), [key]: root }, null, 2));
  }
}
