// Run with `node --test tools/release/versions.test.mjs`. The plugin versions other builds use
// (versions.mjs), read from throwaway git repositories (a bare origin with dev and main), a
// catalogue made up here (the fetch is injected: no network) and a release folder in a temp
// folder; then prepare.mjs on both branches, so dev and main never give a plugin the same number.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { settings } from "./paths.mjs";
import { commit, plan, prepare } from "./prepare.mjs";
import { catalogueVersions, pickVersion, usedVersions } from "./versions.mjs";

const hasGit = spawnSync("git", ["--version"]).status === 0;
const DATE = "2026-12-20";

/** A fresh temporary folder, removed after `use`. @param {(dir: string) => unknown} use */
async function inTemp(use) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-versions-"));
  try {
    return await use(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/** Runs git in `dir` with a throwaway identity. @param {string} dir @param {string[]} args */
function git(dir, args) {
  const r = spawnSync("git", ["-C", dir, "-c", "user.name=t", "-c", "user.email=t@example.invalid", "-c", "commit.gpgsign=false", "-c", "core.autocrlf=false", ...args], { encoding: "utf8" });
  assert.equal(r.status, 0, `git ${args.join(" ")}: ${r.stderr}`);
  return r.stdout.trim();
}

/** @param {string} root @param {Record<string, string>} files */
function write(root, files) {
  for (const [rel, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(root, rel)), { recursive: true });
    fs.writeFileSync(path.join(root, rel), text);
  }
}

/** @param {string} root @param {string} rel */
const read = (root, rel) => fs.readFileSync(path.join(root, rel), "utf8");
/** @param {unknown} v */
const json = (v) => `${JSON.stringify(v, null, 2)}\n`;
/** A Cargo.lock naming `pkgs` (name → version). @param {Record<string, string>} pkgs */
const lock = (pkgs) => `version = 4\n${Object.entries(pkgs).map(([n, v]) => `\n[[package]]\nname = "${n}"\nversion = "${v}"\n`).join("")}`;
/** A plugin's plugin.json and package.json at `version`. @param {string} id @param {string} name @param {string} version */
const plugin = (id, name, version) => ({
  [`plugins/${id}/plugin.json`]: json({ id, name, version, releaseNotes: "Rebuilt for Papote 0.1.12." }),
  [`plugins/${id}/package.json`]: json({ name: `papote-plugin-${id}`, version }),
});

/** Papote's shape on both branches, alpha at 0.15.4 (with a backend), beta at 1.0.0; gamma on dev only. */
const BASE = {
  "Cargo.toml": '[workspace]\nmembers = []\n\n[workspace.package]\nversion = "0.1.12"\n',
  "Cargo.lock": lock({ "papote-plugin-sdk": "0.1.12" }),
  "CHANGELOG.md": "# Changelog\n\n## [Unreleased]\n\n## [0.1.12] - 2026-12-13\n",
  ...plugin("alpha", "Alpha", "0.15.4"),
  "plugins/alpha/backend/Cargo.toml": '[package]\nname = "papote-plugin-alpha"\nversion = "0.15.4"\n',
  "plugins/alpha/backend/Cargo.lock": lock({ "papote-plugin-alpha": "0.15.4", "papote-plugin-sdk": "0.1.12" }),
  "plugins/alpha/CHANGELOG.md": "# Changelog\n\n## [Unreleased]\n\n## [0.15.4] - 2026-12-13\n",
  ...plugin("beta", "Beta", "1.0.0"),
};

/** A bare origin with main (BASE) and dev (BASE and gamma), and a seed clone to push more from. @param {string} tmp */
function makeOrigin(tmp) {
  const origin = path.join(tmp, "origin.git");
  const seed = path.join(tmp, "seed");
  git(tmp, ["init", "-q", "--bare", "-b", "main", origin]);
  git(tmp, ["init", "-q", "-b", "main", seed]);
  write(seed, BASE);
  git(seed, ["add", "-A"]);
  git(seed, ["commit", "-q", "-m", "0.1.12"]);
  git(seed, ["remote", "add", "origin", origin]);
  git(seed, ["push", "-q", "origin", "main"]);
  git(seed, ["checkout", "-q", "-b", "dev"]);
  write(seed, plugin("gamma", "Gamma", "0.3.0"));
  git(seed, ["add", "-A"]);
  git(seed, ["commit", "-q", "-m", "gamma"]);
  git(seed, ["push", "-q", "origin", "dev"]);
  return { origin, seed };
}

/** A checkout of `branch`, with the config prepare.mjs's own git calls take. @param {string} tmp @param {string} origin @param {string} branch */
function cloneOn(tmp, origin, branch) {
  const dir = path.join(tmp, `on-${branch}`);
  git(tmp, ["clone", "-q", "-b", branch, origin, dir]);
  for (const [k, v] of [["user.name", "t"], ["user.email", "t@example.invalid"], ["commit.gpgsign", "false"], ["core.autocrlf", "false"]]) git(dir, ["config", k, v]);
  return dir;
}

/** A signed targets.json listing `names` (target name → custom). @param {Record<string, Record<string, unknown>>} names */
const targetsJson = (names) => JSON.stringify({ signed: { version: 3, targets: Object.fromEntries(Object.entries(names).map(([n, custom]) => [n, { length: 1, custom }])) } });

/** The served catalogue, answering `answer` and recording the addresses asked. @param {() => Promise<Buffer | null>} answer */
function served(answer) {
  /** @type {string[]} */
  const asked = [];
  return { asked, fetch: (/** @type {string} */ url) => (asked.push(url), answer()) };
}
const PUBLISHED = () => served(async () => Buffer.from(targetsJson({ "plugins/alpha/0.15.4/alpha-0.15.4.zip": {}, "papote/0.1.12/Papote_0.1.12_x64-setup.exe": {} })));

/** The release folder's settings, in `tmp`. @param {string} tmp */
const releaseIn = (tmp) => settings([], { PAPOTE_RELEASE_DIR: path.join(tmp, "release"), PAPOTE_RELEASE_PAGES: path.join(tmp, "pages") });

/** Plays `cargo update -w --offline`: each Cargo.lock takes the workspace's and its [package]'s versions. @param {string} root */
function fakeCargo(root) {
  return (/** @type {string} */ dir) => {
    const sdk = /\[workspace\.package\][\s\S]*?version = "([^"]+)"/.exec(read(root, "Cargo.toml"))?.[1] ?? "";
    const file = path.join(dir, "Cargo.lock");
    let text = fs.readFileSync(file, "utf8").replace(/(name = "papote-plugin-sdk"\nversion = ")[^"]+/, `$1${sdk}`);
    const toml = path.join(dir, "Cargo.toml");
    const m = fs.existsSync(toml) ? /\[package\]\nname = "([^"]+)"\nversion = "([^"]+)"/.exec(fs.readFileSync(toml, "utf8")) : null;
    if (m) text = text.replace(new RegExp(`(name = "${m[1]}"\\nversion = ")[^"]+`), `$1${m[2]}`);
    fs.writeFileSync(file, text);
  };
}

