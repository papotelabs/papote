// The pure parts of worktree-preview.mjs: names, decisions and the lines read from papote-dev.mjs.
// Node built-ins only, nothing here touches the disk or starts a process, so the tests beside it
// (worktree-preview.test.mjs) run them as they are.

import { createHash } from "node:crypto";
import { basename, dirname, resolve } from "node:path";

/** What every plugin's build reads besides its own folder, repository-relative, `/`-separated. */
export const COMMON_INPUTS = [
  "packages", "bindings", "pnpm-lock.yaml", "pnpm-workspace.yaml", "Cargo.toml", ".cargo",
  "rust-toolchain.toml", "rust-toolchain", "crates/papote-plugin-sdk", "crates/papote-plugin-common",
  "crates/papote-plugin-runner/wit", "plugins/shared", "plugins/.cargo",
];

/**
 * What papote-server and papote-plugin-runner are built from. Workspace crates are hashed by their
 * path relative to the workspace, so every checkout builds them as the same units in the shared
 * target folder, each build replacing another checkout's (cleaned first, worktree-preview-target.mjs):
 * a checkout whose Rust sources did not change since its own copy of the server was built skips
 * cargo altogether. docs/use-cases is compiled into papote-core (`include_str!`, the pages of its
 * `workspaces` guide): without it here, a checkout that changed a page would keep its old server.
 */
export const RUST_INPUTS = ["crates", "docs/use-cases", "Cargo.toml", "Cargo.lock", ".cargo", "rust-toolchain.toml", "rust-toolchain"];

/**
 * One fingerprint of files given as [path, content hash], in any order.
 * @param {Iterable<[string, string]>} files
 */
export function fingerprintOf(files) {
  return createHash("sha256").update([...files].map(([p, h]) => `${p}\0${h}`).sort().join("\n")).digest("hex");
}

/**
 * The main checkout of a repository from `git rev-parse --git-common-dir` (absolute): the folder
 * holding that `.git`. Null when the common folder is not a `.git` (a bare repository).
 * @param {string} commonDir
 * @returns {string | null}
 */
export function mainCheckoutOf(commonDir) {
  const clean = resolve(commonDir.trim());
  return basename(clean).toLowerCase() === ".git" ? dirname(clean) : null;
}

/**
 * Whether two folders are the same, as the system compares them (case-insensitive on Windows).
 * @param {string} a @param {string} b @param {NodeJS.Platform} [platform]
 */
