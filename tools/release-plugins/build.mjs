// Makes the offline export of the plugins the desktop release carries, the Tauri resource
// `builtin-plugins/` (crates/papote-app/tauri.conf.json). Run by `beforeBuildCommand`, after the
// cargo build (it needs `papote-publish`) and before Tauri bundles:
//
//   node tools/release-plugins/build.mjs [--out <dir>] [--plugins <dir>] [--skip-build | --build-only] [--require-keys]
//
// 1. builds the plugins the catalogue list marks bundled (tools/catalogue/catalogue.json) for release (`pnpm run build` of each: the wasm
//    backend with `cargo build --release --locked`, through PAPOTE_CARGO_LOCKED=1, the views with
//    esbuild), then writes each one's third-party notices (tools/notices/plugin.mjs) into
//    papote-target/builtin-plugins-work/notices/<id>-<version>.txt; a failure of either fails the
//    build. `--build-only` stops there, so the production build (tools/release/build.mjs)
//    compiles with no key in the environment and signs in a later step;
// 2. packs each into the zip Install from zip takes (plugin.json, dist/ and the other files its
//    manifest names), deterministically: regular files inside the plugin's folder only, never a
//    symbolic link or junction (packageFiles); plus its notices as THIRD-PARTY-NOTICES.txt at the
//    zip's root (withNotices; a `--skip-build` without them, made by an earlier build, fails);
// 3. makes a throwaway TUF repository in papote-target/builtin-plugins-work/repo (beside the repository), signed with the
//    release's keys, adds each package with `papote-publish add-plugin` (which refuses what
//    installing would), and writes the export with `papote-publish export --plugins-only` into
//    papote-target/builtin-plugins/ (made new each run).
//
// Keys are given by PATH, as tools/release-test does, and never read here:
//   PAPOTE_TUF_KEY   one Ed25519 PKCS#8 DER key for every role, or per role
//   PAPOTE_TUF_ROOT_KEY, PAPOTE_TUF_TARGETS_KEY, PAPOTE_TUF_SNAPSHOT_KEY, PAPOTE_TUF_TIMESTAMP_KEY
// The export's root is the release's own only when the targets key is the Papote catalogue's (a
// root's fingerprint names its targets key): then its source shows the Papote badge. With no key
// given, a **dev key** is made once in papote-target/builtin-plugins-work/dev-key/ (as the release test
// uses a test key): the bundle works, verified against its own root, with no badge. `--require-keys`
// (or PAPOTE_BUNDLE_REQUIRE_KEYS=1) refuses that, for a real release.
//
// `--plugins <dir>` takes the plugins from another folder and `--skip-build` does not build them
// (the tests use both); `--publish <exe>` (or PAPOTE_PUBLISH) names a built papote-publish to use
// instead of the one cargo builds for release. pnpm and cargo are found on PATH only
// (release-common/which.mjs), never in the checkout.

import { generateKeyPairSync } from "node:crypto";
import { spawnSync } from "node:child_process";
import { existsSync, lstatSync, mkdirSync, readFileSync, readdirSync, realpathSync, rmSync, writeFileSync } from "node:fs";
import { dirname, isAbsolute, join, relative, resolve } from "node:path";
import { pathToFileURL } from "node:url";
import { cargoTargetDir } from "../cargo-target-dir.mjs";
import { buildPluginNotices } from "../notices/build.mjs";
import { NOTICES_FILE } from "../notices/notices.mjs";
import { ReleaseError, isInside } from "../release-common/common.mjs";
import { launch } from "../release-common/launch.mjs";
import { pathOnlyEnv, tool, withoutSecrets } from "../release-common/which.mjs";
import { MARKER, checkKeyPaths, checkOutDir, keyPath } from "./guards.mjs";
import { exportedPlugins, bundleDir, loadList, noticesFile, repo, targetDir } from "./list.mjs";
import { zip } from "./zip.mjs";

