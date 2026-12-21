// Papote's production release, run by the person in their own terminal (never by an agent: it
// uses the private keys and the update key's password). See README.md beside it.
//
//   node tools/release/release.mjs init                       the repository, with the four role keys
//   node tools/release/release.mjs build                      the signed installer (+ the listed plugins)
//   node tools/release/release.mjs publish [--notes-file F] [--version V] [--channel stable|beta] [--offline]
//   node tools/release/release.mjs github [--version V] [--channel stable|beta] [--draft] [--repo owner/name]
//                                                             the release on GitHub's Releases page (github.mjs)
//   node tools/release/release.mjs pages [--version V] [--message M] [--no-wait]
//                                                             push to the Pages repository, then read it back (pages.mjs)
//   node tools/release/release.mjs refresh [--only snapshot|timestamp] [--no-push] [--offline]
//   node tools/release/release.mjs status [--remote]          versions and expiry of the metadata
//   node tools/release/release.mjs verify [--version V] [--channel stable|beta] [--repo owner/name]
//                                                             the Pages feed and GitHub's release, read back (verify.mjs)
//   node tools/release/release.mjs timestamp-key              checks the key file is the timestamp key, for the workflow's secret
//
// Every command takes `--keys <dir>`. Keys are paths (paths.mjs): never opened, printed or
// copied here; only papote-publish and the Tauri CLI read them. The one exception is
// timestamp-key, which reads the timestamp key to check its role and prints nothing of it.

import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { channelFor, fail, installerName, isVersion, option, refuseUnknown, runMain, VERSION_FORMS, workspaceVersion } from "../release-common/common.mjs";
import { keyArgs } from "../release-common/keys.mjs";
import { papotePublish } from "../release-common/publish.mjs";
import { putCargoOnPath } from "../release-common/which.mjs";
import { loadList } from "../release-plugins/list.mjs";
import { build } from "./build.mjs";
import { github } from "./github.mjs";
import { checkTimestampKey, sha256 } from "./metadata.mjs";
import { pages, pushPages, syncPages, waitForPages } from "./pages.mjs";
import { INSTALLER_BASE, PAGES_URL, hasRepository, releaseRepositories, requireRepository, settings, tufKeys } from "./paths.mjs";
import { printStatus } from "./status.mjs";
import { verify } from "./verify.mjs";

const USAGE = "give a command: init, build, publish [--notes-file F] [--channel stable|beta], github [--version V] [--channel stable|beta] [--draft], pages, refresh [--only snapshot|timestamp], status [--remote], verify [--version V] [--channel stable|beta], timestamp-key";

/** papote-publish on the release repository, built for release. @param {import("./paths.mjs").Settings} s @param {string[]} args */
const run = (s, args) => papotePublish(s.repoDir, args, { profile: "release" });

/** @param {import("./paths.mjs").Settings} s @param {NodeJS.ProcessEnv} env */
function init(s, env) {
  if (hasRepository(s) || (fs.existsSync(s.repoDir) && fs.readdirSync(s.repoDir).length > 0)) {
    fail(`${s.repoDir} is not empty: init makes a new repository only (a new root would orphan every install's trust)`);
  }
  const k = tufKeys(s, env);
  if (new Set(Object.values(k)).size !== 4) console.warn("warning: some roles share a key file; the release keeps one key per role");
  fs.mkdirSync(s.repoDir, { recursive: true });
  run(s, ["init", "--root-key", k.root, "--targets-key", k.targets, "--snapshot-key", k.snapshot, "--timestamp-key", k.timestamp]);
  console.log(`Made ${s.repoDir}. Next: node tools/release/release.mjs build`);
}

/**
 * Whether `file` is still to be added at `target`, or is published there already with the
 * same or other bytes: a published version is immutable, so publish skips it.
 * @param {string} repoDir @param {string} target `plugins/<id>/<v>/<file>` or `papote/<v>/<file>` @param {string} file
 * @returns {"add" | "same" | "differs"}
 */
export function publishState(repoDir, target, file) {
  const published = path.join(repoDir, "targets", ...target.split("/"));
  if (!fs.existsSync(published)) return "add";
  return sha256(fs.readFileSync(published)) === sha256(fs.readFileSync(file)) ? "same" : "differs";
}

/**
 * What publish does with a plugin package in `state` (publishState): add it, or skip what is
 * published with the same bytes. Throws when the version is published with other bytes: the
 * installer would carry a changed plugin under the same version.
 * @param {"add" | "same" | "differs"} state @param {string} id @param {string} version
 * @returns {"add" | "skip"}
 */
export function pluginAction(state, id, version) {
  if (state === "differs") fail(`${id} ${version} is already published with other bytes: the installer carries a changed plugin under the same version. Raise its version to publish it.`);
  return state === "add" ? "add" : "skip";
}

/** The plugin id and version of a package `<id>-<version>.zip` of a listed id. @param {string} zip @param {string[]} ids */
export function packageOf(zip, ids) {
  const id = ids.filter((i) => zip.startsWith(`${i}-`)).sort((a, b) => b.length - a.length)[0];
  const version = id && zip.slice(id.length + 1, -".zip".length);
  if (!id || !version || !zip.endsWith(".zip")) fail(`${zip} is not a package <id>-<version>.zip of a listed plugin`);
  return { id, version };
}

