// `github`: shows a published release on the repository's GitHub Releases page, as a download
// page and a changelog, and hosts the installers the update feed names. The app reads the TUF
// repository on GitHub Pages (pages.mjs); nothing here touches it.
//
// 1. The version (default: the newest published, not yanked) must be in the local repository's
//    targets.json: its notes and channel are the ones `publish` signed.
// 2. Its build record (installers/build-<v>.json) gives the commit built; that commit must be on
//    GitHub. The tag `v<version>` is put on it, never on HEAD; an existing tag elsewhere is refused.
// 3. The release for the tag is made as a draft, or the existing one reused (drafts included).
// 4. The installer, its .sig and a SHA256SUMS file are uploaded. An asset already there with the
//    same size (and digest, when GitHub gives one) is skipped; a differing one is refused, never
//    replaced. An upload GitHub left unfinished (state other than "uploaded") is removed and sent again.
// 5. The draft is published, unless --draft.
//
// The token comes from PAPOTE_GITHUB_TOKEN or GITHUB_TOKEN. It is only ever put in the
// Authorization header: never printed, logged or written, and no error message holds a header.

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { channelFor, checkout, fail, installerName, isBeta, isVersion, option, VERSION_FORMS } from "../release-common/common.mjs";
import { programPath } from "../release-common/which.mjs";
import { checkAgainstTargets } from "./integrity.mjs";
import { readSigned, sha256 } from "./metadata.mjs";
import { requireRepository } from "./paths.mjs";
import { compareVersions } from "./status.mjs";

const API = "https://api.github.com";
const UPLOADS = "https://uploads.github.com";

/** The variables the token is read from, the first set winning. */
export const TOKEN_VARIABLES = ["PAPOTE_GITHUB_TOKEN", "GITHUB_TOKEN"];

/** @param {NodeJS.ProcessEnv} env */
export function githubToken(env) {
  for (const name of TOKEN_VARIABLES) {
    const value = env[name]?.trim();
    if (value) return value;
  }
  return fail(
    "no GitHub token: set GITHUB_TOKEN (or PAPOTE_GITHUB_TOKEN) to a fine-grained personal access token " +
      "for papotelabs/papote with Contents: read and write (https://github.com/settings/personal-access-tokens)",
  );
}

/** `owner/name` of a GitHub remote URL (https, ssh or scp-like), or null. @param {string} url */
export function repoFromRemote(url) {
  const m = url.trim().match(/^(?:https:\/\/(?:[^@/]+@)?github\.com\/|ssh:\/\/git@github\.com\/|git@github\.com:)([^/]+)\/([^/]+?)(?:\.git)?\/?$/);
  return m ? checkRepo(`${m[1]}/${m[2]}`) : null;
}

/** Refuses an `owner/name` that is not one. @param {string} repo */
function checkRepo(repo) {
  if (!/^[A-Za-z0-9-]+\/[A-Za-z0-9._-]+$/.test(repo) || repo.endsWith("/.") || repo.endsWith("/..")) fail(`${repo} is not owner/name`);
  return repo;
}

/** `--repo`, or the checkout's `origin` on GitHub. @param {string[]} args */
export function repository(args) {
  const given = option(args, "repo");
  if (given) return checkRepo(given);
  const r = spawnSync(programPath("git"), ["remote", "get-url", "origin"], { cwd: checkout, encoding: "utf8" });
  if (r.error || r.status !== 0) fail("could not read `git remote get-url origin`: pass --repo owner/name");
  return repoFromRemote(r.stdout) ?? fail(`origin (${r.stdout.trim()}) is not on github.com: pass --repo owner/name`);
}

/**
 * The published release of `version` (default: the newest not yanked) in the local repository:
 * its notes and channel, as `publish` signed them, and whether it is the newest.
 * @param {string} repoDir @param {string} [version]
 */
