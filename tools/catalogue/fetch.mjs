// Fetches an outside plugin at its pinned commit, and refuses a build that is not the reviewed one.
// Nothing here runs the plugin's code: that is the build's step, in a CI job.

import { spawnSync } from "node:child_process";
import { existsSync, lstatSync, mkdirSync, readdirSync, realpathSync } from "node:fs";
import { join, resolve } from "node:path";
import { isInside } from "../release-common/common.mjs";
import { launch } from "../release-common/launch.mjs";
import { pathOnlyEnv, tool, withoutSecrets } from "../release-common/which.mjs";

/**
 * Runs a program with no shell and no credential variable; returns its trimmed stdout. Throws when
 * it cannot start or exits non-zero.
 * @param {string} command A program found on PATH. @param {string[]} args @param {string} cwd
 * @returns {string}
 */
export function git(command, args, cwd) {
  const env = pathOnlyEnv({ ...withoutSecrets(process.env), GIT_TERMINAL_PROMPT: "0" });
  const { command: program, shell } = tool(command, env);
  const l = launch(program, args, shell);
  const done = spawnSync(l.file, l.args, { cwd, encoding: "utf8", windowsHide: true, windowsVerbatimArguments: l.windowsVerbatimArguments, env });
  if (done.error) throw new Error(`could not start ${command}: ${done.error.message}`);
  if (done.status !== 0) throw new Error(`${command} ${args.slice(0, 2).join(" ")} failed (exit ${done.status}): ${String(done.stderr).trim()}`);
  return String(done.stdout).trim();
}

/**
 * Clones `repository` into `dir`, which must be new or empty, checks out `commit` and verifies
 * HEAD is exactly it. Returns the plugin's folder inside the clone.
 * @param {{ repository: string, commit: string, path: string }} entry
 * @param {string} dir
 * @param {(command: string, args: string[], cwd: string) => string} [run] Replaceable by a test.
 * @returns {string}
 * @throws {Error} when `dir` holds something, a git step fails, HEAD is not the commit, or the plugin's folder is missing or leaves the clone.
 */
export function fetchPinned(entry, dir, run = git) {
  const root = resolve(dir);
  if (existsSync(root) && readdirSync(root).length > 0) throw new Error(`${root} is not empty: a plugin is fetched into a new, empty folder`);
  mkdirSync(root, { recursive: true });
  run("git", ["init", "--quiet"], root);
  run("git", ["remote", "add", "origin", entry.repository], root);
  run("git", ["fetch", "--quiet", "--depth", "1", "origin", entry.commit], root);
  run("git", ["checkout", "--quiet", "--detach", entry.commit], root);
  const head = run("git", ["rev-parse", "HEAD"], root);
  if (head !== entry.commit) throw new Error(`HEAD is ${head}, not the reviewed commit ${entry.commit}`);
  const plugin = resolve(root, entry.path);
  if (!isInside(plugin, root)) throw new Error(`the path ${entry.path} leaves the repository`);
  if (!existsSync(join(plugin, "plugin.json"))) throw new Error(`${entry.path}/plugin.json does not exist in ${entry.repository} at ${entry.commit}`);
  if (lstatSync(plugin).isSymbolicLink() || !isInside(realpathSync(plugin), realpathSync(root))) throw new Error(`the path ${entry.path} is a link that leaves the repository`);
  return plugin;
}

/**
 * The lockfiles an outside build needs and does not find, from the repository's root and the
 * plugin's folder: pnpm-lock.yaml when there is a package.json (pnpm, frozen), Cargo.lock when
 * there is a Cargo.toml (cargo `--locked`). A Cargo workspace's lock sits at its root, so the
 * plugin's folder and the repository's root are both looked in.
 * @param {string} root The clone's folder. @param {string} plugin The plugin's folder.
 * @returns {string[]} The missing files, as messages; empty when the build can be the reviewed one.
 */
export function lockfileProblems(root, plugin) {
  /** @type {string[]} */
  const problems = [];
  const has = (/** @type {string} */ name) => existsSync(join(plugin, name)) || existsSync(join(root, name));
  const hasCargo = existsSync(join(plugin, "backend", "Cargo.toml")) || existsSync(join(plugin, "Cargo.toml")) || existsSync(join(root, "Cargo.toml"));
  if (has("package.json") && !has("pnpm-lock.yaml")) problems.push("pnpm-lock.yaml is missing: the build cannot be the reviewed one");
  if (hasCargo && !has("Cargo.lock")) problems.push("Cargo.lock is missing: the build cannot be the reviewed one");
  return problems;
}
