// The release test's steps that use keys, run by the person (never by an agent):
//
//   node tools/release-test/release.mjs versions                  prints N and N+1
//   node tools/release-test/release.mjs init                      makes the TUF repository
//   node tools/release-test/release.mjs build [--version V|next]  a signed installer (default N)
//   node tools/release-test/release.mjs publish --version V|next [--channel C]
//                                                                 add-release, then feed
//                                                                 (the channel follows the version: x.y.z-beta.N is beta)
//   node tools/release-test/release.mjs plugins <zip|id>... [--channel C]
//                                                                 plugin packages alone, no installer (README, section 7b)
//
// Keys are given by PATH in environment variables and never read here (see README.md):
//   TAURI_SIGNING_PRIVATE_KEY           Papote's update key file (tauri signer generate -w)
//   TAURI_SIGNING_PRIVATE_KEY_PASSWORD  its password (unset: the Tauri CLI decides; see README)
//   PAPOTE_UPDATE_PUBKEY                the .pub file; default: the key's path + ".pub"
//   PAPOTE_TUF_KEY                      one Ed25519 DER key for every TUF role, or per role:
//   PAPOTE_TUF_ROOT_KEY, PAPOTE_TUF_TARGETS_KEY, PAPOTE_TUF_SNAPSHOT_KEY, PAPOTE_TUF_TIMESTAMP_KEY
//
// The build compiles PAPOTE_RELEASE_URL=https://localhost:<PORT or 8443> into the app and
// merges the public key and the version through `tauri build --config <file>`, so no file of
// the checkout changes. Only the public key is read, to put it in that file.
// The production release is tools/release; both share tools/release-common.

import fs from "node:fs";
import path from "node:path";
import { channelFor, fail, installerName, isVersion, option, runMain, VERSION_FORMS, workspaceVersion } from "../release-common/common.mjs";
import { ROLES, keyArgs, keyFile, minisignPublicKey } from "../release-common/keys.mjs";
import { papotePublish } from "../release-common/publish.mjs";
import { tauriBuild } from "../release-common/tauri-build.mjs";
import { addPlugins, parsePluginsArgs, planPlugins } from "../release/plugins.mjs";
import { buildDir, checkout, installersDir, releaseUrl, repoDir } from "./paths.mjs";

const outside = [
  { dir: checkout, what: "the checkout" },
  { dir: repoDir, what: "the release repository" },
];

/** N+1: N with its patch number raised, or its beta number for an x.y.z-beta.N. */
function nextVersion() {
  const m = workspaceVersion().match(/^(\d+)\.(\d+)\.(\d+)(?:-beta\.(\d+))?$/);
  if (!m) fail(`cannot raise ${workspaceVersion()}: not ${VERSION_FORMS}`);
  return m[4] === undefined ? `${m[1]}.${m[2]}.${Number(m[3]) + 1}` : `${m[1]}.${m[2]}.${m[3]}-beta.${Number(m[4]) + 1}`;
}

/** @param {string[]} args @param {string} [fallback] */
function versionArg(args, fallback) {
  const v = option(args, "version") ?? fallback;
  if (v === undefined) fail("give --version <x.y.z> or --version next");
  if (v === "next") return nextVersion();
  if (!isVersion(v)) fail(`--version ${v} is not ${VERSION_FORMS}`);
  return v;
}

/** The path in env var `name`, checked to be a key file outside the checkout and the repository. @param {string} name */
function keyPath(name, { optional = false } = {}) {
  const value = process.env[name];
  if (!value) {
    if (optional) return undefined;
    fail(`set ${name} to the PATH of the key file (see tools/release-test/README.md)`);
  }
  return keyFile(name, value, outside);
}

