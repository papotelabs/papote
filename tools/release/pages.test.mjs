// Run with `node --test tools/release/pages.test.mjs`. Publishing to the Pages repository: the
// plan, the clone's checks, the push to a bare repository made here (no network, no GitHub), the
// workflow's newer timestamp taken first, a refused push undone, and the read-back.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { canonicalJson, sha256 } from "./metadata.mjs";
import { SIGNER_FILE, SITE, builtCommit, checkClone, feedInstallers, pagesPlan, pushPages, syncPages, waitForPages } from "./pages.mjs";
import { settings } from "./paths.mjs";

const hasGit = spawnSync("git", ["--version"]).status === 0;
const V = "0.1.13";
const EXE = `Papote_${V}_x64-setup.exe`;
const INSTALLER = `https://github.com/papotelabs/papote/releases/download/v${V}/${EXE}`;

/** A fresh temporary folder, removed after `use`. @param {(dir: string) => unknown} use */
async function inTemp(use) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-pages-"));
  try {
    return await use(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/** Runs `use` with console.log and console.warn silenced. @param {() => Promise<unknown>} use */
async function quietly(use) {
  const { log, warn } = console;
  console.log = () => {};
  console.warn = () => {};
  try {
    return await use();
  } finally {
    Object.assign(console, { log, warn });
  }
}

/** git in `dir`, failing the test on error. @param {string} dir @param {string[]} args */
function g(dir, ...args) {
  const r = spawnSync("git", ["-C", dir, ...args], { encoding: "utf8" });
  assert.equal(r.status, 0, `git ${args.join(" ")}: ${r.stderr}`);
  return r.stdout.trim();
}

/** A clone of `origin` with an identity of its own. @param {string} origin @param {string} dir */
function cloneOf(origin, dir) {
  const r = spawnSync("git", ["clone", "-q", origin, dir], { encoding: "utf8" });
  assert.equal(r.status, 0, r.stderr);
  g(dir, "config", "user.name", "Test");
  g(dir, "config", "user.email", "test@example.test");
  g(dir, "config", "commit.gpgsign", "false");
  return dir;
}

/** An Ed25519 timestamp key: the root's entry and a signer. */
function timestampKey() {
  const { publicKey, privateKey } = crypto.generateKeyPairSync("ed25519");
  const hex = Buffer.from(/** @type {string} */ (publicKey.export({ format: "jwk" }).x), "base64url").toString("hex");
  const keyid = crypto.createHash("sha256").update(hex).digest("hex");
  const root = { _type: "root", version: 1, keys: { [keyid]: { keytype: "ed25519", keyval: { public: hex } } }, roles: { timestamp: { keyids: [keyid], threshold: 1 } } };
  const sign = (/** @type {object} */ signed) => JSON.stringify({ signatures: [{ keyid, sig: crypto.sign(null, Buffer.from(canonicalJson(signed)), privateKey).toString("hex") }], signed });
  return { root, sign };
}

/**
 * A release folder (its repository with an installer, a plugin and a feed), a bare origin holding
 * the Pages repository's first commit, and the clone the release pushes from.
 * @param {string} dir
 */
function setUp(dir) {
  const key = timestampKey();
  const s = settings([], { PAPOTE_RELEASE_DIR: path.join(dir, "release"), PAPOTE_RELEASE_PAGES: path.join(dir, "clone") });
  const snapshot = JSON.stringify({ signatures: [], signed: { _type: "snapshot", version: 2 } });
  const timestamp = (/** @type {number} */ v) => key.sign({ _type: "timestamp", version: v, meta: { "snapshot.json": { version: 2, hashes: { sha256: sha256(snapshot) } } } });
  const files = {
    "metadata/1.root.json": JSON.stringify({ signatures: [], signed: key.root }),
    "metadata/targets.json": "{}",
    "metadata/snapshot.json": snapshot,
    "metadata/timestamp.json": timestamp(3),
    [`targets/papote/${V}/${EXE}`]: "installer",
    [`targets/papote/${V}/${EXE}.sig`]: "sig",
    "targets/plugins/git/1.0.0/git-1.0.0.zip": "zip",
    "updater/stable/latest.json": JSON.stringify({ version: V, platforms: { "windows-x86_64": { signature: "s", url: INSTALLER } } }),
  };
  for (const [name, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(s.repoDir, name)), { recursive: true });
    fs.writeFileSync(path.join(s.repoDir, name), text);
  }
  fs.mkdirSync(s.installersDir, { recursive: true });
  fs.writeFileSync(path.join(s.installersDir, `build-${V}.json`), JSON.stringify({ commit: "c".repeat(40) }));

  const origin = path.join(dir, "origin.git");
  assert.equal(spawnSync("git", ["init", "-q", "--bare", "-b", "main", origin]).status, 0);
  const first = cloneOf(origin, path.join(dir, "first"));
  fs.writeFileSync(path.join(first, "README.md"), "Papote's release repository\n");
  fs.writeFileSync(path.join(first, ".gitattributes"), "* -text\n");
  g(first, "add", ".");
  g(first, "commit", "-q", "-m", "Start");
  g(first, "push", "-q", "origin", "HEAD:main");
  cloneOf(origin, s.pagesDir);
  return { s, origin, timestamp, files };
}

/** A fetch where every installer downloads. @type {import("./verify.mjs").Get} */
const found = async () => ({ status: 200, headers: {}, body: Buffer.alloc(0) });

test("the plan copies all but the installers, content first and the feeds last, and deletes nothing", () => {
  const local = new Map([
    ["updater/stable/latest.json", "f2"],
    ["metadata/timestamp.json", "t2"],
    ["metadata/snapshot.json", "s2"],
    ["metadata/targets.json", "g2"],
    ["metadata/2.root.json", "r2"],
    ["metadata/1.root.json", "r1"],
    ["targets/plugins/git/1.0.0/git-1.0.0.zip", "z"],
    ["targets/plugins/files/1.0.0/files-1.0.0.zip", "z2"],
    [`targets/papote/${V}/${EXE}`, "i"],
  ]);
  const site = new Map([
    ["metadata/1.root.json", "r1"],
    ["targets/plugins/git/1.0.0/git-1.0.0.zip", "z"],
    ["metadata/timestamp.json", "t1"],
    ["targets/old/only-here.zip", "o"],
    ["index.html", "the site's own page"],
  ]);
  const { copy, extra } = pagesPlan(local, site);
  assert.deepEqual(copy, [
    "targets/plugins/files/1.0.0/files-1.0.0.zip",
    "metadata/2.root.json",
    "metadata/targets.json",
    "metadata/snapshot.json",
    "metadata/timestamp.json",
    "updater/stable/latest.json",
  ]);
  assert.deepEqual(extra, ["targets/old/only-here.zip"]);
});

test("the build record gives the signer's commit", () =>
  inTemp((dir) => {
    assert.equal(builtCommit(dir, V), null);
    fs.writeFileSync(path.join(dir, `build-${V}.json`), JSON.stringify({ commit: "a".repeat(40) }));
    assert.equal(builtCommit(dir, V), "a".repeat(40));
    fs.writeFileSync(path.join(dir, `build-${V}.json`), JSON.stringify({ commit: "HEAD; rm -rf /" }));
    assert.throws(() => builtCommit(dir, V), /names no commit/);
  }));

test("a release is pushed to the Pages repository's site/, without installers, then nothing more", { skip: !hasGit && "needs git" }, () =>
  inTemp(async (dir) => {
    const { s, origin, files } = setUp(dir);
    assert.equal(await quietly(() => pushPages(s, { message: `Papote ${V}`, signerCommit: builtCommit(s.installersDir, V), fetch: found })), true);
    const check = cloneOf(origin, path.join(dir, "check"));
    assert.equal(g(check, "log", "-1", "--format=%s"), `Papote ${V}`);
    for (const [name, text] of Object.entries(files)) {
      const there = path.join(check, SITE, ...name.split("/"));
      if (name.startsWith("targets/papote/")) assert.ok(!fs.existsSync(there), `${name} is not copied`);
      else assert.equal(fs.readFileSync(there, "utf8"), text, name);
    }
    assert.equal(fs.readFileSync(path.join(check, ...SIGNER_FILE.split("/")), "utf8"), `${"c".repeat(40)}\n`);
    assert.equal(fs.readFileSync(path.join(check, "README.md"), "utf8"), "Papote's release repository\n", "the rest is left alone");

    assert.equal(await quietly(() => pushPages(s, { message: "again", fetch: found })), false, "nothing new");
    assert.equal(g(s.pagesDir, "log", "-1", "--format=%s"), `Papote ${V}`);
  }));

test("a feed whose installer does not download is not pushed", { skip: !hasGit && "needs git" }, () =>
  inTemp(async (dir) => {
    const { s } = setUp(dir);
    /** @type {string[]} */
    const asked = [];
    /** @type {import("./verify.mjs").Get} */
    const draft = async (url, o) => (asked.push(`${o?.method} ${url}`), { status: 404, headers: {}, body: Buffer.alloc(0) });
    await assert.rejects(quietly(() => pushPages(s, { message: "m", fetch: draft })), /answers HTTP 404: publish the GitHub release first/);
    assert.deepEqual(asked, [`HEAD ${INSTALLER}`]);
    assert.deepEqual(feedInstallers(s.repoDir, ["metadata/timestamp.json", "updater/stable/latest.json"]), [INSTALLER]);
    assert.equal(g(s.pagesDir, "status", "--porcelain"), "", "nothing copied");
    assert.equal(g(s.pagesDir, "log", "-1", "--format=%s"), "Start");
  }));

test("the workflow's newer timestamp is pulled and taken before anything is copied", { skip: !hasGit && "needs git" }, () =>
  inTemp(async (dir) => {
    const { s, origin, timestamp } = setUp(dir);
    await quietly(() => pushPages(s, { message: `Papote ${V}`, fetch: found }));
    const workflow = cloneOf(origin, path.join(dir, "workflow"));
    fs.writeFileSync(path.join(workflow, SITE, "metadata", "timestamp.json"), timestamp(4));
    g(workflow, "commit", "-q", "-am", "Re-sign the timestamp");
    g(workflow, "push", "-q", "origin", "HEAD:main");

    await quietly(async () => syncPages(s));
    assert.equal(fs.readFileSync(path.join(s.repoDir, "metadata", "timestamp.json"), "utf8"), timestamp(4), "the local copy continues from it");
    assert.equal(await quietly(() => pushPages(s, { message: "m", fetch: found })), false, "and pushing rolls nothing back");

    fs.writeFileSync(path.join(workflow, SITE, "metadata", "timestamp.json"), JSON.stringify({ signatures: [], signed: { _type: "timestamp", version: 99 } }));
    g(workflow, "commit", "-q", "-am", "Planted");
    g(workflow, "push", "-q", "origin", "HEAD:main");
    assert.throws(() => syncPages(s), /not signed by the repository's timestamp key/);
    assert.equal(fs.readFileSync(path.join(s.repoDir, "metadata", "timestamp.json"), "utf8"), timestamp(4));
  }));

test("a refused push is undone, leaving the clone as pulled", { skip: !hasGit && "needs git" }, () =>
  inTemp(async (dir) => {
    const { s, origin } = setUp(dir);
    const hook = path.join(origin, "hooks", "pre-receive");
    fs.writeFileSync(hook, "#!/bin/sh\necho refused >&2\nexit 1\n", { mode: 0o755 });
    const stderr = process.stderr.write;
    process.stderr.write = () => true;
    try {
      await assert.rejects(quietly(() => pushPages(s, { message: "m", fetch: found })), /git push .* failed.*the commit was undone/);
    } finally {
      process.stderr.write = stderr;
    }
    assert.equal(g(s.pagesDir, "log", "-1", "--format=%s"), "Start");
    assert.equal(g(s.pagesDir, "status", "--porcelain", "--untracked-files=all"), "");
    fs.rmSync(hook);
    assert.equal(await quietly(() => pushPages(s, { message: "m", fetch: found })), true, "run again, it goes");
  }));

test("a clone that is not one, dirty, on another branch or without origin is refused", { skip: !hasGit && "needs git" }, () =>
  inTemp((dir) => {
    const { s } = setUp(dir);
    assert.throws(() => checkClone(path.join(dir, "nowhere")), /is not a clone of papotelabs\/releases/);
    fs.writeFileSync(path.join(s.pagesDir, "stray.txt"), "x");
    assert.throws(() => checkClone(s.pagesDir), /has uncommitted changes/);
    fs.rmSync(path.join(s.pagesDir, "stray.txt"));
    g(s.pagesDir, "switch", "-q", "-c", "other");
    assert.throws(() => checkClone(s.pagesDir), /is on other, not main/);
    g(s.pagesDir, "switch", "-q", "main");
    g(s.pagesDir, "remote", "remove", "origin");
    assert.throws(() => checkClone(s.pagesDir), /has no remote origin/);
    g(s.pagesDir, "remote", "add", "origin", "x");
    fs.writeFileSync(path.join(s.pagesDir, ".gitattributes"), "");
    g(s.pagesDir, "commit", "-q", "-am", "No attributes");
    assert.throws(() => checkClone(s.pagesDir), /must hold "\* -text"/);
  }));

test("the read-back waits for the deploy, takes a newer timestamp, and gives up in the end", () =>
  inTemp(async (dir) => {
    const repo = path.join(dir, "repo");
    const put = (/** @type {string} */ name, /** @type {string} */ text) => {
      fs.mkdirSync(path.dirname(path.join(repo, name)), { recursive: true });
      fs.writeFileSync(path.join(repo, name), text);
    };
    put("metadata/snapshot.json", "snap");
    put("metadata/timestamp.json", JSON.stringify({ signed: { version: 5 } }));
    put("updater/stable/latest.json", "feed");
    let deployed = false;
    /** @type {string[]} */
    const lines = [];
    /** @type {import("./verify.mjs").Get} */
    const fetch = async (url) => {
      const name = new URL(url).pathname.replace(/^\/releases\//, "");
      assert.match(new URL(url).search, /^\?t=\d+$/, "past Pages' cache");
      if (!deployed) return { status: 404, headers: {}, body: Buffer.alloc(0) };
      const body = name === "metadata/timestamp.json" ? JSON.stringify({ signed: { version: 6 } }) : fs.readFileSync(path.join(repo, ...name.split("/")), "utf8");
      return { status: 200, headers: {}, body: Buffer.from(body) };
    };
    const base = "https://pages.example.test/releases";
    await assert.rejects(waitForPages(repo, base, { fetch, timeoutMs: 0, intervalMs: 0, log: (l) => lines.push(l) }), /still does not serve the pushed metadata\/snapshot\.json, metadata\/timestamp\.json, updater\/stable\/latest\.json/);
    const later = setTimeout(() => (deployed = true), 30);
    await waitForPages(repo, base, { fetch, timeoutMs: 5000, intervalMs: 10, log: (l) => lines.push(l) });
    clearTimeout(later);
    assert.equal(lines.at(-1), `${base} serves what was pushed.`);
  }));
