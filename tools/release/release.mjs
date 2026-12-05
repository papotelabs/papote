// Papote's production release, run by the person in their own terminal (never by an agent: it
// uses the private keys and the update key's password). See README.md beside it.
//
//   node tools/release/release.mjs init                       the repository, with the four role keys
//   node tools/release/release.mjs build                      the signed installer (+ the 15 plugins)
//   node tools/release/release.mjs publish [--notes-file F] [--version V] [--channel stable|beta] [--offline]
//   node tools/release/release.mjs upload                     mirror to the server, then read it back
//   node tools/release/release.mjs refresh [--only snapshot|timestamp] [--no-upload] [--offline]
//   node tools/release/release.mjs status [--remote]          versions and expiry of the metadata
//   node tools/release/release.mjs server-setup [--keep-key]  the server's timestamp job (server-setup.mjs)
//
// Every command takes `--keys <dir>`. Keys are paths (paths.mjs): never opened, printed or
// copied here; only papote-publish and the Tauri CLI read them. The one exception is
// server-setup, which reads the timestamp key to check its role and send it to the server.

import fs from "node:fs";
import path from "node:path";
import { pathToFileURL } from "node:url";
import { fail, installerName, isVersion, option, refuseUnknown, runMain, workspaceVersion } from "../release-common/common.mjs";
import { keyArgs } from "../release-common/keys.mjs";
import { papotePublish } from "../release-common/publish.mjs";
import { loadList } from "../release-plugins/list.mjs";
import { build } from "./build.mjs";
import { sha256, syncTimestamp } from "./metadata.mjs";
import { hasRepository, releaseRepositories, requireRepository, settings, tufKeys } from "./paths.mjs";
import { serverSetup } from "./server-setup.mjs";
import { printStatus } from "./status.mjs";
import { upload } from "./upload.mjs";

const USAGE = "give a command: init, build, publish [--notes-file F], upload, refresh [--only snapshot|timestamp], status [--remote], server-setup [--keep-key]";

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

/** The plugin id and version of a package `<id>-<version>.zip` of a listed id. @param {string} zip @param {string[]} ids */
export function packageOf(zip, ids) {
  const id = ids.filter((i) => zip.startsWith(`${i}-`)).sort((a, b) => b.length - a.length)[0];
  const version = id && zip.slice(id.length + 1, -".zip".length);
  if (!id || !version || !zip.endsWith(".zip")) fail(`${zip} is not a package <id>-<version>.zip of a listed plugin`);
  return { id, version };
}

/** @param {import("./paths.mjs").Settings} s @param {string[]} args @param {NodeJS.ProcessEnv} env @param {string[]} bases */
async function publish(s, args, env, bases) {
  requireRepository(s);
  const version = option(args, "version") ?? workspaceVersion();
  if (!isVersion(version)) fail(`--version ${version} is not x.y.z`);
  const channel = option(args, "channel") ?? "stable";
  if (channel !== "stable" && channel !== "beta") fail(`--channel ${channel}: stable or beta`);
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
  await syncTimestamp(s.repoDir, bases[0], { offline: args.includes("--offline") });

  const release = `papote/${version}/${installerName(version)}`;
  const state = publishState(s.repoDir, release, installer);
  if (state === "differs") fail(`another installer of ${version} is already published: packages are immutable (yank it and publish a new version)`);
  if (state === "same") console.log(`Papote ${version} is already published: skipped.`);
  else run(s, ["add-release", installer, "--channel", channel, ...(notesFile ? ["--notes-file", path.resolve(notesFile)] : ["--notes", `Papote ${version}.`]), ...keys]);

  for (const zip of zips) {
    const { id, version: v } = packageOf(zip, ids);
    const file = path.join(pluginsDir, zip);
    const st = publishState(s.repoDir, `plugins/${id}/${v}/${zip}`, file);
    if (st === "add") run(s, ["add-plugin", file, "--channel", channel, "--id", id, "--version", v, ...keys]);
    else if (st === "same") console.log(`${id} ${v} is already published: skipped.`);
    else console.warn(`warning: ${id} ${v} is already published with other bytes: the installer carries a changed plugin under the same version. Raise its version to publish it.`);
  }
  run(s, ["feed", "--base-url", bases[0]]);
  console.log("Published locally. Next: node tools/release/release.mjs upload");
}

/** @param {import("./paths.mjs").Settings} s @param {string[]} args @param {NodeJS.ProcessEnv} env @param {string[]} bases */
async function refresh(s, args, env, bases) {
  const only = option(args, "only");
  if (only !== undefined && only !== "snapshot" && only !== "timestamp") fail(`--only ${only}: snapshot or timestamp`);
  requireRepository(s);
  const roles = only === "timestamp" ? ["timestamp"] : only === "snapshot" ? ["snapshot", "timestamp"] : ["targets", "snapshot", "timestamp"];
  const k = tufKeys(s, env, roles);
  await syncTimestamp(s.repoDir, bases[0], { offline: args.includes("--offline") });
  run(s, ["refresh", ...(only ? ["--only", only] : []), ...keyArgs(roles.map((r) => k[r]))]);
  if (args.includes("--no-upload")) return console.log("Not uploaded (--no-upload). Next: node tools/release/release.mjs upload");
  await upload(s, bases);
}

async function main() {
  const [command, ...args] = process.argv.slice(2);
  const env = process.env;
  const known = {
    init: { options: ["keys"] },
    build: { options: ["keys"] },
    publish: { options: ["keys", "notes-file", "version", "channel"], flags: ["offline"] },
    upload: { options: ["keys"] },
    refresh: { options: ["keys", "only"], flags: ["no-upload", "offline"] },
    status: { options: ["keys"], flags: ["remote"] },
    "server-setup": { options: ["keys"], flags: ["keep-key"] },
  };
  if (!command || !(command in known)) fail(USAGE);
  refuseUnknown(args, known[/** @type {keyof known} */ (command)]);
  const s = settings(args, env);
  const bases = releaseRepositories();
  if (command === "init") init(s, env);
  else if (command === "build") await build(s, env);
  else if (command === "publish") await publish(s, args, env, bases);
  else if (command === "upload") {
    requireRepository(s);
    await upload(s, bases);
  } else if (command === "refresh") await refresh(s, args, env, bases);
  else if (command === "server-setup") await serverSetup(s, args, env, bases);
  else await printStatus(s, args.includes("--remote") ? bases[0] : undefined);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await runMain("release.mjs", main);
