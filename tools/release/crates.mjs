// The plugin crates published on crates.io (README.md, "Publishing the plugin crates"): each
// crate's version is read from its Cargo.toml, the crates.io sparse index says whether it is
// already there (it is then skipped, so a re-run resumes and a crate the release did not bump
// does nothing), and the others go out with `cargo publish --locked -p <name>`, one at a time in
// dependency order, each awaited on the index before the next.
//
//   node tools/release/release.mjs crates [--dry-run]
//
// The token is cargo's own: CARGO_REGISTRY_TOKEN in the environment. It is only tested for being
// set (a boolean); it is never read into a value, printed, logged or given as an argument.
// cargo is a real executable, started directly with no shell (release-common/launch.mjs's rule).

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { checkout, fail, ReleaseError } from "../release-common/common.mjs";
import { pathOnlyEnv, programPath } from "../release-common/which.mjs";

/** The variable cargo reads the crates.io token from. */
export const TOKEN_VARIABLE = "CARGO_REGISTRY_TOKEN";

/** The environment variable that makes `publish` skip the crates step (the release test sets it). */
export const SKIP_VARIABLE = "PAPOTE_SKIP_CRATES";

/** How long a published crate may take to show on the index, and how often it is asked. */
export const WAIT_MS = 5 * 60 * 1000;
export const POLL_MS = 5000;

/**
 * @typedef {{ name: string, dir: string, workspace: string, needs: string[] }} Crate
 * `dir`: the crate's folder and `workspace`: the Cargo workspace folder `cargo publish` runs in,
 * both from the checkout's root; `needs`: the crates of this list it depends on.
 */

/** The crates in dependency order: a crate comes after every crate it needs. @type {Crate[]} */
export const CRATES = [
  { name: "papote-plugin-sdk", dir: "crates/papote-plugin-sdk", workspace: ".", needs: [] },
  { name: "papote-plugin-common", dir: "crates/papote-plugin-common", workspace: ".", needs: ["papote-plugin-sdk"] },
  { name: "papote-plugin-support", dir: "plugins/shared/plugin-support", workspace: "plugins", needs: ["papote-plugin-sdk"] },
  { name: "papote-keyed-provider-plugin", dir: "plugins/shared/keyed-provider", workspace: "plugins", needs: ["papote-plugin-sdk", "papote-plugin-support"] },
  { name: "papote-cli-provider-plugin", dir: "plugins/shared/cli-provider", workspace: "plugins", needs: ["papote-plugin-sdk", "papote-plugin-support"] },
  { name: "papote-language-server-plugin", dir: "plugins/shared/language-server", workspace: "plugins", needs: ["papote-plugin-sdk", "papote-plugin-common"] },
];

/** The crate's address on the sparse index (1, 2, 3/<c> and <ab>/<cd> layouts, lower case). @param {string} name */
export function indexUrl(name) {
  const n = name.toLowerCase();
  const where = n.length <= 2 ? `${n.length}` : n.length === 3 ? `3/${n[0]}` : `${n.slice(0, 2)}/${n.slice(2, 4)}`;
  return `https://index.crates.io/${where}/${n}`;
}

/**
 * The `version` of a crate's `[package]`, read from its Cargo.toml.
 * @param {string} root the checkout's root @param {Crate} crate
 * @throws {ReleaseError} when the file has no literal version or says `publish = false`.
 */
export function crateVersion(root, crate) {
  const file = path.join(root, crate.dir, "Cargo.toml");
  const section = fs.readFileSync(file, "utf8").split(/^\[/m).find((s) => s.startsWith("package]")) ?? "";
  if (/^publish\s*=\s*false\b/m.test(section)) fail(`${file} says publish = false`);
  const version = /^version\s*=\s*"([^"]+)"/m.exec(section)?.[1];
  if (!version) fail(`${file} has no [package] version = "x.y.z" to publish`);
  return version;
}

/**
 * Fails, before anything runs, when the token is not set. Only whether it is set is tested: the value is never read.
 * @param {NodeJS.ProcessEnv} env
 * @throws {ReleaseError}
 */
export function requireToken(env) {
  const set = Boolean(env[TOKEN_VARIABLE]);
  if (!set) fail(`${TOKEN_VARIABLE} is not set: it is the crates.io API token (publish-new and publish-update scopes) cargo publishes with; set it in this shell, or skip the crates (--skip-crates, or ${SKIP_VARIABLE}=1 for publish)`);
}

/** @typedef {(url: string) => Promise<{ status: number, text: string }>} FetchIndex */

/** The index fetch: one GET with a deadline. @type {FetchIndex} */
export async function fetchIndex(url) {
  const r = await fetch(url, { headers: { "user-agent": "papote-release (https://github.com/papotelabs/papote)" }, signal: AbortSignal.timeout(30_000) });
  return { status: r.status, text: await r.text() };
}

/**
 * Whether the index lists `name` at `version` (a yanked version counts: crates.io never takes it again).
 * @param {string} name @param {string} version @param {FetchIndex} fetchFn
 * @throws {ReleaseError} when the index cannot be read: an unreadable index is never "not published".
 */