/** Prepares `version` in `root` with the versions used elsewhere; its log lines. @param {string} root @param {string} version @param {string[]} ids @param {any} o */
async function prepareWith(root, version, ids, { fetch = PUBLISHED().fetch, release, branch }) {
  const used = await usedVersions({ root, ids, fetch, release });
  /** @type {string[]} */
  const lines = [];
  prepare({ root, version, date: DATE, ids, used, cargo: fakeCargo(root), log: (l) => lines.push(l), branch });
  return lines;
}

/** Asserts that `promise` stops with `message` and leaves the checkout as it was. @param {string} root @param {Promise<unknown>} promise @param {RegExp} message */
async function stops(root, promise, message) {
  const head = git(root, ["rev-parse", "HEAD"]);
  await assert.rejects(promise, message);
  assert.equal(git(root, ["status", "--porcelain"]), "", "nothing written in the checkout");
  assert.equal(git(root, ["rev-parse", "HEAD"]), head);
}

test("pickVersion takes the patch above its own and every used x.y.z of the same line, compared as numbers", () => {
  const used = (/** @type {Record<string, string>} */ o) => new Map(Object.entries(o).map(([v, w]) => [v, [w]]));
  assert.deepEqual(pickVersion("0.15.4", undefined), { version: "0.15.5", skipped: [] });
  assert.deepEqual(pickVersion("0.15.4", used({ "0.15.4": "origin/main" })), { version: "0.15.5", skipped: [] });
  const r = pickVersion("0.15.4", used({ "0.15.6": "origin/dev", "0.15.7": "the published catalogue" }));
  assert.equal(r.version, "0.15.8");
  assert.deepEqual(r.skipped, [{ version: "0.15.6", where: ["origin/dev"] }, { version: "0.15.7", where: ["the published catalogue"] }]);
  assert.equal(pickVersion("0.15.4", used({ "0.16.2": "origin/dev", "1.15.9": "origin/dev" })).version, "0.15.5", "another line leaves this one alone");
  assert.equal(pickVersion("0.15.4", used({ "0.15.9": "a", "0.15.10": "b" })).version, "0.15.11", "10 is above 9");
  assert.equal(pickVersion("0.15.4", used({ "0.15.30-beta.1": "a", "0.15": "b", "x": "c" })).version, "0.15.5", "other forms are ignored");
  assert.equal(pickVersion("0.15.12", used({ "0.15.5": "origin/dev" })).version, "0.15.13", "a lower used one changes nothing");
  assert.throws(() => pickVersion("1.0", undefined), /not x\.y\.z/);
});

