// Helpers shared by the release scripts: tools/release-test (the local end-to-end test) and
// tools/release (the production release). Nothing here reads a private key.

import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

/** The checkout's root (tools/release-common/../..). */
export const checkout = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..", "..");

/** A refusal meant for the person: printed as one line, no stack, exit 1. */
export class ReleaseError extends Error {}

/** Throws a ReleaseError. @param {string} message @returns {never} */
export function fail(message) {
  throw new ReleaseError(message);
}

/**
 * Runs a script's `main`, printing a ReleaseError as `<prefix>: <message>` and exiting 1. Other
 * errors are bugs and keep their stack.
 * @param {string} prefix @param {() => unknown} main
 */
export async function runMain(prefix, main) {
  try {
    await main();
  } catch (e) {
    if (!(e instanceof ReleaseError)) throw e;
    console.error(`${prefix}: ${e.message}`);
    process.exit(1);
  }
}

/** The value of `--name` in `args`, or undefined. @param {string[]} args @param {string} name */
export function option(args, name) {
  const i = args.indexOf(`--${name}`);
  if (i === -1) return undefined;
  const value = args[i + 1];
  if (value === undefined || value.startsWith("--")) fail(`--${name} needs a value`);
  return value;
}

/**
 * Refuses an argument that is not one of `known` (`--name` options, which take a value, and
 * flags, which do not), so a typo is not silently ignored.
 * @param {string[]} args @param {{ options?: string[], flags?: string[] }} known
 */
export function refuseUnknown(args, { options = [], flags = [] }) {
  for (let i = 0; i < args.length; i++) {
    const a = args[i] ?? "";
    if (options.includes(a.replace(/^--/, "")) && a.startsWith("--")) {
      i++;
      continue;
    }
    if (a.startsWith("--") && flags.includes(a.slice(2))) continue;
    fail(`unknown argument ${a}`);
  }
}

/** Whether `p` is inside `dir` (or is it). @param {string} p @param {string} dir */
export function isInside(p, dir) {
  const rel = path.relative(path.resolve(dir), path.resolve(p));
  return rel === "" || (!rel.startsWith("..") && !path.isAbsolute(rel));
}

/** Whether `p` names an existing file. @param {string} p */
export function isFile(p) {
  try {
    return fs.statSync(p).isFile();
  } catch {
    return false;
  }
}

/** What a refusal says a version must look like. */
export const VERSION_FORMS = "x.y.z or x.y.z-beta.N";

/** Whether `v` is `x.y.z` (stable) or `x.y.z-beta.N` (beta, N ≥ 1): nothing else. @param {string} v */
export function isVersion(v) {
  return /^\d+\.\d+\.\d+$/.test(v) || /^\d+\.\d+\.\d+-beta\.[1-9]\d*$/.test(v);
}

/** Whether `v` is a beta version (`x.y.z-beta.N`). @param {string} v */
export function isBeta(v) {
  return /^\d+\.\d+\.\d+-beta\.[1-9]\d*$/.test(v);
}

/** The channel a version belongs to: beta for `x.y.z-beta.N`, else stable. @param {string} v @returns {"stable" | "beta"} */
export function channelOf(v) {
  return isBeta(v) ? "beta" : "stable";
}

/**
 * The channel of `version`, from `--channel` when given: it must agree with the version (a beta
 * version is on beta, a plain one on stable).
 * @param {string} version @param {string | undefined} given @returns {"stable" | "beta"}
 */
export function channelFor(version, given) {
  if (given !== undefined && given !== "stable" && given !== "beta") fail(`--channel ${given}: stable or beta`);
  const channel = channelOf(version);
  if (given !== undefined && given !== channel) {
    fail(`--channel ${given} contradicts version ${version}, which is on ${channel} (${isBeta(version) ? "x.y.z-beta.N is beta" : "a plain x.y.z is stable"})`);
  }
  return channel;
}

/**
 * The workspace's version (`[workspace.package] version` in Cargo.toml), which papote-app
 * takes: tauri.conf.json sets none.
 * @param {string} [cargoToml]
 */
export function workspaceVersion(cargoToml = path.join(checkout, "Cargo.toml")) {
  const text = fs.readFileSync(cargoToml, "utf8");
  const section = text.split(/^\[workspace\.package\]\s*$/m)[1];
  const m = section && section.split(/^\[/m)[0]?.match(/^version\s*=\s*"([^"]+)"/m);
  const version = m?.[1];
  if (version === undefined) fail(`no version under [workspace.package] in ${cargoToml}`);
  return version;
}

/** The installer a Tauri NSIS build names after `version`. @param {string} version */
export function installerName(version) {
  return `Papote_${version}_x64-setup.exe`;
}