export async function isPublished(name, version, fetchFn) {
  const url = indexUrl(name);
  /** @type {{ status: number, text: string }} */
  let r;
  try {
    r = await fetchFn(url);
  } catch (e) {
    return fail(`cannot read ${url}: ${e instanceof Error ? e.message : String(e)}`);
  }
  if (r.status === 404) return false;
  if (r.status !== 200) return fail(`${url} answers HTTP ${r.status}`);
  return r.text.split("\n").some((line) => {
    try {
      return line.trim() !== "" && JSON.parse(line).vers === version;
    } catch {
      return false;
    }
  });
}

/** @typedef {(name: string, args: string[], cwd: string, env: NodeJS.ProcessEnv) => number} RunCargo */

/** Runs cargo with its output on the terminal; returns its exit code. @type {RunCargo} */
export function runCargo(name, args, cwd, env) {
  const r = spawnSync(programPath("cargo", env), args, { cwd, stdio: "inherit", windowsHide: true, env: pathOnlyEnv(env) });
  if (r.error) fail(`cargo for ${name} did not start: ${r.error.message}`);
  return r.status ?? 1;
}

/** @param {number} ms */
const realSleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

/**
 * Waits until the index lists `name` at `version`, asking every `pollMs`. A read that fails is asked again.
 * @param {string} name @param {string} version
 * @param {{ fetchFn: FetchIndex, now: () => number, sleep: (ms: number) => Promise<void>, waitMs: number, pollMs: number }} o
 * @throws {ReleaseError} when the deadline passes first.
 */
export async function waitForIndex(name, version, { fetchFn, now, sleep, waitMs, pollMs }) {
  const deadline = now() + waitMs;
  let last = "";
  for (;;) {
    try {
      if (await isPublished(name, version, fetchFn)) return;
      last = "";
    } catch (e) {
      if (!(e instanceof ReleaseError)) throw e;
      last = ` (last answer: ${e.message})`;
    }
    if (now() >= deadline) fail(`${name} ${version} is not on the crates.io index after ${Math.round(waitMs / 1000)} s${last}; it may still appear: run the crates step again`);
    await sleep(pollMs);
  }
}

/**
 * @typedef {object} CratesOptions
 * @property {string} [root] the checkout's root @property {NodeJS.ProcessEnv} [env]
 * @property {boolean} [dryRun] @property {FetchIndex} [fetchFn] @property {RunCargo} [run]
 * @property {() => number} [now] @property {(ms: number) => Promise<void>} [sleep]
 * @property {number} [waitMs] @property {number} [pollMs] @property {(line: string) => void} [log]
 */

/**
 * Publishes each crate whose version is not on the index, in order, waiting for the index after
 * each. With `dryRun`, `cargo publish --dry-run` runs for the crates whose needed crates are on
 * the index, and the others are reported as not checked. Crates already published are skipped.
 * @param {CratesOptions} [options]
 * @returns {Promise<{ published: string[], skipped: string[], checked: string[], unchecked: string[] }>}
 * @throws {ReleaseError} with no token set (a real run), an unreadable index or Cargo.toml, a
 *   failed cargo run (naming what was published before it) or a crate that never shows on the index.
 */
export async function publishCrates(options = {}) {
  const { root = checkout, env = process.env, dryRun = false, fetchFn = fetchIndex, run = runCargo, now = Date.now, sleep = realSleep, waitMs = WAIT_MS, pollMs = POLL_MS, log = console.log } = options;
  if (!dryRun) requireToken(env);
  const versions = CRATES.map((c) => crateVersion(root, c));
  const result = { published: /** @type {string[]} */ ([]), skipped: /** @type {string[]} */ ([]), checked: /** @type {string[]} */ ([]), unchecked: /** @type {string[]} */ ([]) };
  const onIndex = new Set();
  for (const [i, crate] of CRATES.entries()) {
    const version = versions[i] ?? "";
    const label = `${crate.name} ${version}`;
    if (await isPublished(crate.name, version, fetchFn)) {
      log(`${label} is already on crates.io: skipped.`);
      onIndex.add(crate.name);
      result.skipped.push(label);
      continue;
    }
    const cwd = path.join(root, crate.workspace);
    if (dryRun) {
      const missing = crate.needs.filter((n) => !onIndex.has(n));
      if (missing.length > 0) {
        log(`${label}: not checked, ${missing.join(", ")} not on the index yet.`);
        result.unchecked.push(label);
      } else if (run(crate.name, ["publish", "--dry-run", "--locked", "-p", crate.name], cwd, env) === 0) {
        log(`${label}: dry run passed.`);
        result.checked.push(label);
      } else fail(`cargo publish --dry-run of ${label} failed`);
      continue;
    }
    log(`Publishing ${label}…`);
    const code = run(crate.name, ["publish", "--locked", "-p", crate.name], cwd, env);
    if (code !== 0) fail(`cargo publish of ${label} failed (exit ${code}); published before it: ${result.published.join(", ") || "none"}. Fix it and run the crates step again: it resumes here`);
    await waitForIndex(crate.name, version, { fetchFn, now, sleep, waitMs, pollMs });
    log(`${label} is on the index.`);
    onIndex.add(crate.name);
    result.published.push(label);
  }
  if (dryRun && result.unchecked.length > 0) log(`Not checked (their crates are not published yet): ${result.unchecked.join(", ")}.`);
  return result;
}
