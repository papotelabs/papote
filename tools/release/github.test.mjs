// Run with `node --test tools/release/github.test.mjs`. The `github` command against an
// in-memory GitHub (the HTTP layer is injected): never the real API, never a real release.

import assert from "node:assert/strict";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { installerName } from "../release-common/common.mjs";
import { assetState, checkGitHubToken, github, githubToken, publishedRelease, releaseAssets, repoFromRemote } from "./github.mjs";
import { settings } from "./paths.mjs";

const COMMIT = "77fdfdbf04a3f38e906958ac7fd216a4b9c7fcea";
const OTHER = "1111111111111111111111111111111111111111";
const TOKEN = ["github", "pat", "SECRET", "never", "shown"].join("_");
const REPO = "papotelabs/papote";
const hash = (/** @type {Buffer | string} */ b) => crypto.createHash("sha256").update(b).digest("hex");

/** @param {(dir: string) => unknown} use */
async function inTemp(use) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-github-"));
  try {
    return await use(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/**
 * A release folder holding published releases (`{ version: custom }`) and, for `built`, the
 * installer, its .sig and the build record.
 * @param {string} dir @param {Record<string, Record<string, unknown>>} published @param {string[]} built
 */
function releaseFolder(dir, published, built) {
  const s = settings([], { PAPOTE_RELEASE_DIR: dir });
  fs.mkdirSync(path.join(s.repoDir, "metadata"), { recursive: true });
  fs.writeFileSync(path.join(s.repoDir, "metadata", "1.root.json"), "{}");
  /** @type {Record<string, unknown>} */
  const targets = {};
  for (const [v, custom] of Object.entries(published)) {
    const signed = (/** @type {string} */ text) => ({ length: Buffer.byteLength(text), hashes: { sha256: hash(text) }, custom });
    targets[`papote/${v}/${installerName(v)}`] = built.includes(v) ? signed(`installer ${v}`) : { length: 1, custom };
    targets[`papote/${v}/${installerName(v)}.sig`] = built.includes(v) ? signed(`sig ${v}`) : { length: 1, custom };
  }
  targets["plugins/files/9.9.9/files-9.9.9.zip"] = { length: 1, custom: {} };
  fs.writeFileSync(path.join(s.repoDir, "metadata", "targets.json"), JSON.stringify({ signed: { targets } }));
  fs.mkdirSync(s.installersDir, { recursive: true });
  for (const v of built) {
    const exe = installerName(v);
    fs.writeFileSync(path.join(s.installersDir, exe), `installer ${v}`);
    fs.writeFileSync(path.join(s.installersDir, `${exe}.sig`), `sig ${v}`);
    const installer = { [exe]: hash(`installer ${v}`), [`${exe}.sig`]: hash(`sig ${v}`) };
    fs.writeFileSync(path.join(s.installersDir, `build-${v}.json`), JSON.stringify({ version: v, commit: COMMIT, installer, plugins: {} }));
  }
  return s;
}

/**
 * An in-memory GitHub: commits, tags, releases and assets, with every call recorded.
 * @param {{ commits?: string[], tags?: Record<string, string>, releases?: any[] }} [state]
 */
function fakeGitHub({ commits = [COMMIT], tags = {}, releases = [] } = {}) {
  /** @type {{ method: string, url: string, headers: Record<string, string>, body?: Buffer | string }[]} */
  const calls = [];
  let nextId = 100;
  /** @type {import("./github.mjs").Request} */
  const request = async (method, url, { headers, body }) => {
    calls.push({ method, url, headers, body });
    const u = new URL(url);
    const p = u.pathname.replace(`/repos/${REPO}`, "");
    const json = typeof body === "string" ? JSON.parse(body) : undefined;
    if (headers.authorization !== `Bearer ${TOKEN}`) return { status: 401, json: { message: "Bad credentials" } };
    let m;
    if (u.host === "uploads.github.com" && (m = p.match(/^\/releases\/(\d+)\/assets$/)) && method === "POST") {
      const r = releases.find((x) => x.id === Number(m[1]));
      const bytes = /** @type {Buffer} */ (body);
      const asset = { id: nextId++, name: u.searchParams.get("name"), size: bytes.length, state: "uploaded", digest: `sha256:${hash(bytes)}` };
      r.assets.push(asset);
      return { status: 201, json: asset };
    }
    if ((m = p.match(/^\/commits\/(\w+)$/))) return commits.includes(m[1]) ? { status: 200, json: { sha: m[1] } } : { status: 422, json: { message: "No commit found" } };
    if ((m = p.match(/^\/git\/ref\/tags\/(.+)$/))) {
      return tags[m[1]] ? { status: 200, json: { object: { type: "commit", sha: tags[m[1]] } } } : { status: 404, json: { message: "Not Found" } };
    }
    if (p === "/releases" && method === "GET") return { status: 200, json: releases.map(({ assets, ...r }) => r) };
    if (p === "/releases" && method === "POST") {
      const r = { id: nextId++, ...json, html_url: `https://github.com/${REPO}/releases/tag/${json.tag_name}`, assets: [] };
      releases.push(r);
      const { assets, ...out } = r;
      return { status: 201, json: out };
    }
    if ((m = p.match(/^\/releases\/(\d+)\/assets$/))) return { status: 200, json: releases.find((x) => x.id === Number(m[1])).assets };
    if ((m = p.match(/^\/releases\/(\d+)$/)) && method === "PATCH") {
      const r = releases.find((x) => x.id === Number(m[1]));
      Object.assign(r, json);
      if (json.draft === false) tags[r.tag_name] ??= r.target_commitish;
      const { assets, ...out } = r;
      return { status: 200, json: out };
    }
    if ((m = p.match(/^\/releases\/assets\/(\d+)$/)) && method === "DELETE") {
      for (const r of releases) r.assets = r.assets.filter((/** @type {any} */ a) => a.id !== Number(m[1]));
      return { status: 204, json: null };
    }
    return { status: 404, json: { message: "Not Found" } };
  };
  return { request, calls, releases, tags };
}

const ENV = { GITHUB_TOKEN: TOKEN };
/** Runs `github` quietly. @param {any} s @param {string[]} args @param {any} gh @param {NodeJS.ProcessEnv} [env] */
async function run(s, args, gh, env = ENV) {
  const log = console.log;
  console.log = () => {};
  try {
    await github(s, args, env, { request: gh.request, repo: REPO });
  } finally {
    console.log = log;
  }
}

test("the token comes from PAPOTE_GITHUB_TOKEN or GITHUB_TOKEN; a missing one names the variable and the scope", () => {
  assert.equal(githubToken({ GITHUB_TOKEN: " a " }), "a");
  assert.equal(githubToken({ GITHUB_TOKEN: "a", PAPOTE_GITHUB_TOKEN: "b" }), "b");
  assert.throws(() => githubToken({ GITHUB_TOKEN: "  " }), /set GITHUB_TOKEN \(or PAPOTE_GITHUB_TOKEN\).*Contents: read and write/);
});

test("github-token accepts a token that may write releases, making none, and refuses one that may not", async (t) => {
  t.mock.method(console, "log", () => {});
  /** @type {{ method: string, url: string, body: unknown }[]} */
  const calls = [];
  const answering = (/** @type {number} */ status) => ({
    repo: REPO,
    request: async (/** @type {string} */ method, /** @type {string} */ url, /** @type {{ body?: Buffer | string }} */ { body }) => {
      calls.push({ method, url, body });
      return { status, json: { message: "said" } };
    },
  });
  await checkGitHubToken([], ENV, answering(422));
  assert.deepEqual(calls, [{ method: "POST", url: `https://api.github.com/repos/${REPO}/releases`, body: "{}" }], "no tag_name: GitHub can make nothing of it");
  await assert.rejects(checkGitHubToken([], ENV, answering(401)), (/** @type {Error} */ e) => /expired or mistyped/.test(e.message) && !e.message.includes(TOKEN));
  await assert.rejects(checkGitHubToken([], ENV, answering(403)), /Contents: read and write/);
  await assert.rejects(checkGitHubToken([], {}, answering(422)), /no GitHub token/);
});

test("the repository comes from a GitHub remote", () => {
  assert.equal(repoFromRemote("https://github.com/papotelabs/papote\n"), REPO);
  assert.equal(repoFromRemote("https://github.com/papotelabs/papote.git"), REPO);
  assert.equal(repoFromRemote("git@github.com:papotelabs/papote.git"), REPO);
  assert.equal(repoFromRemote("ssh://git@github.com/papotelabs/papote"), REPO);
  assert.equal(repoFromRemote("https://gitlab.com/papotelabs/papote"), null);
});

test("the release is the newest published and not yanked, with the notes and channel publish signed", () =>
  inTemp((dir) => {
    const s = releaseFolder(dir, {
      "0.1.9": { channel: "stable", notes: "nine" },
      "0.1.10": { channel: "stable", notes: "ten" },
      "0.1.11": { channel: "stable", notes: "eleven", yanked: true },
    }, []);
    assert.deepEqual(publishedRelease(s.repoDir), { version: "0.1.10", channel: "stable", notes: "ten", newest: true });
    assert.deepEqual(publishedRelease(s.repoDir, "0.1.9"), { version: "0.1.9", channel: "stable", notes: "nine", newest: false });
    assert.throws(() => publishedRelease(s.repoDir, "0.1.11"), /yanked/);
    assert.throws(() => publishedRelease(s.repoDir, "0.2.0"), /0\.2\.0 is not published.*run publish first/);
  }));

test("a stable release is the newest stable whatever betas stand above it; a beta is never the newest", () =>
  inTemp((dir) => {
    const s = releaseFolder(dir, {
      "0.1.18": { channel: "stable", notes: "old" },
      "0.2.0-beta.1": { channel: "beta", notes: "b1" },
      "0.2.0-beta.10": { channel: "beta", notes: "b10" },
      "0.1.19": { channel: "stable", notes: "patch" },
    }, []);
    assert.equal(publishedRelease(s.repoDir, "0.1.19").newest, true, "a 0.1.19 patch after betas is the latest");
    assert.equal(publishedRelease(s.repoDir, "0.1.18").newest, false);
    assert.deepEqual(publishedRelease(s.repoDir), { version: "0.2.0-beta.10", channel: "beta", notes: "b10", newest: false });
    assert.equal(publishedRelease(s.repoDir, "0.2.0-beta.1").channel, "beta");
  }));

test("the assets are checked against the build record, and SHA256SUMS lists them", () =>
  inTemp((dir) => {
    const s = releaseFolder(dir, { "0.1.11": {} }, ["0.1.11"]);
    const { commit, assets } = releaseAssets(s.installersDir, "0.1.11");
    assert.equal(commit, COMMIT);
    assert.deepEqual(assets.map((a) => a.name), ["Papote_0.1.11_x64-setup.exe", "Papote_0.1.11_x64-setup.exe.sig", "SHA256SUMS"]);
    assert.equal(String(assets[2].bytes), `${hash("installer 0.1.11")}  Papote_0.1.11_x64-setup.exe\n${hash("sig 0.1.11")}  Papote_0.1.11_x64-setup.exe.sig\n`);
    assert.throws(() => releaseAssets(s.installersDir, "0.1.2"), /build-0\.1\.2\.json is missing/);
    fs.writeFileSync(path.join(s.installersDir, "Papote_0.1.11_x64-setup.exe"), "tampered");
    assert.throws(() => releaseAssets(s.installersDir, "0.1.11"), /is not the file built/);
    fs.writeFileSync(path.join(s.installersDir, "Papote_0.1.11_x64-setup.exe"), "installer 0.1.11");
    fs.rmSync(path.join(s.installersDir, "Papote_0.1.11_x64-setup.exe.sig"));
    assert.throws(() => releaseAssets(s.installersDir, "0.1.11"), /\.sig is missing: run build first/);
  }));

test("an asset on GitHub is the same, differs, or is an unfinished upload", () => {
  const local = { size: 3, sha256: "ab" };
  assert.equal(assetState({ size: 3, state: "uploaded" }, local), "same");
  assert.equal(assetState({ size: 3, state: "uploaded", digest: "sha256:ab" }, local), "same");
  assert.equal(assetState({ size: 3, state: "uploaded", digest: "sha256:cd" }, local), "differs");
  assert.equal(assetState({ size: 4, state: "uploaded" }, local), "differs");
  assert.equal(assetState({ size: 0, state: "starter" }, local), "unfinished");
});

test("github makes the release on the commit built, uploads the three assets and publishes it", () =>
  inTemp(async (dir) => {
    const s = releaseFolder(dir, { "0.1.11": { channel: "stable", notes: "### Added\n\n- Images." } }, ["0.1.11"]);
    const gh = fakeGitHub();
    await run(s, [], gh);
    const [r] = gh.releases;
    assert.equal(r.tag_name, "v0.1.11");
    assert.equal(r.target_commitish, COMMIT);
    assert.equal(r.name, "Papote 0.1.11");
    assert.equal(r.body, "### Added\n\n- Images.");
    assert.equal(r.prerelease, false);
    assert.equal(r.draft, false, "published once its assets are up");
    assert.equal(r.make_latest, "true");
    assert.deepEqual(r.assets.map((/** @type {any} */ a) => a.name), ["Papote_0.1.11_x64-setup.exe", "Papote_0.1.11_x64-setup.exe.sig", "SHA256SUMS"]);
    assert.equal(gh.tags["v0.1.11"], COMMIT);
    const post = gh.calls.find((c) => c.method === "POST" && c.url.endsWith("/releases"));
    assert.equal(JSON.parse(String(post?.body)).draft, true, "made as a draft first");
    for (const c of gh.calls) assert.ok(!c.url.includes(TOKEN), "the token is never in an address");

    // Again: the release is reused and every asset skipped.
    const before = gh.calls.length;
    await run(s, [], gh);
    const again = gh.calls.slice(before);
    assert.equal(gh.releases.length, 1);
    assert.ok(!again.some((c) => c.method !== "GET"), "nothing is written the second time");
  }));

test("a beta release is a pre-release, an older one is not made latest, and --draft stays a draft", () =>
  inTemp(async (dir) => {
    const v = "0.2.0-beta.1";
    const s = releaseFolder(dir, { [v]: { channel: "beta", notes: "ten" }, "0.1.11": { channel: "stable" } }, [v, "0.1.11"]);
    const gh = fakeGitHub();
    await run(s, ["--version", v, "--draft"], gh);
    const [r] = gh.releases;
    assert.equal(r.tag_name, `v${v}`);
    assert.equal(r.name, `Papote ${v}`);
    assert.equal(r.prerelease, true);
    assert.equal(r.make_latest, "false");
    assert.equal(r.draft, true);
    assert.equal(gh.tags[`v${v}`], undefined, "a draft makes no tag");
    await run(s, ["--version", v], gh);
    assert.equal(r.draft, false);
    assert.equal(gh.releases[0].body, "ten");
    assert.deepEqual(r.assets.map((/** @type {any} */ a) => a.name), [installerName(v), `${installerName(v)}.sig`, "SHA256SUMS"]);
  }));

test("a stable patch published after a beta is made the latest release", () =>
  inTemp(async (dir) => {
    const s = releaseFolder(dir, { "0.1.18": { channel: "stable" }, "0.2.0-beta.1": { channel: "beta" }, "0.1.19": { channel: "stable" } }, ["0.1.19"]);
    const gh = fakeGitHub();
    await run(s, ["--version", "0.1.19"], gh);
    assert.equal(gh.releases[0].make_latest, "true");
    assert.equal(gh.releases[0].prerelease, false);
  }));

test("a stable patch with a newer beta published: --version picks it on --channel stable; without it the beta is taken and refused", () =>
  inTemp(async (dir) => {
    const s = releaseFolder(dir, { "0.1.18": { channel: "stable" }, "0.1.19": { channel: "stable" }, "0.2.0-beta.1": { channel: "beta" } }, ["0.1.19"]);
    const gh = fakeGitHub();
    await run(s, ["--version", "0.1.19", "--channel", "stable"], gh);
    assert.equal(gh.releases.length, 1);
    assert.equal(gh.releases[0].tag_name, "v0.1.19");
    assert.equal(gh.releases[0].prerelease, false);
    assert.equal(gh.tags["v0.1.19"], COMMIT);
    await assert.rejects(run(s, ["--channel", "stable"], fakeGitHub()), /--channel stable contradicts version 0\.2\.0-beta\.1/);
  }));

test("--channel must agree with the version, and defaults from it", () =>
  inTemp(async (dir) => {
    const v = "0.2.0-beta.1";
    const s = releaseFolder(dir, { [v]: { channel: "beta" }, "0.1.11": { channel: "stable" } }, [v, "0.1.11"]);
    await assert.rejects(run(s, ["--version", v, "--channel", "stable"], fakeGitHub()), /--channel stable contradicts version 0\.2\.0-beta\.1/);
    await assert.rejects(run(s, ["--version", "0.1.11", "--channel", "beta"], fakeGitHub()), /--channel beta contradicts version 0\.1\.11/);
    await assert.rejects(run(s, ["--version", "0.2.0-rc.1"], fakeGitHub()), /is not x\.y\.z or x\.y\.z-beta\.N/);
    const gh = fakeGitHub();
    await run(s, ["--version", v, "--channel", "beta"], gh);
    assert.equal(gh.releases[0].prerelease, true);
  }));

test("a differing asset is refused, never replaced; an unfinished one is sent again", () =>
  inTemp(async (dir) => {
    const s = releaseFolder(dir, { "0.1.11": { channel: "stable" } }, ["0.1.11"]);
    const release = { id: 7, tag_name: "v0.1.11", target_commitish: COMMIT, name: "Papote 0.1.11", body: "Papote 0.1.11.", draft: false, prerelease: false, html_url: "x" };
    const exe = installerName("0.1.11");
    const gh = fakeGitHub({ tags: { "v0.1.11": COMMIT }, releases: [{ ...release, assets: [{ id: 1, name: exe, size: 999, state: "uploaded" }] }] });
    await assert.rejects(run(s, [], gh), (err) => {
      const m = String(err instanceof Error ? err.message : err);
      assert.ok(m.includes(`${exe} on GitHub (999 bytes) differs `));
      assert.ok(m.includes("not replaced"));
      return true;
    });
    assert.ok(!gh.calls.some((c) => c.method === "DELETE" || new URL(c.url).host === "uploads.github.com"));

    const gh2 = fakeGitHub({ tags: { "v0.1.11": COMMIT }, releases: [{ ...release, assets: [{ id: 1, name: exe, size: 0, state: "starter" }] }] });
    await run(s, [], gh2);
    assert.ok(gh2.calls.some((c) => c.method === "DELETE" && c.url.endsWith("/releases/assets/1")));
    assert.deepEqual(gh2.releases[0].assets.map((/** @type {any} */ a) => a.name).sort(), [exe, `${exe}.sig`, "SHA256SUMS"]);
  }));

test("github refuses a commit not on GitHub, a tag elsewhere, a missing build and a missing token", () =>
  inTemp(async (dir) => {
    const s = releaseFolder(dir, { "0.1.2": {}, "0.1.11": {} }, ["0.1.11"]);
    await assert.rejects(run(s, [], fakeGitHub({ commits: [] })), new RegExp(`commit ${COMMIT} .* is not on GitHub ${REPO}: push it first`));
    await assert.rejects(run(s, [], fakeGitHub({ tags: { "v0.1.11": OTHER } })), /tag v0\.1\.11 on GitHub points at 1111.*not moved/);
    const draft = { id: 7, tag_name: "v0.1.11", target_commitish: "main", draft: true, assets: [] };
    await assert.rejects(run(s, [], fakeGitHub({ releases: [draft] })), /draft release of v0\.1\.11 on GitHub targets main/);
    await assert.rejects(run(s, ["--version", "0.1.2"], fakeGitHub()), /build-0\.1\.2\.json is missing/);
    await assert.rejects(run(s, [], fakeGitHub(), {}), /set GITHUB_TOKEN/);
    await assert.rejects(run(s, ["--channel", "nightly"], fakeGitHub()), /stable or beta/);
  }));

test("a refused token gives GitHub's message and a hint, never the token or a header", () =>
  inTemp(async (dir) => {
    const s = releaseFolder(dir, { "0.1.11": {} }, ["0.1.11"]);
    const gh = fakeGitHub();
    await assert.rejects(run(s, [], gh, { GITHUB_TOKEN: "wrong-token" }), (/** @type {Error} */ e) => {
      assert.match(e.message, /HTTP 401: Bad credentials \(the token was refused/);
      assert.ok(!e.message.includes("wrong-token") && !/authorization|bearer/i.test(e.message));
      return true;
    });
  }));