const exe = process.platform === "win32" ? ".exe" : "";
const work = join(targetDir, "builtin-plugins-work");

/** @param {string} message @returns {never} */
function fail(message) {
  console.error(`release-plugins: ${message}`);
  process.exit(1);
}

/**
 * Runs a program with its output shown; fails the build when it does. `command` is an absolute
 * path, or `cargo` or `pnpm`, found on PATH (never in the checkout, the working folder).
 * @param {string} command @param {string[]} args @param {NodeJS.ProcessEnv} [env] @param {string} [cwd] The working folder; the checkout by default.
 */
export function run(command, args, env = process.env, cwd = repo) {
  const { command: program, shell } = isAbsolute(command) ? { command, shell: false } : tool(command, env);
  const l = launch(program, args, shell);
  const done = spawnSync(l.file, l.args, { cwd, stdio: "inherit", windowsHide: true, windowsVerbatimArguments: l.windowsVerbatimArguments, env: pathOnlyEnv(env) });
  if (done.error) fail(`could not start ${command}: ${done.error.message}`);
  if (done.status !== 0) fail(`${command} ${args.slice(0, 3).join(" ")} failed (exit ${done.status})`);
}

/** The strings of a JSON value, deep. @param {unknown} value @param {string[]} [out] */
function strings(value, out = []) {
  if (typeof value === "string") out.push(value);
  else if (Array.isArray(value)) for (const v of value) strings(v, out);
  else if (typeof value === "object" && value !== null) for (const v of Object.values(value)) strings(v, out);
  return out;
}

/** Every file under `dir`, `/`-separated and relative to `base`. @param {string} dir @param {string} base @param {string[]} [out] */
function walk(dir, base, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true })) {
    const path = join(dir, entry.name);
    if (entry.isDirectory()) walk(path, base, out);
    else if (entry.isFile()) out.push(relative(base, path).split("\\").join("/"));
  }
  return out;
}

/**
 * Whether `name` (relative to the plugin's folder `dir`) is a regular file inside that folder:
 * not a symbolic link or junction itself, and none of its folders one that leads outside
 * (`logo.png` → `~/.ssh/id_ed25519` would otherwise be packed, signed and published).
 * @param {string} dir @param {string} name
 */
export function isPackable(dir, name) {
  const path = join(dir, name);
  try {
    return lstatSync(path).isFile() && isInside(realpathSync(path), realpathSync(dir));
  } catch {
    return false;
  }
}

/** A package file's bytes, checked again as it is read (isPackable). @param {string} dir @param {string} name */
export function readPackageFile(dir, name) {
  if (!isPackable(dir, name)) fail(`${join(dir, name)} is not a regular file inside ${dir} (a link?): not packed`);
  return readFileSync(join(dir, name));
}

/**
 * The files of a plugin's package: plugin.json, all of dist/, and each file the manifest names
 * (a path in any string, or an image link of its Markdown). Papote installs only what the
 * manifest names, so a source folder, node_modules or a Rust target never goes in. Only regular
 * files inside the plugin's folder (isPackable): a link, or a dist/ that is one, is left out.
 * @param {string} dir The plugin's folder.
 * @param {unknown} manifest Its parsed plugin.json.
 * @returns {string[]} Sorted.
 */