export function publishedRelease(repoDir, version) {
  /** @type {Record<string, { custom?: Record<string, unknown> }>} */
  const targets = readSigned(repoDir, "targets.json")?.targets ?? {};
  /** @type {Map<string, Record<string, unknown>>} */
  const releases = new Map();
  for (const [name, t] of Object.entries(targets)) {
    const [top, v, file] = name.split("/");
    if (top === "papote" && v && file === installerName(v)) releases.set(v, t.custom ?? {});
  }
  const live = [...releases].filter(([, c]) => c.yanked !== true).map(([v]) => v).sort(compareVersions);
  // GitHub's "latest" is a stable release: the newest stable one, whatever betas stand above it.
  const newestStable = live.filter((x) => !isBeta(x)).at(-1);
  const v = version ?? live.at(-1) ?? fail("no Papote release is published in the local repository: run publish first");
  const custom = releases.get(v) ?? fail(`Papote ${v} is not published in the local repository: run publish first (the notes come from there)`);
  if (custom.yanked === true) fail(`Papote ${v} is yanked: it is not shown on GitHub`);
  const channel = custom.channel === "beta" ? "beta" : "stable";
  const notes = typeof custom.notes === "string" && custom.notes.trim() !== "" ? custom.notes : `Papote ${v}.`;
  return { version: v, channel, notes, newest: v === newestStable };
}

/**
 * The build record of `version` and the files to attach, each checked against it.
 * @param {string} installersDir @param {string} version
 * @returns {{ commit: string, assets: { name: string, file?: string, bytes?: Buffer, size: number, sha256: string }[] }}
 */
export function releaseAssets(installersDir, version) {
  const recordFile = path.join(installersDir, `build-${version}.json`);
  if (!fs.existsSync(recordFile)) fail(`${recordFile} is missing: the commit built is unknown (it is written by build)`);
  /** @type {{ commit?: unknown, installer?: Record<string, unknown> }} */
  const record = JSON.parse(fs.readFileSync(recordFile, "utf8"));
  const commit = typeof record.commit === "string" && /^[0-9a-f]{40}$/.test(record.commit) ? record.commit : fail(`${recordFile} names no commit`);
  const exe = installerName(version);
  const assets = [];
  for (const name of [exe, `${exe}.sig`]) {
    const file = path.join(installersDir, name);
    const want = record.installer?.[name];
    if (typeof want !== "string") fail(`${recordFile} has no sha256 for ${name}`);
    if (!fs.existsSync(file)) fail(`${file} is missing: run build first`);
    const got = sha256(fs.readFileSync(file));
    if (got !== want) fail(`${file} is not the file built (its sha256 differs from ${recordFile})`);
    assets.push({ name, file, size: fs.statSync(file).size, sha256: got });
  }
  const bytes = Buffer.from(assets.map((a) => `${a.sha256}  ${a.name}\n`).join(""));
  assets.push({ name: "SHA256SUMS", bytes, size: bytes.length, sha256: sha256(bytes) });
  return { commit, assets };
}

/**
 * @typedef {{ status: number, json: any }} Response
 * @typedef {(method: string, url: string, init: { headers: Record<string, string>, body?: Buffer | string }) => Promise<Response>} Request
 */

/** The real HTTP layer: fetch, the body read as JSON when it is. @type {Request} */
export async function fetchRequest(method, url, { headers, body }) {
  let res;
  try {
    res = await fetch(url, { method, headers, body, signal: AbortSignal.timeout(body && body.length > 1e6 ? 60 * 60 * 1000 : 60 * 1000) });
  } catch (e) {
    const why = e instanceof Error ? (e.cause instanceof Error ? e.cause.message : e.message) : String(e);
    return fail(`could not reach ${new URL(url).host} (${why})`);
  }
  const text = await res.text();
  let json = null;
  try {
    json = text ? JSON.parse(text) : null;
  } catch {
    json = null;
  }
  return { status: res.status, json };
}

/**
 * GitHub's REST API for `repo`, the token only in the Authorization header.
 * @param {string} token @param {string} repo @param {Request} request
 */
export function githubApi(token, repo, request) {
  const headers = {
    accept: "application/vnd.github+json",
    "x-github-api-version": "2022-11-28",
    "user-agent": "papote-release",
    authorization: `Bearer ${token}`,
  };
  /**
   * @param {string} method @param {string} url
   * @param {{ json?: unknown, bytes?: Buffer, ok?: number[] }} [o] `ok`: the statuses returned rather than refused.
   */
  async function call(method, url, { json, bytes, ok = [200, 201, 204] } = {}) {
    /** @type {Record<string, string>} */
    const h = { ...headers };
    let body;
    if (json !== undefined) {
      h["content-type"] = "application/json";
      body = JSON.stringify(json);
    } else if (bytes !== undefined) {
      h["content-type"] = "application/octet-stream";
      body = bytes;
    }
    const res = await request(method, url, { headers: h, body });
    if (!ok.includes(res.status)) refuse(method, url, res, repo);
    return res;
  }
  const r = `${API}/repos/${repo}`;
  return {
    /** @param {string} p */ get: (p, ok = [200]) => call("GET", `${r}${p}`, { ok }),
    /** @param {string} p @param {unknown} json */ post: (p, json) => call("POST", `${r}${p}`, { json, ok: [201] }),
    /** @param {string} p @param {unknown} json */ patch: (p, json) => call("PATCH", `${r}${p}`, { json, ok: [200] }),
    /** Asks for a release with no tag: GitHub checks the token's rights, then refuses it (422). Makes nothing. */
    tryWrite: () => call("POST", `${r}/releases`, { json: {}, ok: [422] }),
    /** @param {string} p */ remove: (p) => call("DELETE", `${r}${p}`, { ok: [204, 404] }),
    /** @param {number} id @param {string} name @param {Buffer} bytes */
    upload: (id, name, bytes) => call("POST", `${UPLOADS}/repos/${repo}/releases/${id}/assets?name=${encodeURIComponent(name)}`, { bytes, ok: [201] }),
  };
}

