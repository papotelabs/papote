// `verify`: after a release, reads back what went public and checks it against the local files.
//
// `--channel stable|beta` (default stable) picks the feed and the release it reads.
// 1. The Pages feed (`<PAGES_URL>/updater/<channel>/latest.json`) is the local repository's, names
//    the version, and its installer address is the GitHub release's asset
//    (`<INSTALLER_BASE>v<version>/<installer>`, the one GitHub's release gives).
// 2. GitHub's release (stable: `/releases/latest`; beta: `/releases/tags/v<version>`, which must be
//    a pre-release; read without a token) is `v<version>`, public,
//    with exactly the installer, its .sig and SHA256SUMS, each of the size and sha256 of the build
//    record (installers/build-<v>.json).
// 3. The installer's download address on GitHub answers 200 with the full size.
//
// It changes nothing anywhere. The one check it cannot make is the update itself: install the
// previous version, then Settings › General › Check now.

import fs from "node:fs";
import https from "node:https";
import path from "node:path";
import { fail, installerName, isVersion, option, workspaceVersion } from "../release-common/common.mjs";
import { releaseAssets, repository } from "./github.mjs";
import { sha256 } from "./metadata.mjs";
import { INSTALLER_BASE, PAGES_URL } from "./paths.mjs";

/**
 * @typedef {{ status: number, headers: Record<string, string | undefined>, body: Buffer }} Got
 * @typedef {(url: string, o?: { method?: string, json?: boolean }) => Promise<Got>} Get
 */

/** GET or HEAD `url`, following redirects. @type {Get} */
export const get = (url, o = {}) => request(url, o, 5);

/** @param {string} url @param {{ method?: string, json?: boolean }} o @param {number} hops @returns {Promise<Got>} */
function request(url, { method = "GET", json = false }, hops) {
  return new Promise((resolve, reject) => {
    const u = new URL(url);
    const headers = { "user-agent": "papote-release", "cache-control": "no-cache", ...(json ? { accept: "application/vnd.github+json" } : {}) };
    const req = https.request(u, { method, headers, timeout: 30000 }, (res) => {
      const status = res.statusCode ?? 0;
      if (status >= 300 && status < 400 && res.headers.location && hops > 0) {
        res.resume();
        resolve(request(new URL(res.headers.location, u).href, { method, json }, hops - 1));
        return;
      }
      /** @type {Buffer[]} */
      const chunks = [];
      res.on("data", (c) => chunks.push(c));
      res.on("end", () => {
        /** @type {Record<string, string | undefined>} */
        const h = {};
        for (const [k, v] of Object.entries(res.headers)) h[k] = Array.isArray(v) ? v.join(", ") : v;
        resolve({ status, headers: h, body: Buffer.concat(chunks) });
      });
      res.on("error", reject);
    });
    req.on("timeout", () => req.destroy(new Error("timed out")));
    req.on("error", reject);
    req.end();
  });
}

/**
 * What is wrong with a feed as served (empty when nothing): its version, its bytes, and the
 * Windows installer's address, which must be `installer`.
 * @param {Got} got @param {Buffer} local The local repository's feed. @param {string} version @param {string} installer
 */
export function feedProblems(got, local, version, installer) {
  if (got.status !== 200) return [`HTTP ${got.status}`];
  const problems = [];
  /** @type {{ version?: unknown, platforms?: Record<string, { url?: unknown }> }} */
  let doc = {};
  try {
    doc = JSON.parse(got.body.toString("utf8"));
  } catch {
    return ["not JSON"];
  }
  if (doc.version !== version) problems.push(`names ${String(doc.version)}, not ${version}`);
  const url = doc.platforms?.["windows-x86_64"]?.url;
  if (url !== installer) problems.push(`its installer is ${String(url)}, not ${installer}`);
  if (sha256(got.body) !== sha256(local)) problems.push("differs from the local repository's (run pages again, or wait for the deploy)");
  return problems;
}

/**
 * What is wrong with GitHub's release (empty when nothing): the latest one for stable, the one
 * of the tag for beta, which must be a pre-release.
 * @param {any} release `/releases/latest`'s or `/releases/tags/v<version>`'s JSON. @param {string} version
 * @param {{ name: string, size: number, sha256: string }[]} assets The build record's.
 * @param {"stable" | "beta"} [channel]
 */