export function packageFiles(dir, manifest) {
  const names = new Set(["plugin.json"]);
  const dist = join(dir, "dist");
  const distIsFolder = existsSync(dist) && lstatSync(dist).isDirectory() && isInside(realpathSync(dist), realpathSync(dir));
  if (distIsFolder) for (const f of walk(dist, dir)) if (isPackable(dir, f)) names.add(f);
  const refs = strings(manifest).flatMap((s) => [s, ...[...s.matchAll(/\]\(([^)\s]+)\)/g)].map((m) => m[1] ?? "")]);
  for (const ref of refs) {
    const clean = ref.split("#")[0] ?? "";
    if (clean === "" || isAbsolute(clean) || clean.includes("\\") || clean.includes(":") || clean.split("/").includes("..")) continue;
    if (isPackable(dir, clean)) names.add(clean.replace(/^\.\//, ""));
  }
  return [...names].sort();
}

/**
 * A package's entries with the plugin's third-party notices added at the root as
 * THIRD-PARTY-NOTICES.txt, sorted by name. Refused when the plugin's own files already hold one:
 * Papote's file would hide or be hidden by it.
 * @param {{ name: string, data: Buffer }[]} entries @param {Buffer} notices
 */
export function withNotices(entries, notices) {
  if (entries.some((e) => e.name.toLowerCase() === NOTICES_FILE.toLowerCase())) {
    throw new ReleaseError(`the plugin has its own ${NOTICES_FILE}: the build writes it, remove the plugin's`);
  }
  return [...entries, { name: NOTICES_FILE, data: notices }].sort((a, b) => (a.name < b.name ? -1 : a.name > b.name ? 1 : 0));
}

/** The notices the build wrote for a plugin version. @param {string} id @param {string} version */
function readNotices(id, version) {
  const file = noticesFile(id, version);
  if (!existsSync(file)) fail(`${file} is missing: build the plugins first (without --skip-build), which writes each one's third-party notices`);
  return readFileSync(file);
}

/**
 * The plugin's manifest, checked to be the plugin the list means.
 * @param {string} pluginsDir @param {string} id
 */
export function readManifest(pluginsDir, id) {
  const file = join(pluginsDir, id, "plugin.json");
  if (!existsSync(file)) fail(`${id} is listed in tools/catalogue/catalogue.json but ${file} does not exist`);
  /** @type {{ id?: unknown, version?: unknown }} */
  const manifest = JSON.parse(readFileSync(file, "utf8"));
  if (manifest.id !== id) fail(`${file} has the id ${JSON.stringify(manifest.id)}, not ${id}`);
  if (typeof manifest.version !== "string") fail(`${file} has no version`);
  return manifest;
}

/** One key path from an environment variable; undefined when unset. @param {string} name */
function keyFrom(name) {
  return keyPath(process.env, name, repo);
}

/** The TUF keys of the four roles, from the environment or the dev key. @param {boolean} require */
function tufKeys(require) {
  const shared = keyFrom("PAPOTE_TUF_KEY");
  const role = (/** @type {string} */ r) => keyFrom(`PAPOTE_TUF_${r.toUpperCase()}_KEY`) ?? shared;
  const roles = { root: role("root"), targets: role("targets"), snapshot: role("snapshot"), timestamp: role("timestamp") };
  if (Object.values(roles).every((k) => k !== undefined)) return /** @type {Record<string, string>} */ (roles);
  if (require) fail("no TUF key for every role: set PAPOTE_TUF_KEY, or the PAPOTE_TUF_<ROLE>_KEY of each role");
  const dev = join(work, "dev-key", "tuf-dev.der");
  if (!existsSync(dev)) {
    mkdirSync(dirname(dev), { recursive: true });
    const { privateKey } = generateKeyPairSync("ed25519");
    writeFileSync(dev, privateKey.export({ type: "pkcs8", format: "der" }), { mode: 0o600 });
  }
  console.warn("release-plugins: DEV KEY: no PAPOTE_TUF_KEY given, so the bundle is signed with a throwaway key (papote-target/builtin-plugins-work/dev-key). It works, but its root is not the release's: no Papote badge. A real release sets PAPOTE_TUF_KEY.");
  return { root: dev, targets: dev, snapshot: dev, timestamp: dev };
}

/** The papote-publish to run: `given` (--publish) or PAPOTE_PUBLISH, else the one cargo builds for release. @param {string | undefined} given */
function publishBinary(given) {
  const named = given ?? process.env.PAPOTE_PUBLISH;
  if (named) return resolve(named);
  run("cargo", ["build", "--release", "--locked", "-p", "papote-artifacts", "--bin", "papote-publish"]);
  return join(cargoTargetDir(repo), "release", `papote-publish${exe}`);
}

async function main() {
  const args = process.argv.slice(2);
  const option = (/** @type {string} */ name) => {
    const i = args.indexOf(`--${name}`);
    if (i === -1) return undefined;
    const value = args[i + 1];
    if (value === undefined || value.startsWith("--")) fail(`--${name} needs a value`);
    return value;
  };
  const out = resolve(option("out") ?? bundleDir);
  const pluginsDir = resolve(option("plugins") ?? join(repo, "plugins"));
  const require = args.includes("--require-keys") || process.env.PAPOTE_BUNDLE_REQUIRE_KEYS === "1";

  // Refused before the 15-30 minute build, not after it.
  checkKeyPaths(process.env, repo);
  checkOutDir(out, { checkout: repo, owned: bundleDir });
  const ids = loadList();
  const manifests = new Map(ids.map((id) => [id, readManifest(pluginsDir, id)]));

  if (!args.includes("--skip-build")) {
    const filters = ["--filter", "@papote/plugin", ...ids.flatMap((id) => ["--filter", `./plugins/${id}`])];
    // A release build holds each plugin backend to the lockfile of its Cargo workspace (plugins/Cargo.lock; Monitor's
    // native backend has its own) through `--locked` (build-backend.mjs).
    run("pnpm", [...filters, "-r", "run", "build"], { ...withoutSecrets(process.env), PAPOTE_CARGO_LOCKED: "1" });
    buildPluginNotices(ids, { pluginsDir });
  }
  if (args.includes("--build-only")) return console.log(`release-plugins: built the ${ids.length} plugins (--build-only: not packed or signed)`);

  const zips = join(work, "zips");
  rmSync(zips, { recursive: true, force: true });
  mkdirSync(zips, { recursive: true });
  /** @type {string[]} */
  const packages = [];
  for (const id of ids) {
    const manifest = manifests.get(id);
    const dir = join(pluginsDir, id);
    const files = packageFiles(dir, manifest).map((name) => ({ name, data: readPackageFile(dir, name) }));
    const entries = withNotices(files, readNotices(id, String(manifest?.version)));
    const file = join(zips, `${id}-${String(manifest?.version)}.zip`);
    writeFileSync(file, zip(entries));
    packages.push(file);
    console.log(`release-plugins: packed ${id} ${String(manifest?.version)} (${entries.length} files)`);
  }

  const keys = tufKeys(require);
  const publish = publishBinary(option("publish"));
  const repository = join(work, "repo");
  rmSync(repository, { recursive: true, force: true });
  mkdirSync(repository, { recursive: true });
  run(publish, ["--repo", repository, "init", "--root-key", keys.root, "--targets-key", keys.targets, "--snapshot-key", keys.snapshot, "--timestamp-key", keys.timestamp]);
  const signing = [...new Set([keys.targets, keys.snapshot, keys.timestamp])].flatMap((k) => ["--key", k]);
  // Every bundled plugin is Papote's own: the same signed publisher as `release.mjs publish` gives.
  for (const file of packages) run(publish, ["--repo", repository, "add-plugin", file, "--channel", "stable", "--publisher", "Papote", ...signing]);
  rmSync(out, { recursive: true, force: true });
  run(publish, ["--repo", repository, "export", out, "--channel", "stable", "--plugins-only"]);
  writeFileSync(join(out, MARKER), "made by tools/release-plugins/build.mjs: this folder is emptied on each run\n");

  const found = exportedPlugins(out);
  const expected = [...ids].sort();
  if (found.join() !== expected.join()) fail(`the export holds [${found.join(", ")}], not [${expected.join(", ")}]`);
  console.log(`release-plugins: ${found.length} plugins in ${out}`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  await main().catch((e) => {
    if (e instanceof ReleaseError) fail(e.message);
    throw e;
  });
}