test("catalogueVersions reads plugins/<id>/<version>/<file> names, yanked ones too, and refuses a bad document", () => {
  /** @type {Map<string, Map<string, string[]>>} */
  const used = new Map();
  catalogueVersions(targetsJson({ "plugins/alpha/0.15.7/a.zip": {}, "plugins/alpha/0.15.8/a.zip": { yanked: true }, "papote/0.1.12/x.exe": {}, "plugins/alpha/bad": {} }), "cat", "the catalogue", used);
  assert.deepEqual([...(used.get("alpha")?.keys() ?? [])].sort(), ["0.15.7", "0.15.8"]);
  assert.deepEqual(used.get("alpha")?.get("0.15.8"), ["cat"]);
  assert.equal(used.size, 1);
  assert.throws(() => catalogueVersions("<html>", "cat", "the catalogue", new Map()), /the catalogue is not JSON/);
  assert.throws(() => catalogueVersions('{"signed":{}}', "cat", "the catalogue", new Map()), /the catalogue has no signed\.targets object/);
  assert.throws(() => catalogueVersions('{"signed":{"targets":[]}}', "cat", "the catalogue", new Map()), /no signed\.targets object/);
  assert.throws(() => catalogueVersions("null", "cat", "the catalogue", new Map()), /no signed\.targets object/);
});

test("plan and prepare refuse to run without the versions used elsewhere", { skip: !hasGit && "needs git" }, () =>
  inTemp((tmp) => {
    const { origin } = makeOrigin(tmp);
    const main = cloneOn(tmp, origin, "main");
    assert.throws(() => plan(main, "0.1.13", DATE, ["alpha"], /** @type {any} */ (undefined)), /versions used elsewhere/);
    assert.throws(() => prepare(/** @type {any} */ ({ root: main, version: "0.1.13", date: DATE, ids: ["alpha"], cargo: () => {}, log: () => {} })), /versions used elsewhere/);
    assert.equal(git(main, ["status", "--porcelain"]), "");
  }));

