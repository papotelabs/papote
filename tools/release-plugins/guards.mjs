// Checks the plugin bundle build makes before it builds or deletes anything. Each refusal is a
// ReleaseError.

import { existsSync, readdirSync, statSync } from "node:fs";
import { homedir } from "node:os";
import { join, parse, resolve } from "node:path";
import { fail, isInside } from "../release-common/common.mjs";

/** The file the build leaves in a bundle folder it made: only such a folder is emptied again. */
export const MARKER = ".papote-bundle";

/**
 * One key path from environment variable `name`, checked: an existing file outside the checkout
 * (a folder on another drive is outside it). Undefined when unset.
 * @param {NodeJS.ProcessEnv} env @param {string} name @param {string} checkout
 * @returns {string | undefined}
 * @throws {import("../release-common/common.mjs").ReleaseError} when the key is missing or inside the checkout.
 */
export function keyPath(env, name, checkout) {
  const value = env[name];
  if (!value) return undefined;
  const path = resolve(value);
  if (!existsSync(path) || !statSync(path).isFile()) fail(`${name} must be the path of an existing key file`);
  if (isInside(path, checkout)) fail(`${name} is inside the checkout: keep keys outside it`);
  return path;
}

/** The environment variables that name a TUF key. */
export const KEY_VARS = ["PAPOTE_TUF_KEY", "PAPOTE_TUF_ROOT_KEY", "PAPOTE_TUF_TARGETS_KEY", "PAPOTE_TUF_SNAPSHOT_KEY", "PAPOTE_TUF_TIMESTAMP_KEY"];

/**
 * Checks every key variable at once, so a bad one fails before the build starts.
 * @param {NodeJS.ProcessEnv} env @param {string} checkout
 */
export function checkKeyPaths(env, checkout) {
  for (const name of KEY_VARS) keyPath(env, name, checkout);
}

/**
 * Refuses an `--out` folder the build must not empty: a drive root, the checkout or a folder
 * holding it, the home folder or a folder holding it, or a non-empty folder without MARKER
 * (except `owned`, the build's own default folder).
 * @param {string} out @param {{ checkout: string, home?: string, owned?: string }} where
 */
export function checkOutDir(out, { checkout, home = homedir(), owned }) {
  const dir = resolve(out);
  if (parse(dir).root === dir) fail(`--out ${dir} is a drive root: refusing to empty it`);
  if (isInside(checkout, dir)) fail(`--out ${dir} is or holds the checkout: refusing to empty it`);
  if (home && isInside(home, dir)) fail(`--out ${dir} is or holds the home folder: refusing to empty it`);
  if (!existsSync(dir)) return;
  if (owned && resolve(owned) === dir) return;
  if (!statSync(dir).isDirectory()) fail(`--out ${dir} is not a folder`);
  if (readdirSync(dir).length > 0 && !existsSync(join(dir, MARKER))) {
    fail(`--out ${dir} is not empty and has no ${MARKER} file from an earlier build: refusing to empty it`);
  }
}
