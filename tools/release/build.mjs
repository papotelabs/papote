// `build`: the production build. The installer is signed with the update key, and the app
// embeds the release repository's root (PAPOTE_CATALOGUE_ROOT). The built-in plugins are signed
// with the production TUF keys (`--require-keys`, never the dev key). PAPOTE_RELEASE_URL is
// refused: a release build reads crates/release-repositories.json, and the variable would
// replace that list.
//
// Before the build (about 15-30 minutes from cold) it checks what would only fail at its end:
// the checkout is clean (no change, no untracked file: what ships is a commit), the keys exist,
// the .pub is the one tauri.conf.json holds, and the password opens the key (a throwaway file is
// signed and the signature verified against that pubkey).
//
// The build runs its own steps (buildSteps), not tauri.conf.json's beforeBuildCommand, so that
// no compiler, build script, npm dev dependency or Vite plugin runs with a key in its
// environment: every compile step gets compileEnv (no signing variable, no key path), held to the
// lockfiles (`pnpm install --frozen-lockfile`, cargo `--locked`, PAPOTE_CARGO_LOCKED=1 for the
// plugin backends). Only the export of the built-in plugins (Node and the papote-publish just
// built) gets the TUF keys' paths, and only `tauri bundle` the update key and its password.
// cargo, pnpm and git are found on PATH only (release-common/which.mjs); release.mjs puts rustup's
// folder on PATH first when PATH has no cargo but that folder does (putCargoOnPath).
//
// After it: bundle.mjs's checks (exactly the listed plugins, no demo or dice-faces), the
// installer's signature, the export's root naming the repository's keys, the root embedded in
// papote-server.exe. Then the installer, its .sig and the 16 packages are copied beside the
// repository for `publish`, with build-<version>.json recording the commit built and the hashes.

import { spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { loadList, targetDir } from "../release-plugins/list.mjs";
import { checkout, fail, workspaceVersion } from "../release-common/common.mjs";
import { minisignPublicKey, samePublicKey, verifyMinisign } from "../release-common/keys.mjs";
import { NO_BUILD_HOOK, appDir, checkBuildTools, releaseDir, takeInstaller, tauriCli } from "../release-common/tauri-build.mjs";
import { launch } from "../release-common/launch.mjs";
import { pathOnlyEnv, tool, withoutSecrets } from "../release-common/which.mjs";
import { updateKeyPassword } from "./password.mjs";
import { refuseIfPublished } from "./integrity.mjs";
import { latestRootPath } from "./metadata.mjs";
import { requireRepository, tufKeys, updateKey } from "./paths.mjs";

/** Where release-plugins/build.mjs leaves the packages it put in the export. */
const zipsDir = path.join(targetDir, "builtin-plugins-work", "zips");

/** The pubkey tauri.conf.json compiles into the app. */
function configuredPubkey() {
  const conf = JSON.parse(fs.readFileSync(path.join(appDir, "tauri.conf.json"), "utf8"));
  const key = conf?.plugins?.updater?.pubkey;
  if (typeof key !== "string" || key.trim() === "") fail("tauri.conf.json has no plugins.updater.pubkey");
  return key;
}

/**
 * Variables no child gets unless its step needs them: keys, their paths and folder, the password;
 * and `RUSTUP_TOOLCHAIN`, which would override the toolchain `rust-toolchain.toml` pins.
 */
const KEY_VARIABLE = /^(TAURI_SIGNING_|PAPOTE_TUF_)|^(PAPOTE_RELEASE_KEYS|PAPOTE_UPDATE_PUBKEY|PAPOTE_RELEASE_URL|PAPOTE_BUNDLE_REQUIRE_KEYS|RUSTUP_TOOLCHAIN)$/;

/** The environment of a child: `env` without any key, key path or password, nor what would mislead it. @param {NodeJS.ProcessEnv} env */
export function cleanEnv(env) {
  /** @type {NodeJS.ProcessEnv} */
  const out = {};
  for (const [k, v] of Object.entries(withoutSecrets(env))) if (!KEY_VARIABLE.test(k.toUpperCase())) out[k] = v;
  return out;
}

/**
 * The environment of every compile step: no key, held to the lockfiles, with the repository's root
 * (a public file) for papote-server to embed.
 * @param {NodeJS.ProcessEnv} env @param {string} root
 */
export function compileEnv(env, root) {
  return { ...cleanEnv(env), PAPOTE_CATALOGUE_ROOT: root, PAPOTE_CARGO_LOCKED: "1" };
}

/**
 * HEAD's commit, when the checkout has no change and no untracked file (ignored files aside):
 * what ships must be a commit, or nothing records what was built. Fails otherwise, naming the files.
 * @param {string} [dir] @param {NodeJS.ProcessEnv} [env]
 */
export function requireCleanTree(dir = checkout, env = process.env) {
  const git = (/** @type {string[]} */ args) => {
    const { command, shell } = tool("git", env);
    const l = launch(command, ["-C", dir, ...args], shell);
    const r = spawnSync(l.file, l.args, { encoding: "utf8", windowsHide: true, windowsVerbatimArguments: l.windowsVerbatimArguments, env: pathOnlyEnv(env) });
    if (r.error) fail(`could not start git: ${r.error.message}`);
    if (r.status !== 0) fail(`git ${args[0]} failed in ${dir}: ${r.stderr.trim()}`);
    return r.stdout;
  };
  const changes = git(["status", "--porcelain", "--untracked-files=all"]).split("\n").filter((l) => l.trim() !== "");
  if (changes.length > 0) {
    const shown = changes.slice(0, 10).map((l) => `  ${l}`).join("\n");
    fail(`the checkout has uncommitted changes or untracked files; commit or remove them, so the release is a commit:\n${shown}${changes.length > 10 ? `\n  … and ${changes.length - 10} more` : ""}`);
  }
  return git(["rev-parse", "HEAD"]).trim();
}

/**
 * @typedef {{ what: string, command: string, args: string[], env: NodeJS.ProcessEnv, cwd: string }} Step
 * `command` is `node` (this one), `cargo` or `pnpm` (found on PATH by which.mjs).
 */

/**
 * The build's steps, in order, each with its own environment (the file's header).
 * @param {{ env: NodeJS.ProcessEnv, root: string, tuf: Record<string, string>, key: string, password: string }} o
 * @returns {{ compile: Step[], app: Step, bundle: Step }} `compile` (the export's signing among
 * them), then `app` (papote-app compiled, the export copied into it), then `bundle`, after the
 * tree is checked again.
 */
export function buildSteps({ env, root, tuf, key, password }) {
  const plain = compileEnv(env, root);
  const exe = process.platform === "win32" ? ".exe" : "";
  const step = (/** @type {string} */ what, /** @type {string} */ command, /** @type {string[]} */ args, e = plain, cwd = checkout) => ({ what, command, args, env: e, cwd });
  const releasePlugins = path.join(checkout, "tools", "release-plugins", "build.mjs");
  return {
    compile: [
      step("pnpm install --frozen-lockfile", "pnpm", ["install", "--frozen-lockfile"]),
      step("papote-server and papote-plugin-runner", "cargo", ["build", "--release", "--locked", "-p", "papote-server", "-p", "papote-plugin-runner"]),
      step("papote-publish", "cargo", ["build", "--release", "--locked", "-p", "papote-artifacts", "--bin", "papote-publish"]),
      step("rtk", "node", [path.join(checkout, "tools", "rtk", "fetch.mjs"), "release"]),
      step("the third-party notices", "node", [path.join(checkout, "tools", "notices", "build.mjs"), "app"]),
      step("the built-in plugins", "node", [releasePlugins, "--build-only"]),
      step("the shell", "pnpm", ["--dir", "shell", "build"]),
      step("the built-in plugins' export, signed with the TUF keys", "node",
        [releasePlugins, "--skip-build", "--require-keys", "--publish", path.join(releaseDir, `papote-publish${exe}`)],
        { ...plain, PAPOTE_TUF_ROOT_KEY: tuf.root, PAPOTE_TUF_TARGETS_KEY: tuf.targets, PAPOTE_TUF_SNAPSHOT_KEY: tuf.snapshot, PAPOTE_TUF_TIMESTAMP_KEY: tuf.timestamp }),
    ],
    app: step("papote-app", "node", [tauriCli, "build", "--no-bundle", "--config", NO_BUILD_HOOK, "--", "--locked"], plain, appDir),
    bundle: step("the signed installer", "node", [tauriCli, "bundle", "--config", NO_BUILD_HOOK],
      { ...cleanEnv(env), TAURI_SIGNING_PRIVATE_KEY: key, TAURI_SIGNING_PRIVATE_KEY_PASSWORD: password }, appDir),
  };
}

/** Runs a step, its output shown. @param {Step} s */
function runStep(s) {
  console.log(`\n== ${s.what} ==`);
  const { command, shell } = tool(s.command, s.env);
  const l = launch(command, s.args, shell);
  const r = spawnSync(l.file, l.args, { cwd: s.cwd, stdio: "inherit", windowsHide: true, windowsVerbatimArguments: l.windowsVerbatimArguments, env: pathOnlyEnv(s.env) });
  if (r.error) fail(`could not start ${s.what}: ${r.error.message}`);
  if (r.status !== 0) fail(`${s.what} failed (exit ${r.status})`);
}

/**
 * Signs a throwaway file with the update key and verifies it against `pubkey`: a wrong
 * password, or a key that is not the pair of the shipped pubkey, fails now rather than after
 * the build. The password reaches the Tauri CLI in its environment only.
 * @param {string} scratch @param {string} key @param {string} password @param {string} pubkey @param {NodeJS.ProcessEnv} env
 */
export function checkUpdateKey(scratch, key, password, pubkey, env) {
  fs.mkdirSync(scratch, { recursive: true });
  const file = path.join(scratch, "update-key-check.txt");
  fs.writeFileSync(file, `papote release key check ${crypto.randomUUID()}\n`);
  try {
    const r = spawnSync(process.execPath, [tauriCli, "signer", "sign", "-f", key, file], {
      cwd: appDir,
      env: { ...cleanEnv(env), TAURI_SIGNING_PRIVATE_KEY_PASSWORD: password },
      encoding: "utf8",
      stdio: ["ignore", "pipe", "pipe"],
    });
    if (r.error) fail(`could not start the Tauri CLI: ${r.error.message}`);
    if (r.status !== 0) fail(`the update key did not sign (wrong password?):\n${r.stderr.trim()}`);
    const verdict = verifyMinisign(fs.readFileSync(file), fs.readFileSync(`${file}.sig`, "utf8"), pubkey);
    if (verdict.startsWith("invalid: ")) fail(`the update key is not the pair of tauri.conf.json's pubkey: ${verdict.slice(9)}`);
  } finally {
    fs.rmSync(file, { force: true });
    fs.rmSync(`${file}.sig`, { force: true });
  }
  console.log("The update key and its password sign, and verify against tauri.conf.json's pubkey.");
}

/**
 * Whether two root.json files give each role the same keys: the export's root must name the
 * repository's keys, or its plugins get no Papote badge and the dev key may have been used.
 * @param {string} a @param {string} b
 */
export function sameRoleKeys(a, b) {
  const roles = (/** @type {string} */ f) => {
    const r = JSON.parse(fs.readFileSync(f, "utf8")).signed.roles;
    return JSON.stringify(Object.keys(r).sort().map((k) => [k, [...r[k].keyids].sort(), r[k].threshold]));
  };
  return roles(a) === roles(b);
}

/**
 * Fails unless the newest root of the export (`<exportDir>/metadata`) gives each role the keys of
 * the newest root of the repository, so a rotated root is followed.
 * @param {string} exportDir @param {string} repoDir
 */
export function checkExportRoot(exportDir, repoDir) {
  const exportRoot = latestRootPath(exportDir);
  if (!sameRoleKeys(exportRoot, latestRootPath(repoDir))) fail(`${exportRoot} does not name the release repository's keys: the built-in plugins were not signed with them`);
}

/**
 * The checks of what the build made, before anything is copied for publish.
 * @param {string} installer @param {string} version @param {string} pubkey
 * @param {string} root The repository's 1.root.json, the trust anchor papote-server embeds.
 * @param {string} repoDir The release repository, whose newest root the export must follow.
 */
function checkBuilt(installer, version, pubkey, root, repoDir) {
  const verdict = verifyMinisign(fs.readFileSync(installer), fs.readFileSync(`${installer}.sig`, "utf8"), pubkey);
  if (verdict.startsWith("invalid: ")) fail(`the installer's .sig does not verify: ${verdict.slice(9)}`);
  if (!verdict.split("\t").includes(`version:${version}`)) fail(`the installer's signature does not name version ${version}: ${verdict}`);
  checkExportRoot(path.join(releaseDir, "builtin-plugins"), repoDir);
  const server = fs.readFileSync(path.join(releaseDir, "papote-server.exe"));
  if (server.indexOf(fs.readFileSync(root)) === -1) fail("papote-server.exe does not embed the repository's root (PAPOTE_CATALOGUE_ROOT)");
  for (const exe of ["papote-server.exe", "papote-app.exe"]) {
    const bytes = exe === "papote-server.exe" ? server : fs.readFileSync(path.join(releaseDir, exe));
    if (bytes.indexOf("https://localhost:8443") !== -1) fail(`${exe} names https://localhost:8443: a release-test build's PAPOTE_RELEASE_URL is in it`);
  }
}

/**
 * Writes `build-<version>.json` beside the installers: the commit built, when, and the sha256 of
 * the installer, its .sig and each package, so what shipped can be traced to its sources.
 * @param {string} dir @param {{ version: string, commit: string, installer: string, packages: string }} o
 * @returns {string} The record's path.
 */
export function writeBuildRecord(dir, { version, commit, installer, packages }) {
  const hash = (/** @type {string} */ f) => crypto.createHash("sha256").update(fs.readFileSync(f)).digest("hex");
  const record = {
    version,
    commit,
    built: new Date().toISOString(),
    installer: { [path.basename(installer)]: hash(installer), [`${path.basename(installer)}.sig`]: hash(`${installer}.sig`) },
    plugins: Object.fromEntries(fs.readdirSync(packages).filter((f) => f.endsWith(".zip")).sort().map((f) => [f, hash(path.join(packages, f))])),
  };
  const file = path.join(dir, `build-${version}.json`);
  fs.writeFileSync(file, `${JSON.stringify(record, null, 2)}
`);
  return file;
}

/** Copies the 16 packages the export holds into `dest` (made new). @param {string} dest */
function keepPackages(dest) {
  const ids = loadList();
  const zips = fs.existsSync(zipsDir) ? fs.readdirSync(zipsDir).filter((f) => f.endsWith(".zip")) : [];
  const missing = ids.filter((id) => !zips.some((z) => z.startsWith(`${id}-`) && /^\d/.test(z.slice(id.length + 1))));
  if (missing.length > 0 || zips.length !== ids.length) fail(`${zipsDir} does not hold the ${ids.length} packages (missing: ${missing.join(", ") || "none"}; found ${zips.length})`);
  fs.rmSync(dest, { recursive: true, force: true });
  fs.mkdirSync(dest, { recursive: true });
  for (const z of zips) fs.copyFileSync(path.join(zipsDir, z), path.join(dest, z));
}

/**
 * Runs the production build.
 * @param {import("./paths.mjs").Settings} s @param {NodeJS.ProcessEnv} env
 */
export async function build(s, env) {
  requireRepository(s);
  if (env.PAPOTE_RELEASE_URL) fail("unset PAPOTE_RELEASE_URL: it replaces crates/release-repositories.json's list in the build");
  const version = workspaceVersion();
  refuseIfPublished(s.repoDir, version);
  const tuf = tufKeys(s, env);
  const { key, pub } = updateKey(s, env);
  const pubkey = minisignPublicKey(pub);
  if (!samePublicKey(configuredPubkey(), pubkey)) fail(`${pub} is not the pubkey in crates/papote-app/tauri.conf.json`);
  checkBuildTools();
  const commit = requireCleanTree(checkout, env);
  const password = await updateKeyPassword(env);
  checkUpdateKey(s.buildDir, key, password, pubkey, env);

  const root = path.join(s.repoDir, "metadata", "1.root.json");
  const steps = buildSteps({ env, root, tuf, key, password });
  console.log(`Building Papote ${version} from commit ${commit}, signed, for crates/release-repositories.json's addresses.`);
  const started = Date.now();
  for (const step of steps.compile) runStep(step);
  runStep(steps.app);
  // What is bundled must still be that commit: nothing edited, added or committed meanwhile.
  if (requireCleanTree(checkout, env) !== commit) fail(`HEAD moved during the build (it was ${commit}): build again`);
  const bundling = Date.now();
  runStep(steps.bundle);
  const minutes = ((Date.now() - started) / 60000).toFixed(1);
  const installer = takeInstaller(version, bundling, s.installersDir);
  try {
    checkBuilt(installer, version, pubkey, root, s.repoDir);
  } catch (e) {
    fs.rmSync(installer, { force: true });
    fs.rmSync(`${installer}.sig`, { force: true });
    throw e;
  }
  keepPackages(path.join(s.pluginsRoot, version));
  const record = writeBuildRecord(s.installersDir, { version, commit, installer, packages: path.join(s.pluginsRoot, version) });
  console.log(`Built Papote ${version} from commit ${commit} in ${minutes} min: ${installer} (and its .sig), and the ${loadList().length} plugin packages in ${path.join(s.pluginsRoot, version)}. Record: ${record}.`);
  console.log("Checked: the installer's signature, the root embedded in papote-server, the built-in plugins signed with the repository's keys.");
  console.log("Next: node tools/release/release.mjs publish");
}

