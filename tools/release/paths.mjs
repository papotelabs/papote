// Where the production release keeps its files and finds its keys, and where it publishes.
//
//   PAPOTE_RELEASE_DIR          the release's root; default %LOCALAPPDATA%\papote-release
//     repo/                     the TUF release repository papote-publish edits (the live copy's master)
//     installers/               the signed installers and their .sig, one pair per version
//     plugins/<papote version>/ the 16 plugin packages that build carried, published by `publish`
//     build/                    scratch (the update key's password check)
//   PAPOTE_RELEASE_KEYS / --keys <dir>   the keys' folder; no default, needed by the commands that sign
//   PAPOTE_RELEASE_PAGES        the clone of papotelabs/releases, the repository GitHub Pages serves
//                               the release repository from (pages.mjs); default C:/projects/papotelabs-releases
//
// Everything here is a pure function of the arguments and environment given, so it is tested.

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { checkout, fail, isInside, option } from "../release-common/common.mjs";
import { ROLES, keyFile } from "../release-common/keys.mjs";

/** Where GitHub Pages serves the release repository (papotelabs/releases' `site/` folder). */
export const PAGES_URL = "https://papotelabs.github.io/releases";
/** The feed's installer addresses: `<this>v<version>/<file>`, an asset of papotelabs/papote's GitHub release. */
export const INSTALLER_BASE = "https://github.com/papotelabs/papote/releases/download/";
/** The clone of papotelabs/releases when PAPOTE_RELEASE_PAGES does not name one. */
export const DEFAULT_PAGES_DIR = "C:/projects/papotelabs-releases";

/** The file each key has in the keys' folder. */
export const KEY_FILES = {
  update: "papote-update.key",
  root: "tuf-root.der",
  targets: "tuf-targets.der",
  snapshot: "tuf-snapshot.der",
  timestamp: "tuf-timestamp.der",
};

/**
 * A path from the environment as Node on Windows must read it. Git Bash converts the paths in a
 * command's arguments but not in environment variables, so \`PAPOTE_RELEASE_KEYS=/c/x\` reaches
 * Node as \`/c/x\`, which it reads as \`C:\c\x\`. A drive path \`/c/...\` becomes \`C:/...\`; any
 * other path starting with one \`/\` (\`/tmp\`, \`/home\`) is refused, as it has no Windows meaning
 * without cygpath.
 * @param {string} p @param {string} what For errors. @param {NodeJS.Platform} [platform]
 */
export function windowsPath(p, what, platform = process.platform) {
  if (platform !== "win32") return p;
  const drive = p.match(/^\/([A-Za-z])(\/.*)?$/);
  if (drive) return `${drive[1].toUpperCase()}:${drive[2] ?? "/"}`;
  if (/^\/(?!\/)/.test(p)) fail(`${what} ${p} is a Git Bash path, which Node cannot read: give a Windows one, e.g. "$(cygpath -m ${p})"`);
  return p;
}

/**
 * The release's folders, keys' folder and Pages clone, from `args` (`--keys`) and `env`.
 * @param {string[]} args @param {NodeJS.ProcessEnv} env
 */
export function settings(args, env) {
  const local = env.LOCALAPPDATA || path.join(os.homedir(), "AppData", "Local");
  const root = path.resolve(env.PAPOTE_RELEASE_DIR ? windowsPath(env.PAPOTE_RELEASE_DIR, "PAPOTE_RELEASE_DIR") : path.join(local, "papote-release"));
  const pagesDir = path.resolve(env.PAPOTE_RELEASE_PAGES ? windowsPath(env.PAPOTE_RELEASE_PAGES, "PAPOTE_RELEASE_PAGES") : DEFAULT_PAGES_DIR);
  const s = {
    root,
    repoDir: path.join(root, "repo"),
    installersDir: path.join(root, "installers"),
    pluginsRoot: path.join(root, "plugins"),
    buildDir: path.join(root, "build"),
    keysDir: keysOption(args, env),
    pagesDir,
  };
  if (isInside(s.root, checkout)) {
    fail(`PAPOTE_RELEASE_DIR ${s.root} is inside the checkout: keep the release outside it`);
  }
  if (isInside(s.pagesDir, checkout) || isInside(s.pagesDir, s.root) || isInside(s.root, s.pagesDir)) {
    fail(`PAPOTE_RELEASE_PAGES ${s.pagesDir} must be a folder of its own, outside the checkout and the release folder`);
  }
  return s;
}