/** The TUF keys: one shared key, or one per role, a role without its own taking the shared one. */
function tufKeys() {
  const shared = keyPath("PAPOTE_TUF_KEY", { optional: true });
  /** @type {Record<string, string>} */
  const keys = {};
  for (const r of ROLES) {
    const k = keyPath(`PAPOTE_TUF_${r.toUpperCase()}_KEY`, { optional: true }) ?? shared;
    if (!k) fail(`no ${r} key: set PAPOTE_TUF_KEY, or PAPOTE_TUF_${r.toUpperCase()}_KEY`);
    keys[r] = k;
  }
  return keys;
}

function init() {
  const k = tufKeys();
  fs.mkdirSync(repoDir, { recursive: true });
  papotePublish(repoDir, [
    "init",
    "--root-key", k.root,
    "--targets-key", k.targets,
    "--snapshot-key", k.snapshot,
    "--timestamp-key", k.timestamp,
  ]);
}

/** @param {string[]} args */
function build(args) {
  const version = versionArg(args, workspaceVersion());
  const privateKey = keyPath("TAURI_SIGNING_PRIVATE_KEY");
  const pubPath = path.resolve(process.env.PAPOTE_UPDATE_PUBKEY || `${privateKey}.pub`);
  if (pubPath === privateKey) fail("PAPOTE_UPDATE_PUBKEY names the private key: give the .pub");
  const pubkey = minisignPublicKey(pubPath);
  if (process.env.TAURI_SIGNING_PRIVATE_KEY_PASSWORD === undefined) {
    console.log("TAURI_SIGNING_PRIVATE_KEY_PASSWORD is not set: the Tauri CLI may ask for it.");
  }

  fs.mkdirSync(buildDir, { recursive: true });
  const config = path.join(buildDir, `tauri-${version}.json`);
  const merge = { version, plugins: { updater: { pubkey } } };
  fs.writeFileSync(config, `${JSON.stringify(merge, null, 2)}\n`);

  const { installer, minutes } = tauriBuild({
    version,
    config,
    installersDir,
    describe: `updating from ${releaseUrl}`,
    env: { ...process.env, PAPOTE_RELEASE_URL: releaseUrl, TAURI_SIGNING_PRIVATE_KEY: privateKey },
  });
  console.log(`Built in ${minutes} min: ${installer} (and its .sig).`);
}

/** @param {string[]} args */
function publishRelease(args) {
  const version = versionArg(args);
  const channel = channelFor(version, option(args, "channel"));
  const installer = path.join(installersDir, installerName(version));
  if (!fs.existsSync(installer) || !fs.existsSync(`${installer}.sig`)) {
    fail(`${installer} or its .sig is missing: run \`release.mjs build --version ${version}\``);
  }
  const k = tufKeys();
  papotePublish(repoDir, [
    "add-release", installer, "--channel", channel,
    "--notes", `Release test: Papote ${version}.`, ...keyArgs([k.targets, k.snapshot, k.timestamp]),
  ]);
  papotePublish(repoDir, ["feed", "--base-url", releaseUrl]);
}

/**
 * `plugins <zip|id>... [--channel C]`: packages added with the production command's checks and
 * `add-plugin` arguments (publisher and reviewed from tools/catalogue/catalogue.json), then the
 * metadata re-signed. No pages and no push: the test repository is served from this machine.
 * @param {string[]} args
 */
function publishPlugins(args) {
  const { targets, channel } = parsePluginsArgs(args);
  const planned = planPlugins(targets);
  const k = tufKeys();
  const keys = keyArgs([k.targets, k.snapshot, k.timestamp]);
  addPlugins(planned, { channel, repoDir, keys, run: (a) => papotePublish(repoDir, a) });
}

await runMain("release.mjs", () => {
  const [command, ...rest] = process.argv.slice(2);
  switch (command) {
    case "versions":
      console.log(`N = ${workspaceVersion()}  N+1 = ${nextVersion()}`);
      break;
    case "init":
      init();
      break;
    case "build":
      build(rest);
      break;
    case "publish":
      publishRelease(rest);
      break;
    case "plugins":
      publishPlugins(rest);
      break;
    default:
      fail("give a command: versions, init, build [--version V|next], publish --version V|next, plugins <zip|id>... [--channel C]");
  }
});
