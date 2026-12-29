// Run with `node --test tools/release/verify.test.mjs`. The read-back after a release, against a
// release folder made here and Pages and GitHub played in memory: no network.

import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { ReleaseError, installerName } from "../release-common/common.mjs";
import { sha256 } from "./metadata.mjs";
import { feedProblems, releaseProblems, verify } from "./verify.mjs";

/** A fresh temporary folder, removed after `use`. @param {(dir: string) => unknown} use */
async function inTemp(use) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-verify-"));
  try {
    return await use(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/** @param {number} status @param {Buffer | string} body @param {Record<string, string>} [headers] */
const got = (status, body, headers = {}) => ({ status, headers, body: Buffer.from(body) });

const V = "0.1.13";
const EXE = installerName(V);
const INSTALLER = `https://github.com/papotelabs/papote/releases/download/v${V}/${EXE}`;
const PAGES = "https://papotelabs.github.io/releases";

/** A release folder with the feed, the installer, its .sig and their build record. @param {string} root @param {string} [channel] @param {string} [version] */
function releaseFolder(root, channel = "stable", version = V) {
  const V = version;
  const EXE = installerName(V);
  const INSTALLER = `https://github.com/papotelabs/papote/releases/download/v${V}/${EXE}`;
  const feed = Buffer.from(JSON.stringify({ version: V, notes: "n", platforms: { "windows-x86_64": { signature: "s", url: INSTALLER } } }));
  fs.mkdirSync(path.join(root, "repo", "updater", channel), { recursive: true });
  fs.writeFileSync(path.join(root, "repo", "updater", channel, "latest.json"), feed);
  fs.mkdirSync(path.join(root, "installers"));
  const exe = Buffer.from("installer bytes");
  const sig = Buffer.from("sig");
  fs.writeFileSync(path.join(root, "installers", EXE), exe);
  fs.writeFileSync(path.join(root, "installers", `${EXE}.sig`), sig);
  const record = { version: V, commit: "c".repeat(40), installer: { [EXE]: sha256(exe), [`${EXE}.sig`]: sha256(sig) } };
  fs.writeFileSync(path.join(root, "installers", `build-${V}.json`), JSON.stringify(record));
  const sums = Buffer.from(`${sha256(exe)}  ${EXE}\n${sha256(sig)}  ${EXE}.sig\n`);
  const s = /** @type {import("./paths.mjs").Settings} */ ({ repoDir: path.join(root, "repo"), installersDir: path.join(root, "installers") });
  const assets = [
    { name: EXE, size: exe.length, digest: `sha256:${sha256(exe)}`, state: "uploaded", browser_download_url: INSTALLER },
    { name: `${EXE}.sig`, size: sig.length, digest: `sha256:${sha256(sig)}`, state: "uploaded" },
    { name: "SHA256SUMS", size: sums.length, digest: `sha256:${sha256(sums)}`, state: "uploaded" },
  ];
  return { s, feed, exe, release: { tag_name: `v${V}`, draft: false, prerelease: false, assets } };
}

test("feedProblems wants the version, the GitHub installer and the local bytes", () => {
  const feed = (/** @type {string} */ version, /** @type {string} */ url) => JSON.stringify({ version, platforms: { "windows-x86_64": { url } } });
  const local = Buffer.from(feed(V, INSTALLER));
  assert.deepEqual(feedProblems(got(200, local), local, V, INSTALLER), []);
  assert.deepEqual(feedProblems(got(404, ""), local, V, INSTALLER), ["HTTP 404"]);
  assert.deepEqual(feedProblems(got(200, "<html>"), local, V, INSTALLER), ["not JSON"]);
  assert.deepEqual(feedProblems(got(200, feed("0.1.12", INSTALLER)), local, V, INSTALLER), ["names 0.1.12, not 0.1.13", "differs from the local repository's (run pages again, or wait for the deploy)"]);
  const old = "https://papotelabs.com/releases/targets/papote/0.1.13/x.exe";
  assert.deepEqual(feedProblems(got(200, feed(V, old)), Buffer.from(feed(V, old)), V, INSTALLER), [`its installer is ${old}, not ${INSTALLER}`]);
});

test("releaseProblems checks the tag, the state and each asset's size and digest", () =>
  inTemp((root) => {
    const { release } = releaseFolder(root);
    const want = release.assets.map((a) => ({ name: a.name, size: a.size, sha256: a.digest.slice(7) }));
    assert.deepEqual(releaseProblems(release, V, want), []);
    assert.deepEqual(releaseProblems({ ...release, tag_name: "v0.1.12", draft: true }, V, want), ["the latest release is v0.1.12, not v0.1.13", "it is a draft"]);
    const short = { ...release, assets: release.assets.slice(0, 2) };
    assert.match(releaseProblems(short, V, want)[0], /^assets .*, not /);
    const wrong = { ...release, assets: [{ ...release.assets[0], digest: "sha256:00" }, ...release.assets.slice(1)] };
    assert.deepEqual(releaseProblems(wrong, V, want), [`${EXE}: sha256:00, not ${release.assets[0].digest}`]);
  }));

test("verify reads the Pages feed, GitHub's latest release and the download, and says what is left", () =>
  inTemp(async (root) => {
    const { s, feed, exe, release } = releaseFolder(root);
    /** @type {string[]} */
    const asked = [];
    /** @type {string[]} */
    const lines = [];
    /** @type {import("./verify.mjs").Get} */
    const fetch = async (url, o = {}) => {
      asked.push(`${o.method ?? "GET"} ${url.replace(/\?t=\d+$/, "?t=…")}`);
      if (url.includes("/latest.json")) return got(200, feed);
      if (url.endsWith("/releases/latest")) return got(200, JSON.stringify(release));
      return got(200, "", { "content-length": String(exe.length) });
    };
    await verify(s, ["--version", V], { fetch, repo: "o/r", log: (l) => lines.push(l) });
    assert.deepEqual(asked, [
      `GET ${PAGES}/updater/stable/latest.json?t=…`,
      "GET https://api.github.com/repos/o/r/releases/latest",
      `HEAD ${INSTALLER}`,
    ]);
    assert.ok(lines.includes("ok   the feed's installer is the release's asset"), lines.join("\n"));
    assert.ok(lines.some((l) => l.includes("Left to check by hand")), lines.join("\n"));

    lines.length = 0;
    const moved = { ...release, assets: release.assets.map((a) => (a.name === EXE ? { ...a, browser_download_url: "https://example.test/x.exe" } : a)) };
    /** @type {import("./verify.mjs").Get} */
    const other = async (url, o) => (url.endsWith("/releases/latest") ? got(200, JSON.stringify(moved)) : fetch(url, o));
    await assert.rejects(verify(s, ["--version", V], { fetch: other, repo: "o/r", log: (l) => lines.push(l) }), ReleaseError);
    assert.ok(lines.includes(`BAD  the feed's installer is the release's asset: GitHub gives https://example.test/x.exe, the feed ${INSTALLER}`), lines.join("\n"));
  }));

const B = "0.2.0-beta.1";
const B_INSTALLER = `https://github.com/papotelabs/papote/releases/download/v${B}/${installerName(B)}`;

test("releaseProblems on beta wants a pre-release, and stable refuses one", () =>
  inTemp((root) => {
    const { release } = releaseFolder(root, "beta", B);
    const want = release.assets.map((a) => ({ name: a.name, size: a.size, sha256: a.digest.slice(7) }));
    assert.deepEqual(releaseProblems({ ...release, prerelease: true }, B, want, "beta"), []);
    assert.deepEqual(releaseProblems(release, B, want, "beta"), ["it is not a pre-release (a beta must never be GitHub's latest release)"]);
    assert.deepEqual(releaseProblems({ ...release, tag_name: "v0.1.12", prerelease: true }, B, want, "beta"), ["the release is v0.1.12, not v0.2.0-beta.1"]);
    assert.deepEqual(releaseProblems({ ...release, prerelease: true }, B, want), ["it is a pre-release"]);
  }));

test("verify takes the beta channel from a beta version, and refuses a channel that contradicts the version", () =>
  inTemp(async (root) => {
    const { s, feed, exe, release } = releaseFolder(root, "beta", B);
    /** @type {string[]} */
    const asked = [];
    /** @type {import("./verify.mjs").Get} */
    const fetch = async (url, o = {}) => {
      asked.push(`${o.method ?? "GET"} ${url.replace(/\?t=\d+$/, "?t=…")}`);
      if (url.includes("/latest.json")) return got(200, feed);
      if (url.startsWith("https://api.github.com/")) return got(200, JSON.stringify({ ...release, prerelease: true }));
      return got(200, "", { "content-length": String(exe.length) });
    };
    await verify(s, ["--version", B], { fetch, repo: "o/r", log: () => {} });
    assert.deepEqual(asked, [`GET ${PAGES}/updater/beta/latest.json?t=…`, `GET https://api.github.com/repos/o/r/releases/tags/v${B}`, `HEAD ${B_INSTALLER}`]);
    await assert.rejects(verify(s, ["--version", B, "--channel", "stable"], { fetch, repo: "o/r", log: () => {} }), /--channel stable contradicts version 0\.2\.0-beta\.1/);
    await assert.rejects(verify(s, ["--version", V, "--channel", "beta"], { fetch, repo: "o/r", log: () => {} }), /--channel beta contradicts version 0\.1\.13/);
    await assert.rejects(verify(s, ["--version", "0.2.0-rc.1"], { fetch, repo: "o/r", log: () => {} }), /is not x\.y\.z or x\.y\.z-beta\.N/);
  }));

test("verify --channel beta reads the beta feed and the release of the tag, and wants a pre-release", () =>
  inTemp(async (root) => {
    const { s, feed, exe, release } = releaseFolder(root, "beta", B);
    const pre = { ...release, prerelease: true };
    /** @type {string[]} */
    const asked = [];
    /** @type {string[]} */
    const lines = [];
    /** @param {unknown} body @returns {import("./verify.mjs").Get} */
    const serve = (body) => async (url, o = {}) => {
      asked.push(`${o.method ?? "GET"} ${url.replace(/\?t=\d+$/, "?t=…")}`);
      if (url.includes("/latest.json")) return got(200, feed);
      if (url.startsWith("https://api.github.com/")) return got(200, JSON.stringify(body));
      return got(200, "", { "content-length": String(exe.length) });
    };
    await verify(s, ["--version", B, "--channel", "beta"], { fetch: serve(pre), repo: "o/r", log: (l) => lines.push(l) });
    assert.deepEqual(asked, [
      `GET ${PAGES}/updater/beta/latest.json?t=…`,
      `GET https://api.github.com/repos/o/r/releases/tags/v${B}`,
      `HEAD ${B_INSTALLER}`,
    ]);
    assert.ok(lines.some((l) => l.includes("beta channel")), lines.join("\n"));
    assert.ok(lines.some((l) => l.includes("does not offer a beta")), lines.join("\n"));

    lines.length = 0;
    await assert.rejects(verify(s, ["--version", B, "--channel", "beta"], { fetch: serve(release), repo: "o/r", log: (l) => lines.push(l) }), ReleaseError);
    assert.ok(lines.some((l) => l.startsWith("BAD ") && l.includes("it is not a pre-release")), lines.join("\n"));
  }));

test("verify refuses a channel other than stable or beta", () =>
  inTemp(async (root) => {
    const { s } = releaseFolder(root);
    await assert.rejects(verify(s, ["--version", V, "--channel", "nightly"], { repo: "o/r", log: () => {} }), /--channel nightly: stable or beta/);
  }));
