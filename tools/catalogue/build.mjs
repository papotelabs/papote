// Builds the packages of catalogue plugins, with no key: the zips Papote's publishing takes.
//
//   node tools/catalogue/build.mjs <id>... [--out <dir>] [--outside-only]
//
// --outside-only refuses a Papote plugin (the GitHub Actions job builds outside plugins only).
// An outside plugin's zip comes with <id>-<version>.json: id, version, repository, commit, SHA-256.
//
// <id> is an entry of tools/catalogue/catalogue.json. The zips (<id>-<version>.zip) go into --out
// (papote-target/catalogue-packages by default), each the shape tools/release-plugins/build.mjs
// packs: plugin.json, dist/, the files the manifest names, THIRD-PARTY-NOTICES.txt.
//
// - A Papote plugin is built from this checkout as the release does (release-plugins/build.mjs).
// - An outside plugin is cloned into a new, empty folder under <out>/work, checked out at its
//   pinned commit (HEAD must be it), refused when its lockfiles are missing, then built with
//   `pnpm install --frozen-lockfile` and its own `pnpm run build` (cargo `--locked`). Its manifest
//   is checked before its code runs and again before it is packed: the id is the entry's, the
//   permissions are exactly the reviewed ones, and `power` is refused.
// Building runs the plugin's own scripts: for an outside plugin that is untrusted code, so it
// belongs in a CI job that holds no key, not on a person's machine.

import { existsSync, mkdirSync, mkdtempSync, readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { buildPluginNotices } from "../notices/build.mjs";
import { checkout, fail, option, runMain } from "../release-common/common.mjs";
import { programPath, withoutSecrets } from "../release-common/which.mjs";
import { writePluginNotices } from "../notices/plugin.mjs";
import { runProgram } from "../notices/notices.mjs";
import { packageFiles, readManifest, readPackageFile, run, withNotices } from "../release-plugins/build.mjs";
import { noticesFile, repo, targetDir } from "../release-plugins/list.mjs";
import { zip } from "../release-plugins/zip.mjs";
import { acceptManifest, idProblems } from "./checks.mjs";
import { fetchPinned, lockfileProblems } from "./fetch.mjs";
import { isOutside, loadCatalogue } from "./list.mjs";
import { writeRecord } from "./record.mjs";

const USAGE = "usage: node tools/catalogue/build.mjs <id>... [--out <dir>] [--outside-only]";

/** The environment of a build: no credential, and cargo held to the lockfile. */
function buildEnv() {
  return { ...withoutSecrets(process.env), PAPOTE_CARGO_LOCKED: "1" };
}

/**
 * Packs the plugin in `dir` into `<out>/<id>-<version>.zip`. `manifest` is the whole parsed
 * plugin.json: the files it names are packed.
 * @param {string} dir @param {{ id: string, version: string }} manifest @param {Buffer} notices @param {string} out
 * @returns {string} The zip's path.
 */
function pack(dir, manifest, notices, out) {
  const files = packageFiles(dir, manifest).map((name) => ({ name, data: readPackageFile(dir, name) }));
  const entries = withNotices(files, notices);
  const file = join(out, `${manifest.id}-${manifest.version}.zip`);
  writeFileSync(file, zip(entries));
  console.log(`catalogue: packed ${manifest.id} ${manifest.version} (${entries.length} files): ${file}`);
  return file;
}

/**
 * Packs Papote's plugin `id` of `pluginsDir`, already built, with `notices`. The whole manifest
 * goes to packageFiles, as the release packer gives it: the files outside dist/ (a guide, a logo)
 * are found through its strings. Throws a ReleaseError when the manifest is missing or not `id`'s.
 * @param {string} pluginsDir @param {string} id @param {Buffer} notices @param {string} out
 * @returns {string} The zip's path.
 */
export function packPapote(pluginsDir, id, notices, out) {
  const manifest = /** @type {{ id: string, version: string }} */ (readManifest(pluginsDir, id));
  return pack(join(pluginsDir, id), manifest, notices, out);
}

/** A Papote plugin, built from this checkout. @param {string} id @param {string} out */
function buildPapote(id, out) {
  const manifest = readManifest(join(repo, "plugins"), id);
  run("pnpm", ["--filter", "@papote/plugin", "--filter", `./plugins/${id}`, "-r", "run", "build"], buildEnv());
  buildPluginNotices([id]);
  return packPapote(join(repo, "plugins"), id, readFileSync(noticesFile(id, String(manifest.version))), out);
}

/** An outside plugin, fetched at its pinned commit. @param {import("./list.mjs").OutsideEntry} entry @param {string} out */
function buildOutside(entry, out) {
  const work = join(out, "work");
  mkdirSync(work, { recursive: true });
  const root = mkdtempSync(join(work, `${entry.id}-`));
  let plugin;
  try {
    plugin = fetchPinned(entry, join(root, "src"));
  } catch (e) {
    return fail(`${entry.id}: ${e instanceof Error ? e.message : String(e)}`);
  }
  const clone = join(root, "src");
  const locks = lockfileProblems(clone, plugin);
  if (locks.length > 0) fail(`${entry.id}: ${locks.join("; ")}`);
  acceptManifest(entry, plugin); // before any of its code runs

  const env = buildEnv();
  run("pnpm", ["install", "--frozen-lockfile"], env, clone);
  if (existsSync(join(plugin, "backend", "Cargo.toml"))) run("cargo", ["fetch", "--locked", "--manifest-path", join(plugin, "backend", "Cargo.toml")], env, clone);
  run("pnpm", ["run", "build"], env, plugin);

  const manifest = acceptManifest(entry, plugin); // what the build left
  const notices = join(out, "work", "notices", `${entry.id}-${manifest.version}.txt`);
  // The notices tool runs pnpm and cargo-about from Papote's checkout; here they run in the clone.
  /** @type {import("../notices/notices.mjs").Run} */
  const inClone = (command, args, cwd) => runProgram(command, args, cwd === checkout ? clone : cwd, env);
  writePluginNotices(plugin, notices, { env, run: inClone });
  const zipPath = pack(plugin, manifest, readFileSync(notices), out);
  console.log(`catalogue: record: ${writeRecord(entry, manifest, zipPath)}`);
  return zipPath;
}

async function main() {
  const args = process.argv.slice(2);
  const out = resolve(option(args, "out") ?? join(targetDir, "catalogue-packages"));
  const outsideOnly = args.includes("--outside-only");
  const ids = [];
  for (let i = 0; i < args.length; i++) {
    const a = args[i] ?? "";
    if (a === "--out") i++;
    else if (a === "--outside-only") continue;
    else if (a.startsWith("--")) fail(`unknown argument ${a}. ${USAGE}`);
    else ids.push(a);
  }
  if (ids.length === 0) fail(USAGE);
  if (new Set(ids).size !== ids.length) fail("an id is given twice");
  const entries = loadCatalogue();
  for (const id of ids) {
    const problems = idProblems(entries, id);
    if (problems.length > 0) fail(problems.join("; "));
    const listed = entries.find((e) => e.id === id);
    if (outsideOnly && listed && !isOutside(listed)) fail(`${id} is a Papote plugin: --outside-only builds outside plugins only`);
  }
  programPath("pnpm"); // fails now, not after a clone, when pnpm is missing
  mkdirSync(out, { recursive: true });
  for (const id of ids) {
    const entry = entries.find((e) => e.id === id);
    if (!entry) continue;
    if (isOutside(entry)) buildOutside(entry, out);
    else buildPapote(id, out);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await runMain("catalogue", main);