/** Refuses a GitHub answer: the method, the address (no header) and GitHub's message. @param {string} method @param {string} url @param {Response} res @param {string} repo @returns {never} */
function refuse(method, url, res, repo) {
  const said = typeof res.json?.message === "string" ? `: ${res.json.message.slice(0, 200)}` : "";
  const hint =
    res.status === 401
      ? " (the token was refused: is it expired or mistyped?)"
      : res.status === 403 || res.status === 404
        ? ` (does the token have Contents: read and write on ${repo}?)`
        : "";
  return fail(`GitHub ${method} ${url.replace(/\?.*$/, "")}: HTTP ${res.status}${said}${hint}`);
}

/** The commit a tag points at, following an annotated tag. @param {ReturnType<typeof githubApi>} gh @param {string} tag */
async function tagCommit(gh, tag) {
  const ref = await gh.get(`/git/ref/tags/${tag}`, [200, 404]);
  if (ref.status === 404) return null;
  let object = ref.json.object;
  for (let i = 0; object?.type === "tag" && i < 5; i++) object = (await gh.get(`/git/tags/${object.sha}`)).json.object;
  return object?.type === "commit" ? String(object.sha) : fail(`the tag ${tag} on GitHub does not point at a commit`);
}

/** The release of `tag`, drafts included (`releases/tags/` does not see drafts). @param {ReturnType<typeof githubApi>} gh @param {string} tag */
async function findRelease(gh, tag) {
  for (let page = 1; page <= 20; page++) {
    const list = (await gh.get(`/releases?per_page=100&page=${page}`)).json;
    if (!Array.isArray(list)) fail("GitHub's list of releases is not a list");
    const found = list.find((r) => r.tag_name === tag);
    if (found) return found;
    if (list.length < 100) return null;
  }
  return null;
}

/** Every asset of release `id`. @param {ReturnType<typeof githubApi>} gh @param {number} id */
async function listAssets(gh, id) {
  const out = [];
  for (let page = 1; page <= 10; page++) {
    const list = (await gh.get(`/releases/${id}/assets?per_page=100&page=${page}`)).json;
    if (!Array.isArray(list)) fail("GitHub's list of assets is not a list");
    out.push(...list);
    if (list.length < 100) break;
  }
  return out;
}

/**
 * Whether an asset already on GitHub is the local one: "same", "differs" or "unfinished".
 * @param {{ size?: number, state?: string, digest?: string | null }} remote @param {{ size: number, sha256: string }} local
 */
export function assetState(remote, local) {
  if (remote.state !== undefined && remote.state !== "uploaded") return "unfinished";
  if (remote.size !== local.size) return "differs";
  if (typeof remote.digest === "string" && remote.digest !== `sha256:${local.sha256}`) return "differs";
  return "same";
}

/**
 * Makes or completes the GitHub release of `version`.
 * @param {{
 *   gh: ReturnType<typeof githubApi>, repo: string, version: string, channel: "stable" | "beta",
 *   notes: string, newest: boolean, commit: string, draft: boolean,
 *   assets: { name: string, file?: string, bytes?: Buffer, size: number, sha256: string }[],
 *   log?: (line: string) => void,
 * }} o
 */