export function sameFolder(a, b, platform = process.platform) {
  const norm = (/** @type {string} */ p) => {
    const r = resolve(p).replace(/[\\/]+$/, "");
    return platform === "win32" ? r.toLowerCase().replace(/\//g, "\\") : r;
  };
  return norm(a) === norm(b);
}

/**
 * The preview folder's name for a checkout: its folder name, made safe, and a short hash of its
 * full path, so two worktrees of the same name in different places never share one.
 * @param {string} root @param {NodeJS.Platform} [platform]
 */
export function previewName(root, platform = process.platform) {
  let full = resolve(root).replace(/[\\/]+$/, "");
  if (platform === "win32") full = full.toLowerCase().replace(/\//g, "\\");
  const name = basename(full).replace(/[^A-Za-z0-9._-]+/g, "-").slice(0, 40).replace(/^[.-]+|[.-]+$/g, "") || "checkout";
  return `${name}-${createHash("sha256").update(full).digest("hex").slice(0, 8)}`;
}

/** The line an agent waits for. @param {number} port */
export function readyLine(port) {
  return `papote preview: ready on http://127.0.0.1:${port}/`;
}

/**
 * @typedef {{ kind: "ready", serverPort: number, url: string }
 *   | { kind: "failed", reason: string }
 *   | { kind: "port-in-use" }} DevEvent
 */

/**
 * What a line papote-dev.mjs printed says, or null when it says nothing the preview acts on.
 * @param {string} line
 * @returns {DevEvent | null}
 */
export function readDevLine(line) {
  const text = line.trim();
  const ready = /^papote dev: papote-server on 127\.0\.0\.1:(\d+); open (http:\/\/127\.0\.0\.1:\d+\/)/.exec(text);
  if (ready) return { kind: "ready", serverPort: Number(ready[1]), url: ready[2] ?? "" };
  if (/^papote dev: .*(?:is already in use|EADDRINUSE)/.test(text)) return { kind: "port-in-use" };
  const failed = /^papote dev: Papote couldn't start: (.*?)(?:\s*Retry from the page, or Ctrl\+C\.)?$/.exec(text);
  if (failed) return { kind: "failed", reason: failed[1] ?? "unknown" };
  return null;
}

/**
 * Whether `pnpm install` must run: no install yet, or the lockfile or a workspace package.json
 * changed after it.
 * @param {{ modulesMtime: number | null, inputMtimes: number[], shellInstalled: boolean }} state
 *   `modulesMtime`: node_modules/.modules.yaml's mtime, null when missing.
 */
export function installNeeded({ modulesMtime, inputMtimes, shellInstalled }) {
  if (modulesMtime === null || !shellInstalled) return true;
  return inputMtimes.some((m) => m > modulesMtime);
}

/**
 * Whether a build output is missing or older than its newest input.
 * @param {number} newestInput @param {number | null} newestOutput null when there is none.
 */
export function outputStale(newestInput, newestOutput) {
  return newestOutput === null || newestInput > newestOutput;
}

/**
 * The repository-relative path's group: the plugin folder it lies in (`plugins/<id>/…`), or null
 * for a common input or anything else.
 * @param {string} path `/`-separated.
 * @param {ReadonlySet<string>} ids
 */
export function pluginOf(path, ids) {
  const m = /^plugins\/([^/]+)\//.exec(path);
  return m && ids.has(m[1] ?? "") ? (m[1] ?? null) : null;
}

/**
 * A source file's hash, line endings aside: a main checkout made with `core.autocrlf` has CRLF
 * where a worktree Papote's Git plugin made (without the person's ~/.gitconfig) has LF, for the
 * same commit.
 * @param {Buffer} content
 */
export function contentHash(content) {
  return createHash("sha1").update(content.toString("latin1").replace(/\r\n/g, "\n"), "latin1").digest("hex");
}

/**
 * One fingerprint per plugin from its files' hashes: its own files, and the common inputs every
 * plugin shares. Files outside both are ignored.
 * @param {Iterable<[string, string]>} files [repository-relative path, content hash]
 * @param {readonly string[]} ids
 * @returns {Map<string, string>}
 */
export function pluginFingerprints(files, ids) {
  const known = new Set(ids);
  const isCommon = (/** @type {string} */ p) => COMMON_INPUTS.some((c) => p === c || p.startsWith(`${c}/`));
  /** @type {Map<string, string[]>} */
  const groups = new Map([["", []], ...ids.map((id) => /** @type {[string, string[]]} */ ([id, []]))]);
  for (const [path, hash] of files) {
    const key = isCommon(path) ? "" : pluginOf(path, known);
    if (key !== null) groups.get(key)?.push(`${path}\0${hash}`);
  }
  const digest = (/** @type {string[]} */ rows) => createHash("sha256").update(rows.sort().join("\n")).digest("hex");
  const common = digest(groups.get("") ?? []);
  return new Map(ids.map((id) => [id, digest([`common\0${common}`, ...(groups.get(id) ?? [])])]));
}

/**
 * @typedef {object} PluginState
 * @property {string} id
 * @property {string} fingerprint This checkout's sources.
 * @property {boolean} hasDist This checkout has a dist/.
 * @property {string | undefined} stamp The fingerprint the dist/ here was made from, if known.
 * @property {string | null} mainFingerprint The main checkout's sources; null when there is no other main checkout.
 * @property {boolean} mainHasDist
 */

/**
 * What to do for a plugin's dist/: keep it (made from these very sources), copy the main
 * checkout's (same sources there, and a dist), or build it here.
 * @param {PluginState} p
 * @returns {{ action: "keep" | "copy" | "build", why: string }}
 */
export function pluginAction(p) {
  if (p.hasDist && p.stamp === p.fingerprint) return { action: "keep", why: "already prepared from these sources" };
  if (p.mainFingerprint === null) {
    // The main checkout itself: its dist is what `pnpm build:plugins` made; build only when missing.
    return p.hasDist ? { action: "keep", why: "the main checkout's own dist" } : { action: "build", why: "no dist" };
  }
  if (p.mainFingerprint === p.fingerprint && p.mainHasDist) return { action: "copy", why: "same sources as the main checkout" };
  return { action: "build", why: p.mainFingerprint === p.fingerprint ? "the main checkout has no dist" : "its sources differ from the main checkout's" };
}

/**
 * Whether a folder is confirmed gone: it answers ENOENT and some ancestor of it is reachable.
 * Any other error (EACCES, EIO, an unreachable drive whose root answers ENOENT or an error)
 * is "unknown", so false: a preview's data is never deleted on a guess.
 * @param {string} path
 * @param {(p: string) => unknown} stat throws like fs.statSync
 * @returns {boolean}
 */
export function confirmedGone(path, stat) {
  let current = path;
  for (;;) {
    try {
      stat(current);
      return current !== path;
    } catch (e) {
      if (/** @type {{ code?: unknown }} */ (e)?.code !== "ENOENT") return false;
    }
    const parent = dirname(current);
    if (parent === current) return false;
    current = parent;
  }
}

/**
 * Whether a build lock left by `holder` still holds: its process lives and it is not absurdly
 * old (a reused pid).
 * @param {{ pid: number, at: number } | null} holder null when the file cannot be read.
 * @param {{ alive: boolean, now: number, fileMtime: number }} facts
 */
export function lockHeld(holder, { alive, now, fileMtime }) {
  const SIX_HOURS = 6 * 60 * 60 * 1000;
  if (holder === null) return now - fileMtime < 60_000; // being written; else garbage
  return alive && now - holder.at < SIX_HOURS;
}

/** `1m05s`, `42s`. @param {number} ms */
export function formatDuration(ms) {
  const s = Math.round(ms / 1000);
  return s < 60 ? `${s}s` : `${Math.floor(s / 60)}m${String(s % 60).padStart(2, "0")}s`;
}

/** The last `n` non-empty lines of a text. @param {string} text @param {number} n */
export function tailLines(text, n) {
  return text.split(/\r?\n/).filter((l) => l.trim() !== "").slice(-n);
}
