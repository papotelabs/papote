// Papote's production release, run by the person in their own terminal (never by an agent: it
// uses the private keys and the update key's password). See README.md beside it.
//
//   node tools/release/release.mjs init                       the repository, with the four role keys
//   node tools/release/release.mjs build                      the signed installer (+ the listed plugins)
//   node tools/release/release.mjs publish [--notes-file F] [--version V] [--channel stable|beta] [--offline] [--skip-crates]
//   node tools/release/release.mjs crates [--dry-run]         the plugin crates on crates.io (crates.mjs); publish ends with it
//                                                             (PAPOTE_SKIP_CRATES=1 or --skip-crates skips it there)
//   node tools/release/release.mjs plugins <zip|id>... [--channel stable|beta] [--offline]
//                                                             plugin packages alone, no installer (plugins.mjs)
//   node tools/release/release.mjs github [--version V] [--channel stable|beta] [--draft] [--repo owner/name]
//                                                             the release on GitHub's Releases page (github.mjs)
//   node tools/release/release.mjs github-token [--repo owner/name]
//                                                             checks the GitHub token may write releases; makes nothing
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
import { publishCrates, requireToken, SKIP_VARIABLE } from "./crates.mjs";
import { checkGitHubToken, github } from "./github.mjs";
import { checkTimestampKey } from "./metadata.mjs";
import { pages, pushPages, syncPages, waitForPages } from "./pages.mjs";
import { PAPOTE_PUBLISHER, addPlugins, packageAction, parsePluginsArgs, planPlugins, publishState } from "./plugins.mjs";
import { INSTALLER_BASE, PAGES_URL, hasRepository, releaseRepositories, requireRepository, settings, tufKeys } from "./paths.mjs";
import { printStatus } from "./status.mjs";
import { verify } from "./verify.mjs";

const USAGE = "give a command: init, build, publish [--notes-file F] [--channel stable|beta] [--skip-crates], crates [--dry-run], plugins <zip|id>... [--channel stable|beta] [--offline], github [--version V] [--channel stable|beta] [--draft], github-token, pages, refresh [--only snapshot|timestamp], status [--remote], verify [--version V] [--channel stable|beta], timestamp-key";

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

export { packageAction, publishState };

/** The plugin id and version of a package `<id>-<version>.zip` of a listed id. @param {string} zip @param {string[]} ids */
export function packageOf(zip, ids) {
  const id = ids.filter((i) => zip.startsWith(`${i}-`)).sort((a, b) => b.length - a.length)[0];
  const version = id && zip.slice(id.length + 1, -".zip".length);
  if (!id || !version || !zip.endsWith(".zip")) fail(`${zip} is not a package <id>-<version>.zip of a listed plugin`);
  return { id, version };
}

/** Whether `publish` leaves the crates out: `--skip-crates` or PAPOTE_SKIP_CRATES set (the release test's). @param {string[]} args @param {NodeJS.ProcessEnv} env */
export function cratesSkipped(args, env) {
  return args.includes("--skip-crates") || Boolean(env[SKIP_VARIABLE]);
}

/**
 * The crates step after `publish`: a failure is reported as one message that says what stands
 * (nothing is undone) and how to run the step again alone.
 * @param {{ env: NodeJS.ProcessEnv, version: string }} o
 * @param {typeof publishCrates} [publishFn]
 */
export async function cratesAfterPublish({ env, version }, publishFn = publishCrates) {
  try {
    await publishFn({ env });
  } catch (e) {
    if (!(e instanceof Error)) throw e;
    fail(`Papote ${version} is published locally and nothing was undone, but the plugin crates step failed: ${e.message}. Run it again alone: node tools/release/release.mjs crates`);
  }
}