/** The keys' folder given, or null. @param {string[]} args @param {NodeJS.ProcessEnv} env */
function keysOption(args, env) {
  const given = option(args, "keys");
  const dir = given ?? env.PAPOTE_RELEASE_KEYS;
  return dir ? path.resolve(windowsPath(dir, given ? "--keys" : "PAPOTE_RELEASE_KEYS")) : null;
}

/** @typedef {ReturnType<typeof settings>} Settings */

/**
 * `file` in the keys' folder; refuses when no folder was given.
 * @param {Settings} s @param {string} file @param {string} hint What else can name this key.
 */
function inKeysDir(s, file, hint) {
  if (s.keysDir === null) fail(`no keys' folder: ${hint}`);
  return path.join(s.keysDir, file);
}

/** Folders no key may sit in. @param {Settings} s */
function outside(s) {
  return [
    { dir: checkout, what: "the checkout" },
    { dir: s.repoDir, what: "the release repository" },
  ];
}

/**
 * The TUF keys of `roles`, each `PAPOTE_TUF_<ROLE>_KEY` or its file in the keys' folder,
 * checked to exist (never opened).
 * @param {Settings} s @param {NodeJS.ProcessEnv} env @param {string[]} [roles]
 * @returns {Record<string, string>}
 */
export function tufKeys(s, env, roles = ROLES) {
  /** @type {Record<string, string>} */
  const keys = {};
  for (const r of roles) {
    const name = `PAPOTE_TUF_${r.toUpperCase()}_KEY`;
    const hint = `set ${name} or --keys <dir>`;
    const value = env[name] ? windowsPath(env[name], name) : inKeysDir(s, KEY_FILES[/** @type {keyof KEY_FILES} */ (r)], hint);
    keys[r] = keyFile(`the ${r} key`, value, outside(s), hint);
  }
  return keys;
}

/**
 * Papote's update key (TAURI_SIGNING_PRIVATE_KEY, a path, or its file in the keys' folder)
 * and its .pub (PAPOTE_UPDATE_PUBKEY, or the key's path + ".pub").
 * @param {Settings} s @param {NodeJS.ProcessEnv} env
 */
export function updateKey(s, env) {
  const given = env.TAURI_SIGNING_PRIVATE_KEY;
  if (given && (given.includes("\n") || given.length > 400 || /^[A-Za-z0-9+/=]{100,}$/.test(given))) {
    fail("TAURI_SIGNING_PRIVATE_KEY holds a key, not a path: give the key file's path (or unset it)");
  }
  const hint = "set TAURI_SIGNING_PRIVATE_KEY to its path, or --keys <dir>";
  const key = keyFile("the update key", given ? windowsPath(given, "TAURI_SIGNING_PRIVATE_KEY") : inKeysDir(s, KEY_FILES.update, hint), outside(s), hint);
  const pub = path.resolve(env.PAPOTE_UPDATE_PUBKEY ? windowsPath(env.PAPOTE_UPDATE_PUBKEY, "PAPOTE_UPDATE_PUBKEY") : `${key}.pub`);
  if (pub === key) fail("PAPOTE_UPDATE_PUBKEY names the private key: give the .pub");
  return { key, pub };
}

/** Whether the repository has been made. @param {Settings} s */
export function hasRepository(s) {
  return fs.existsSync(path.join(s.repoDir, "metadata", "1.root.json"));
}

/** Refuses when `init` has not run. @param {Settings} s */
export function requireRepository(s) {
  if (!hasRepository(s)) fail(`no release repository in ${s.repoDir}: run \`node tools/release/release.mjs init\` first`);
}

/**
 * The release repositories' addresses, from crates/release-repositories.json (what a release
 * build embeds). `publish` warns when PAGES_URL is not among them: an app built so would never
 * read what this release publishes.
 * @param {string} [file]
 * @returns {string[]}
 */
export function releaseRepositories(file = path.join(checkout, "crates", "release-repositories.json")) {
  /** @type {{ repositories?: unknown }} */
  const doc = JSON.parse(fs.readFileSync(file, "utf8"));
  const list = doc.repositories;
  if (!Array.isArray(list) || list.length === 0 || !list.every((u) => typeof u === "string" && u.startsWith("https://"))) {
    fail(`${file}: "repositories" must be a list of https addresses`);
  }
  return list.map((u) => u.replace(/\/+$/, ""));
}
