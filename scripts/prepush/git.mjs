// What the branch changed, from git: the changed files (committed, staged, unstaged and untracked)
// against the merge base with the base ref, and the main check (how far behind, conflicts).
import { missingNotes, run } from "./exec.mjs";

/**
 * @typedef {{ path: string, status: "A" | "M" | "D" }} Change
 */

/**
 * Reads `git diff --name-status -z --no-renames`: `STATUS\0path\0` pairs. A rename shows as a
 * deletion and an addition, so each side is judged on its own.
 * @param {string} out
 * @returns {Change[]}
 */
export function parseNameStatus(out) {
  const tokens = out.split("\0");
  /** @type {Change[]} */
  const changes = [];
  for (let i = 0; i + 1 < tokens.length; i += 2) {
    const letter = tokens[i].trim().charAt(0);
    const path = tokens[i + 1];
    if (path === "") continue;
    changes.push({ path, status: letter === "A" ? "A" : letter === "D" ? "D" : "M" });
  }
  return changes;
}

/**
 * Reads `git ls-files -z --others` as added files.
 * @param {string} out
 * @returns {Change[]}
 */
export function parseUntracked(out) {
  return out.split("\0").filter((p) => p !== "").map((path) => ({ path, status: /** @type {const} */ ("A") }));
}

/**
 * The changes of both lists by path, the tracked one winning.
 * @param {Change[]} tracked
 * @param {Change[]} untracked
 * @returns {Change[]}
 */
export function mergeChanges(tracked, untracked) {
  const seen = new Set(tracked.map((c) => c.path));
  return [...tracked, ...untracked.filter((c) => !seen.has(c.path))].sort((a, b) => a.path.localeCompare(b.path));
}

/**
 * Runs git in `cwd`, output captured.
 * @param {string} cwd
 * @param {string[]} args
 * @returns {{ code: number, stdout: string }}
 */
export function git(cwd, args) {
  const { code, stdout } = run("git", ["-c", "core.quotepath=off", ...args], { cwd, capture: true });
  return { code, stdout };
}

/**
 * Why git cannot be started from `cwd` (its name and the folders searched), or null when it can.
 * @param {string} cwd
 * @returns {string[] | null}
 */
export function gitMissing(cwd) {
  const r = run("git", ["--version"], { cwd, capture: true });
  return r.missing ? missingNotes(r) : null;
}

/**
 * `git fetch origin <branch>`; a failure (offline, no remote) is ignored.
 * @param {string} cwd
 * @param {string} base a ref such as `origin/dev`
 */
export function fetchBase(cwd, base) {
  const m = /^origin\/(.+)$/u.exec(base);
  if (m) git(cwd, ["fetch", "--quiet", "origin", m[1]]);
}

/**
 * The commit where HEAD left `base`, or null when `base` does not resolve.
 * @param {string} cwd
 * @param {string} base
 * @returns {string | null}
 */
export function mergeBase(cwd, base) {
  const r = git(cwd, ["merge-base", "HEAD", base]);
  return r.code === 0 ? r.stdout.trim() : null;
}

/**
 * Every file changed between `mergeBaseSha` and the working tree.
 * @param {string} cwd
 * @param {string} mergeBaseSha
 * @returns {Change[]}
 * @throws {Error} when a git command fails
 */
export function changedFiles(cwd, mergeBaseSha) {
  const tracked = git(cwd, ["diff", "--name-status", "-z", "--no-renames", mergeBaseSha, "--"]);
  if (tracked.code !== 0) throw new Error(`git diff --name-status failed (exit ${tracked.code})`);
  const others = git(cwd, ["ls-files", "-z", "--others", "--exclude-standard"]);
  if (others.code !== 0) throw new Error(`git ls-files failed (exit ${others.code})`);
  return mergeChanges(parseNameStatus(tracked.stdout), parseUntracked(others.stdout));
}

/**
 * The diff of the branch against `mergeBaseSha` with no context, for the added lines.
 * @param {string} cwd
 * @param {string} mergeBaseSha
 * @returns {string}
 */
export function diffText(cwd, mergeBaseSha) {
  const r = git(cwd, ["diff", "-U0", "--no-color", "--no-ext-diff", "--no-renames", mergeBaseSha, "--"]);
  if (r.code !== 0) throw new Error(`git diff failed (exit ${r.code})`);
  return r.stdout;
}

/**
 * How many commits `base` has that HEAD lacks, and whether merging it conflicts (`git merge-tree`
 * writes no file of the working tree).
 * @param {string} cwd
 * @param {string} base
 * @returns {{ behind: number, conflict: boolean, files: string[], unknown: boolean }}
 */
export function mainStatus(cwd, base) {
  const count = git(cwd, ["rev-list", "--count", `HEAD..${base}`]);
  const behind = count.code === 0 ? Number.parseInt(count.stdout.trim(), 10) : 0;
  const tree = git(cwd, ["merge-tree", "--write-tree", "--name-only", "HEAD", base]);
  if (tree.code === 0) return { behind, conflict: false, files: [], unknown: false };
  if (tree.code !== 1) return { behind, conflict: false, files: [], unknown: true };
  const files = tree.stdout.split("\n").slice(1).map((l) => l.trim());
  const end = files.indexOf("");
  return { behind, conflict: true, files: end < 0 ? files : files.slice(0, end), unknown: false };
}
