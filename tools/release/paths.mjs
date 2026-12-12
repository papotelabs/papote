// Where the production release keeps its files and finds its keys, and where it uploads.
//
//   PAPOTE_RELEASE_DIR          the release's root; default %LOCALAPPDATA%\papote-release
//     repo/                     the TUF release repository papote-publish edits (the live copy's master)
//     installers/               the signed installers and their .sig, one pair per version
//     plugins/<papote version>/ the 16 plugin packages that build carried, published by `publish`
//     build/                    scratch (the update key's password check)
//   PAPOTE_RELEASE_KEYS / --keys <dir>   the keys' folder; no default, needed by the commands that sign
//   PAPOTE_RELEASE_SSH          the ssh host of the server; no default, needed by those that reach it
//   PAPOTE_RELEASE_REMOTE_DIR   the served folder on it; default /var/www/releases
//
// Everything here is a pure function of the arguments and environment given, so it is tested.

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { checkout, fail, isInside, option } from "../release-common/common.mjs";
import { ROLES, keyFile } from "../release-common/keys.mjs";

/** The file each key has in the keys' folder. */
export const KEY_FILES = {
  update: "papote-update.key",
  root: "tuf-root.der",
  targets: "tuf-targets.der",
  snapshot: "tuf-snapshot.der",
  timestamp: "tuf-timestamp.der",
};

/**
 * The release's folders, keys' folder and server, from `args` (`--keys`) and `env`.
 * @param {string[]} args @param {NodeJS.ProcessEnv} env
 */
export function settings(args, env) {
  const local = env.LOCALAPPDATA || path.join(os.homedir(), "AppData", "Local");
  const root = path.resolve(env.PAPOTE_RELEASE_DIR || path.join(local, "papote-release"));
  const remoteDir = env.PAPOTE_RELEASE_REMOTE_DIR || "/var/www/releases";
  if (!/^\/[A-Za-z0-9._/-]+$/.test(remoteDir) || remoteDir.split("/").includes("..")) {
    fail(`PAPOTE_RELEASE_REMOTE_DIR ${remoteDir} must be an absolute path of plain characters`);
  }
  const host = env.PAPOTE_RELEASE_SSH || null;
  if (host !== null && !/^[A-Za-z0-9._@-]+$/.test(host)) fail(`PAPOTE_RELEASE_SSH ${host} is not a plain ssh host`);
  const s = {
    root,
    repoDir: path.join(root, "repo"),
    installersDir: path.join(root, "installers"),
    pluginsRoot: path.join(root, "plugins"),
    buildDir: path.join(root, "build"),
    keysDir: keysOption(args, env),
    host,
    remoteDir: remoteDir.replace(/\/+$/, ""),
  };
  if (isInside(s.root, checkout)) {
    fail(`PAPOTE_RELEASE_DIR ${s.root} is inside the checkout: keep the release outside it`);
  }
  return s;
}

/** The keys' folder given, or null. @param {string[]} args @param {NodeJS.ProcessEnv} env */
function keysOption(args, env) {
  const dir = option(args, "keys") ?? env.PAPOTE_RELEASE_KEYS;
  return dir ? path.resolve(dir) : null;
}

/** @typedef {ReturnType<typeof settings>} Settings */

/** The server's ssh host; refuses when PAPOTE_RELEASE_SSH is not set. @param {Settings} s */
export function server(s) {
  if (s.host === null) fail("no release server: set PAPOTE_RELEASE_SSH to its ssh host");
  return s.host;
}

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
    const value = env[name] || inKeysDir(s, KEY_FILES[/** @type {keyof KEY_FILES} */ (r)], hint);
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
  const key = keyFile("the update key", given || inKeysDir(s, KEY_FILES.update, hint), outside(s), hint);
  const pub = path.resolve(env.PAPOTE_UPDATE_PUBKEY || `${key}.pub`);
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
 * build embeds). The feed's base URL is the first.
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