test("dev prepared and pushed: main, from the same 0.15.4, gets the next number, in every file", { skip: !hasGit && "needs git" }, () =>
  inTemp(async (tmp) => {
    const { origin } = makeOrigin(tmp);
    const release = releaseIn(tmp);
    const dev = cloneOn(tmp, origin, "dev");
    const cat = PUBLISHED();
    const devUsed = await usedVersions({ root: dev, ids: ["alpha", "beta", "gamma"], fetch: cat.fetch, release, now: () => 42 });
    assert.deepEqual(cat.asked, ["https://papotelabs.github.io/releases/metadata/targets.json?t=42"]);
    assert.deepEqual(devUsed.get("gamma"), new Map([["0.3.0", ["origin/dev"]]]), "absent from main: not an error");
    assert.deepEqual(devUsed.get("alpha"), new Map([["0.15.4", ["origin/dev", "origin/main", "the published catalogue"]]]));
    prepare({ root: dev, version: "0.2.0-beta.1", date: DATE, ids: ["alpha", "beta", "gamma"], used: devUsed, cargo: fakeCargo(dev), log: () => {}, branch: "dev" });
    assert.equal(JSON.parse(read(dev, "plugins/alpha/plugin.json")).version, "0.15.5");
    commit(dev);
    git(dev, ["push", "-q", "origin", "dev"]);

    const main = cloneOn(tmp, origin, "main");
    const lines = await prepareWith(main, "0.1.13", ["alpha", "beta"], { release, branch: "main" });
    assert.equal(JSON.parse(read(main, "plugins/alpha/plugin.json")).version, "0.15.6");
    assert.equal(JSON.parse(read(main, "plugins/alpha/package.json")).version, "0.15.6");
    assert.match(read(main, "plugins/alpha/backend/Cargo.toml"), /\[package\]\nname = "papote-plugin-alpha"\nversion = "0\.15\.6"/);
    assert.match(read(main, "plugins/alpha/backend/Cargo.lock"), /papote-plugin-alpha"\nversion = "0\.15\.6"/);
    assert.match(read(main, "plugins/alpha/CHANGELOG.md"), /## \[Unreleased\]\n\n## \[0\.15\.6\] - 2026-12-20\n/);
    assert.equal(JSON.parse(read(main, "plugins/beta/plugin.json")).version, "1.0.2", "dev took 1.0.1");
    assert.match(read(main, "CHANGELOG.md"), /Alpha 0\.15\.6 and Beta 1\.0\.2\./);
    const said = lines.join("\n");
    assert.match(said, /alpha\s+0\.15\.4 -> 0\.15\.6 {2}\(skips 0\.15\.5: origin\/dev\)/, said);
    assert.match(said, /beta\s+1\.0\.0 -> 1\.0\.2 {2}\(skips 1\.0\.1: origin\/dev\)/, said);
  }));

test("a version only in the catalogue, a yanked one, or only in the local release repository is skipped too", { skip: !hasGit && "needs git" }, () =>
  inTemp(async (tmp) => {
    const { origin } = makeOrigin(tmp);
    const release = releaseIn(tmp);
    const main = cloneOn(tmp, origin, "main");
    const cat = served(async () => Buffer.from(targetsJson({ "plugins/alpha/0.15.7/a.zip": {}, "plugins/alpha/0.15.8/a.zip": { yanked: true } })));
    const used = await usedVersions({ root: main, ids: ["alpha"], fetch: cat.fetch, release });
    assert.equal(pickVersion("0.15.4", used.get("alpha")).version, "0.15.9");

    // publish put 0.15.10 in the local repository; Pages does not serve it yet.
    write(release.repoDir, { "metadata/1.root.json": "{}", "metadata/targets.json": targetsJson({ "plugins/alpha/0.15.10/a.zip": {} }) });
    const lines = await prepareWith(main, "0.1.13", ["alpha"], { fetch: cat.fetch, release, branch: "main" });
    assert.equal(JSON.parse(read(main, "plugins/alpha/plugin.json")).version, "0.15.11");
    assert.match(lines.join("\n"), /0\.15\.4 -> 0\.15\.11 {2}\(skips 0\.15\.7: the published catalogue; 0\.15\.8: the published catalogue; 0\.15\.10: the local release repository\)/);
  }));

test("the local release repository, once made, must be readable", { skip: !hasGit && "needs git" }, () =>
  inTemp(async (tmp) => {
    const { origin } = makeOrigin(tmp);
    const release = releaseIn(tmp);
    const main = cloneOn(tmp, origin, "main");
    write(release.repoDir, { "metadata/1.root.json": "{}" });
    const run = () => prepareWith(main, "0.1.13", ["alpha"], { release, branch: "main" });
    await stops(main, run(), /the local release repository \(.*targets\.json\) cannot be read/);
    write(release.repoDir, { "metadata/targets.json": "not json" });
    await stops(main, run(), /the local release repository \(.*\) is not JSON/);
  }));

test("it stops, writing nothing, when origin or a branch cannot be fetched", { skip: !hasGit && "needs git" }, () =>
  inTemp(async (tmp) => {
    const { origin } = makeOrigin(tmp);
    const release = releaseIn(tmp);
    const main = cloneOn(tmp, origin, "main");
    const run = () => prepareWith(main, "0.1.13", ["alpha"], { release, branch: "main" });
    git(origin, ["branch", "-D", "dev"]);
    await stops(main, run(), /git fetch origin dev main failed: .*dev/);
    fs.renameSync(origin, `${origin}-gone`);
    await stops(main, run(), /git fetch origin dev main failed[\s\S]*check the network/);
  }));

test("it stops, writing nothing, when the catalogue answers 404, an error, not JSON or no targets", { skip: !hasGit && "needs git" }, () =>
  inTemp(async (tmp) => {
    const { origin } = makeOrigin(tmp);
    const release = releaseIn(tmp);
    const main = cloneOn(tmp, origin, "main");
    const run = (/** @type {() => Promise<Buffer | null>} */ answer) => prepareWith(main, "0.1.13", ["alpha"], { fetch: served(answer).fetch, release, branch: "main" });
    await stops(main, run(async () => null), /the published catalogue \(https:.*targets\.json\) answers 404/);
    await stops(main, run(async () => { throw new Error("HTTP 503"); }), /the published catalogue .* cannot be read: HTTP 503/);
    await stops(main, run(async () => Buffer.from("<html>")), /the published catalogue .* is not JSON/);
    await stops(main, run(async () => Buffer.from('{"signed":{}}')), /the published catalogue .* has no signed\.targets object/);
  }));

test("it stops, writing nothing, when the other branch's manifest cannot be read or has no version", { skip: !hasGit && "needs git" }, () =>
  inTemp(async (tmp) => {
    const { origin, seed } = makeOrigin(tmp);
    const release = releaseIn(tmp);
    const dev = cloneOn(tmp, origin, "dev");
    git(seed, ["checkout", "-q", "main"]);
    write(seed, { "plugins/alpha/plugin.json": "{ broken" });
    git(seed, ["commit", "-q", "-am", "broken"]);
    git(seed, ["push", "-q", "origin", "main"]);
    const run = () => prepareWith(dev, "0.2.0-beta.1", ["alpha"], { release, branch: "dev" });
    await stops(dev, run(), /origin\/main:plugins\/alpha\/plugin\.json is not JSON/);
    write(seed, { "plugins/alpha/plugin.json": json({ id: "alpha" }) });
    git(seed, ["commit", "-q", "-am", "no version"]);
    git(seed, ["push", "-q", "origin", "main"]);
    await stops(dev, run(), /origin\/main:plugins\/alpha\/plugin\.json has no version/);
  }));