/** @param {import("./paths.mjs").Settings} s @param {string[]} args @param {NodeJS.ProcessEnv} env */
async function publish(s, args, env) {
  requireRepository(s);
  const version = option(args, "version") ?? workspaceVersion();
  if (!isVersion(version)) fail(`--version ${version} is not ${VERSION_FORMS}`);
  const channel = channelFor(version, option(args, "channel"));
  const notesFile = option(args, "notes-file");
  if (notesFile && !fs.existsSync(notesFile)) fail(`--notes-file ${notesFile} does not exist`);
  const installer = path.join(s.installersDir, installerName(version));
  if (!fs.existsSync(installer) || !fs.existsSync(`${installer}.sig`)) fail(`${installer} or its .sig is missing: run build first`);
  const pluginsDir = path.join(s.pluginsRoot, version);
  const ids = loadList();
  const zips = fs.existsSync(pluginsDir) ? fs.readdirSync(pluginsDir).filter((f) => f.endsWith(".zip")).sort() : [];
  if (zips.length !== ids.length) fail(`${pluginsDir} does not hold the ${ids.length} plugin packages: run build first`);
  const k = tufKeys(s, env, ["targets", "snapshot", "timestamp"]);
  const keys = keyArgs([k.targets, k.snapshot, k.timestamp]);
  if (!releaseRepositories().includes(PAGES_URL)) console.warn(`warning: crates/release-repositories.json does not list ${PAGES_URL}: an app built from it never reads what this release publishes`);
  syncPages(s, { offline: args.includes("--offline") });

  // Every plugin package is checked before anything is added, so a refusal leaves nothing half published.
  const plugins = zips.map((zip) => {
    const { id, version: v } = packageOf(zip, ids);
    const file = path.join(pluginsDir, zip);
    return { id, v, file, action: pluginAction(publishState(s.repoDir, `plugins/${id}/${v}/${zip}`, file), id, v) };
  });

  const release = `papote/${version}/${installerName(version)}`;
  const state = publishState(s.repoDir, release, installer);
  if (state === "differs") fail(`another installer of ${version} is already published: packages are immutable (yank it and publish a new version)`);
  if (state === "same") console.log(`Papote ${version} is already published: skipped.`);
  else run(s, ["add-release", installer, "--channel", channel, ...(notesFile ? ["--notes-file", path.resolve(notesFile)] : ["--notes", `Papote ${version}.`]), ...keys]);

  for (const { id, v, file, action } of plugins) {
    if (action === "add") run(s, ["add-plugin", file, "--channel", channel, "--id", id, "--version", v, ...keys]);
    else console.log(`${id} ${v} is already published: skipped.`);
  }
  run(s, ["feed", "--base-url", PAGES_URL, "--installer-base", INSTALLER_BASE]);
  console.log("Published locally. Next: node tools/release/release.mjs github, then pages");
}

/** @param {import("./paths.mjs").Settings} s @param {string[]} args @param {NodeJS.ProcessEnv} env */
async function refresh(s, args, env) {
  const only = option(args, "only");
  if (only !== undefined && only !== "snapshot" && only !== "timestamp") fail(`--only ${only}: snapshot or timestamp`);
  requireRepository(s);
  const roles = only === "timestamp" ? ["timestamp"] : only === "snapshot" ? ["snapshot", "timestamp"] : ["targets", "snapshot", "timestamp"];
  const k = tufKeys(s, env, roles);
  syncPages(s, { offline: args.includes("--offline") });
  run(s, ["refresh", ...(only ? ["--only", only] : []), ...keyArgs(roles.map((r) => k[r]))]);
  if (args.includes("--no-push")) return console.log("Not pushed (--no-push). Next: node tools/release/release.mjs pages");
  if (await pushPages(s, { message: `Refresh ${roles.join(", ")}` })) await waitForPages(s.repoDir, PAGES_URL);
}

/** Checks the timestamp key is the repository's, and no other role's, before it goes into the workflow's secret. @param {import("./paths.mjs").Settings} s @param {NodeJS.ProcessEnv} env */
function timestampKey(s, env) {
  requireRepository(s);
  const keyPath = tufKeys(s, env, ["timestamp"]).timestamp;
  const id = checkTimestampKey(s.repoDir, keyPath);
  console.log(`${keyPath} is the repository's timestamp key (key id ${id.slice(0, 16)}…), and no other role's: it may go into the secret TUF_TIMESTAMP_KEY.`);
}

async function main() {
  const [command, ...args] = process.argv.slice(2);
  const env = process.env;
  const known = {
    init: { options: ["keys"] },
    build: { options: ["keys"] },
    publish: { options: ["keys", "notes-file", "version", "channel"], flags: ["offline"] },
    github: { options: ["keys", "version", "channel", "repo"], flags: ["draft"] },
    pages: { options: ["keys", "version", "message"], flags: ["no-wait"] },
    refresh: { options: ["keys", "only"], flags: ["no-push", "offline"] },
    status: { options: ["keys"], flags: ["remote"] },
    verify: { options: ["keys", "version", "repo", "channel"] },
    "timestamp-key": { options: ["keys"] },
  };
  if (!command || !(command in known)) fail(USAGE);
  refuseUnknown(args, known[/** @type {keyof known} */ (command)]);
  // cargo off PATH but in rustup's folder: that folder goes on PATH for every step and what it starts.
  const cargoDir = putCargoOnPath(env);
  if (cargoDir) console.log(`cargo is not on PATH: using ${cargoDir}`);
  const s = settings(args, env);
  if (command === "init") init(s, env);
  else if (command === "build") await build(s, env);
  else if (command === "publish") await publish(s, args, env);
  else if (command === "github") await github(s, args, env);
  else if (command === "pages") {
    requireRepository(s);
    await pages(s, args);
    console.log("Next: node tools/release/release.mjs verify");
  } else if (command === "refresh") await refresh(s, args, env);
  else if (command === "verify") await verify(s, args);
  else if (command === "timestamp-key") timestampKey(s, env);
  else await printStatus(s, args.includes("--remote") ? PAGES_URL : undefined);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await runMain("release.mjs", main);