export async function publishOnGitHub({ gh, repo, version, channel, notes, newest, commit, draft, assets, log = console.log }) {
  const tag = `v${version}`;
  const name = `Papote ${version}`;
  const prerelease = channel === "beta";
  const makeLatest = !prerelease && newest ? "true" : "false";

  const c = await gh.get(`/commits/${commit}`, [200, 404, 422]);
  if (c.status !== 200 || c.json?.sha !== commit) fail(`commit ${commit} (build-${version}.json) is not on GitHub ${repo}: push it first`);
  const tagged = await tagCommit(gh, tag);
  if (tagged !== null && tagged !== commit) fail(`the tag ${tag} on GitHub points at ${tagged}, not at the commit built (${commit}): not moved`);

  let release = await findRelease(gh, tag);
  if (release === null) {
    // Made as a draft, so the release is not public before its assets are uploaded.
    release = (await gh.post("/releases", { tag_name: tag, target_commitish: commit, name, body: notes, draft: true, prerelease, make_latest: makeLatest })).json;
    log(`Made the draft release ${name} (${tag} on ${commit.slice(0, 12)}${prerelease ? ", pre-release" : ""}).`);
  } else {
    if (tagged === null && release.target_commitish !== commit) {
      fail(`the draft release of ${tag} on GitHub targets ${release.target_commitish}, not the commit built (${commit}): delete it or point it at that commit`);
    }
    log(`The release of ${tag} exists${release.draft ? " (a draft)" : ""}: reused.`);
    if (release.name !== name || release.body !== notes || release.prerelease !== prerelease) {
      log(`warning: its name, notes or pre-release flag differ from the published ${version}: left as they are (edit them on GitHub)`);
    }
  }

  const existing = await listAssets(gh, release.id);
  for (const a of assets) {
    const there = existing.find((e) => e.name === a.name);
    if (there) {
      const state = assetState(there, a);
      if (state === "same") {
        log(`${a.name}: already uploaded, skipped.`);
        continue;
      }
      if (state === "differs") {
        fail(`${a.name} on GitHub (${there.size} bytes) differs from the local one (${a.size} bytes): not replaced. If the local one is right, delete it on the release page and run github again`);
      }
      log(`${a.name}: an unfinished upload is on GitHub; removing it to send it again.`);
      await gh.remove(`/releases/assets/${there.id}`);
    }
    log(`${a.name}: uploading ${a.size} bytes …`);
    const sent = (await gh.upload(release.id, a.name, a.bytes ?? fs.readFileSync(/** @type {string} */ (a.file)))).json;
    if (sent?.size !== a.size) fail(`${a.name}: GitHub holds ${sent?.size} bytes after the upload, not ${a.size}: run github again`);
  }

  if (release.draft && !draft) {
    release = (await gh.patch(`/releases/${release.id}`, { draft: false, make_latest: makeLatest })).json;
    log(`Published ${name}.`);
  } else if (!release.draft && draft) {
    log("--draft: the release is already public, so it stays public.");
  }
  log(`${release.draft ? "Draft ready" : "On GitHub"}: ${release.html_url}`);
  return release;
}

/**
 * The `github-token` command: fails unless the token may write releases, so that release.sh can
 * check it before the build rather than after.
 * @param {string[]} args @param {NodeJS.ProcessEnv} env
 * @param {{ request?: Request, repo?: string }} [deps] As for `github`.
 */
export async function checkGitHubToken(args, env, { request = fetchRequest, repo } = {}) {
  const target = repo ?? repository(args);
  await githubApi(githubToken(env), target, request).tryWrite();
  console.log(`The GitHub token may write releases on ${target}.`);
}

/**
 * The `github` command.
 * @param {import("./paths.mjs").Settings} s @param {string[]} args @param {NodeJS.ProcessEnv} env
 * @param {{ request?: Request, repo?: string }} [deps] The HTTP layer, and the repository instead of `origin` (tests).
 */
export async function github(s, args, env, { request = fetchRequest, repo } = {}) {
  requireRepository(s);
  const given = option(args, "version");
  if (given !== undefined && !isVersion(given)) fail(`--version ${given} is not ${VERSION_FORMS}`);
  const published = publishedRelease(s.repoDir, given);
  const channel = channelFor(published.version, option(args, "channel"));
  if (channel !== published.channel) console.warn(`warning: ${published.version} is published on ${published.channel}; GitHub will show it as ${channel}`);
  const { commit, assets } = releaseAssets(s.installersDir, published.version);
  checkAgainstTargets(s.repoDir, published.version, assets);
  const target = repo ?? repository(args);
  const gh = githubApi(githubToken(env), target, request);
  console.log(`Papote ${published.version} (${channel}) → github.com/${target}, tag v${published.version} on ${commit.slice(0, 12)}`);
  await publishOnGitHub({ gh, repo: target, ...published, channel, commit, draft: args.includes("--draft"), assets });
}