/** @param {import("./paths.mjs").Settings} s @param {string[]} args @param {NodeJS.ProcessEnv} env */
async function publish(s, args, env) {
  requireRepository(s);
  const withCrates = !cratesSkipped(args, env);
  if (withCrates) requireToken(env); // before anything is signed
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
    return { id, v, file, action: packageAction(s.repoDir, id, v, file) };
  });

  const release = `papote/${version}/${installerName(version)}`;
  const state = publishState(s.repoDir, release, installer);
  if (state === "differs") fail(`another installer of ${version} is already published: packages are immutable (yank it and publish a new version)`);
  if (state === "same") console.log(`Papote ${version} is already published: skipped.`);
  else run(s, ["add-release", installer, "--channel", channel, ...(notesFile ? ["--notes-file", path.resolve(notesFile)] : ["--notes", `Papote ${version}.`]), ...keys]);

  for (const { id, v, file, action } of plugins) {
    if (action === "add") run(s, ["add-plugin", file, "--channel", channel, "--id", id, "--version", v, "--publisher", PAPOTE_PUBLISHER, ...keys]);
    else console.log(`${id} ${v} is already published: skipped.`);
  }
  run(s, ["feed", "--base-url", PAGES_URL, "--installer-base", INSTALLER_BASE]);
  console.log("Published locally.");
  if (withCrates) await cratesAfterPublish({ env, version });
  else console.log(`Plugin crates skipped (${args.includes("--skip-crates") ? "--skip-crates" : SKIP_VARIABLE}).`);
  console.log("Next: node tools/release/release.mjs github, then pages");
}

/**
 * `plugins`: packages added to the release repository without an app release: each checked
 * against the catalogue list first (nothing is signed when one is refused), added with its
 * publisher (and `reviewed` for an outside plugin), the metadata re-signed, then pushed to Pages
 * and read back.
 * @param {import("./paths.mjs").Settings} s @param {string[]} args @param {NodeJS.ProcessEnv} env
 */
async function plugins(s, args, env) {
  const { targets, channel, offline } = parsePluginsArgs(args);
  requireRepository(s);
  const roles = ["targets", "snapshot", "timestamp"];
  const k = tufKeys(s, env, roles);
  const keys = keyArgs(roles.map((r) => k[r]));
  if (!releaseRepositories().includes(PAGES_URL)) console.warn(`warning: crates/release-repositories.json does not list ${PAGES_URL}: an app built from it never reads what this publishes`);
  const planned = planPlugins(targets);
  syncPages(s, { offline });
  const todo = addPlugins(planned, { channel, repoDir: s.repoDir, keys, run: (a) => run(s, a) });
  const message = todo.length > 0 ? `Plugins: ${todo.map((p) => `${p.id} ${p.version}`).join(", ")}` : "Plugins";
  if (await pushPages(s, { message })) await waitForPages(s.repoDir, PAGES_URL);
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
    publish: { options: ["keys", "notes-file", "version", "channel"], flags: ["offline", "skip-crates"] },
    crates: { options: ["keys"], flags: ["dry-run"] },
    plugins: { options: ["keys", "channel"], flags: ["offline"] },
    github: { options: ["keys", "version", "channel", "repo"], flags: ["draft"] },
    "github-token": { options: ["keys", "repo"] },
    pages: { options: ["keys", "version", "message"], flags: ["no-wait"] },
    refresh: { options: ["keys", "only"], flags: ["no-push", "offline"] },
    status: { options: ["keys"], flags: ["remote"] },
    verify: { options: ["keys", "version", "repo", "channel"] },
    "timestamp-key": { options: ["keys"] },
  };
  if (!command || !(command in known)) fail(USAGE);
  // `plugins` checks its own arguments (its packages are positional).
  if (command !== "plugins") refuseUnknown(args, known[/** @type {keyof known} */ (command)]);
  // cargo off PATH but in rustup's folder: that folder goes on PATH for every step and what it starts.
  const cargoDir = putCargoOnPath(env);
  if (cargoDir) console.log(`cargo is not on PATH: using ${cargoDir}`);
  const s = settings(args, env);
  if (command === "init") init(s, env);
  else if (command === "build") await build(s, env);
  else if (command === "publish") await publish(s, args, env);
  else if (command === "crates") await publishCrates({ env, dryRun: args.includes("--dry-run") });
  else if (command === "plugins") await plugins(s, args, env);
  else if (command === "github") await github(s, args, env);
  else if (command === "github-token") await checkGitHubToken(args, env);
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