export function releaseProblems(release, version, assets, channel = "stable") {
  if (!release || typeof release !== "object") return ["no release"];
  const problems = [];
  if (release.tag_name !== `v${version}`) problems.push(`the ${channel === "beta" ? "release" : "latest release"} is ${String(release.tag_name)}, not v${version}`);
  if (release.draft) problems.push("it is a draft");
  if (channel === "beta" && !release.prerelease) problems.push("it is not a pre-release (a beta must never be GitHub's latest release)");
  if (channel === "stable" && release.prerelease) problems.push("it is a pre-release");
  /** @type {{ name: string, size: number, digest?: string | null, state?: string }[]} */
  const got = Array.isArray(release.assets) ? release.assets : [];
  const names = got.map((a) => a.name).sort();
  const want = assets.map((a) => a.name).sort();
  if (names.join("|") !== want.join("|")) problems.push(`assets ${names.join(", ") || "none"}, not ${want.join(", ")}`);
  for (const a of assets) {
    const r = got.find((g) => g.name === a.name);
    if (!r) continue;
    if (r.state !== undefined && r.state !== "uploaded") problems.push(`${a.name} is ${r.state}`);
    if (r.size !== a.size) problems.push(`${a.name} is ${r.size} bytes, not ${a.size}`);
    if (typeof r.digest !== "string") problems.push(`${a.name}: GitHub gives no digest (compare by hand)`);
    else if (r.digest !== `sha256:${a.sha256}`) problems.push(`${a.name}: ${r.digest}, not sha256:${a.sha256}`);
  }
  return problems;
}

/**
 * The `verify` command.
 * @param {import("./paths.mjs").Settings} s @param {string[]} args
 * @param {{ fetch?: Get, repo?: string, base?: string, log?: (line: string) => void }} [deps]
 */
export async function verify(s, args, { fetch = get, repo, base = PAGES_URL, log = console.log } = {}) {
  const version = option(args, "version") ?? workspaceVersion();
  if (!isVersion(version)) fail(`--version ${version} is not x.y.z`);
  const channel = option(args, "channel") ?? "stable";
  if (channel !== "stable" && channel !== "beta") fail(`--channel ${channel}: stable or beta`);
  const target = repo ?? repository(args);
  let bad = 0;
  /** @param {string} what @param {string[]} problems */
  const report = (what, problems) => {
    log(`${problems.length === 0 ? "ok  " : "BAD "} ${what}${problems.length ? `: ${problems.join("; ")}` : ""}`);
    if (problems.length) bad++;
  };
  /** @param {unknown} e */
  const why = (e) => [`unreachable (${e instanceof Error ? e.message : String(e)})`];

  const exe = installerName(version);
  const installer = `${INSTALLER_BASE}v${version}/${exe}`;
  const local = fs.readFileSync(path.join(s.repoDir, "updater", channel, "latest.json"));
  const feed = `${base}/updater/${channel}/latest.json`;
  report(feed, await fetch(`${feed}?t=${Date.now()}`).then((g) => feedProblems(g, local, version, installer), why));

  const { assets } = releaseAssets(s.installersDir, version);
  const api = `https://api.github.com/repos/${target}/releases/${channel === "beta" ? `tags/v${version}` : "latest"}`;
  /** @type {any} */
  let release = null;
  report(
    api,
    await fetch(api, { json: true }).then((g) => {
      if (g.status !== 200) return [`HTTP ${g.status}`];
      release = JSON.parse(g.body.toString("utf8"));
      return releaseProblems(release, version, assets, channel);
    }, why),
  );

  const asset = release?.assets?.find((/** @type {{ name: string }} */ a) => a.name === exe);
  if (asset) report("the feed's installer is the release's asset", asset.browser_download_url === installer ? [] : [`GitHub gives ${asset.browser_download_url}, the feed ${installer}`]);
  const size = assets.find((a) => a.name === exe)?.size;
  report(
    installer,
    await fetch(installer, { method: "HEAD" }).then((g) => {
      if (g.status !== 200) return [`HTTP ${g.status}`];
      const length = Number(g.headers["content-length"]);
      return length === size ? [] : [`${g.headers["content-length"] ?? "no"} bytes announced, not ${size}`];
    }, why),
  );

  log("");
  if (bad > 0) fail(`${bad} check(s) failed for Papote ${version}`);
  if (channel === "beta") {
    log(`Papote ${version} is live on the beta channel: the Pages feed, GitHub's pre-release and its download.`);
    log("Left to check by hand: an installed earlier Papote that follows beta updates itself (Settings › General › Check now). https://papotelabs.com/download/ does not offer a beta.");
    return;
  }
  log(`Papote ${version} is live: the Pages feed, GitHub's latest release and its download.`);
  log("Left to check by hand: an installed earlier Papote updates itself (Settings › General › Check now), and https://papotelabs.com/download/ offers it.");
}
