// `pages`: publishes the local release repository through the clone of papotelabs/releases, the
// repository GitHub Pages serves at PAGES_URL (README: How `pages` works).
//
// 1. The clone must be a clean git checkout of `main` with an `origin`. `git pull --ff-only`
//    brings in what the timestamp workflow pushed; its timestamp.json, when newer and signed by
//    the timestamp key, is taken into the local repository first (metadata.mjs adoptTimestamp),
//    so the copy never rolls it back. `publish` and `refresh` do the same before they sign.
// 2. Every file of the local repository but the installers (`targets/papote/`, which are
//    assets of the GitHub release) is copied into the clone's `site/` when it differs: content
//    first, then the roots, targets.json, snapshot.json, timestamp.json, then the feeds. Nothing
//    is deleted: a file only the clone has is listed as a warning.
// 3. Before a changed feed goes out, each installer it names must download from GitHub (a draft's
//    assets do not), so no installed Papote is offered an update it cannot fetch.
// 4. `signer/papote-commit` names the commit the release was built from: the timestamp workflow
//    builds its papote-publish there, so it signs as this PC does.
// 5. One commit ("Papote <v>"), `git push`. When the push fails (the workflow pushed meanwhile,
//    the network), the commit is undone and the clone is left as pulled: run `pages` again.
// 6. GitHub Pages deploys on the push; the served snapshot, timestamp and feeds are read back
//    until they are the local ones (the deploy and Pages' cache take a few minutes).

import { spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fail, isVersion, option, VERSION_FORMS, workspaceVersion } from "../release-common/common.mjs";
import { launch } from "../release-common/launch.mjs";
import { tool } from "../release-common/which.mjs";
import { METADATA_ORDER, adoptTimestamp, sha256 } from "./metadata.mjs";
import { PAGES_URL } from "./paths.mjs";
import { get } from "./verify.mjs";

/** The folder of the clone that Pages serves. */
export const SITE = "site";
/** The file naming the papotelabs/papote commit the timestamp workflow builds papote-publish from. */
export const SIGNER_FILE = "signer/papote-commit";
/** What of the local repository is not copied: the installers, served by GitHub Releases. */
const NOT_COPIED = "targets/papote/";

/**
 * Runs git in `dir`: its output, or null when it fails. `show` lets its errors through to the terminal.
 * @param {string} dir @param {string[]} args @param {{ show?: boolean }} [o]
 * @returns {{ out: string | null, err: string }}
 */
function runGit(dir, args, { show = false } = {}) {
  const git = tool("git");
  // A git that is a .cmd shim (not git.exe) starts only through cmd.exe: launch builds that line.
  const l = launch(git.command, ["-C", dir, "-c", "core.autocrlf=false", ...args], git.shell);
  const r = spawnSync(l.file, l.args, { encoding: "utf8", maxBuffer: 64 * 1024 * 1024, windowsVerbatimArguments: l.windowsVerbatimArguments, stdio: ["ignore", "pipe", show ? "inherit" : "pipe"] });
  const err = r.error?.message ?? (r.stderr ?? "").trim();
  return { out: r.error || r.status !== 0 ? null : r.stdout, err: err || `exit ${r.status}` };
}

/** Runs git in `dir`: its output, or null when it fails. @param {string} dir @param {string[]} args @param {{ show?: boolean }} [o] */
export const tryGit = (dir, args, o) => runGit(dir, args, o).out;

/** Runs git in `dir`: its output; a failure stops the command. @param {string} dir @param {string[]} args */
export function git(dir, args) {
  const r = runGit(dir, args);
  return r.out ?? fail(`git ${args.join(" ")} in ${dir} failed: ${r.err}`);
}

/**
 * Refuses a clone that is not a clean checkout of `main` with an `origin` (README: One-time setup).
 * @param {string} dir
 */
export function checkClone(dir) {
  const setup = "make it once (tools/release/README.md, The Pages repository), or set PAPOTE_RELEASE_PAGES";
  if (!fs.existsSync(path.join(dir, ".git"))) fail(`${dir} is not a clone of papotelabs/releases: ${setup}`);
  const branch = git(dir, ["rev-parse", "--abbrev-ref", "HEAD"]).trim();
  if (branch !== "main") fail(`${dir} is on ${branch}, not main: git -C "${dir}" switch main`);
  if (tryGit(dir, ["remote", "get-url", "origin"]) === null) fail(`${dir} has no remote origin: ${setup}`);
  const text = git(dir, ["check-attr", "text", "--", `${SITE}/metadata/timestamp.json`]).trim();
  if (!text.endsWith(": text: unset")) fail(`${dir}'s .gitattributes must hold "* -text": git would otherwise change the line ends of signed files (${text})`);
  const dirty = git(dir, ["status", "--porcelain", "--untracked-files=all"]).trim();
  if (dirty !== "") fail(`${dir} has uncommitted changes, which only the release script and the workflow make:\n${dirty}\nLook at them, then remove them (git -C "${dir}" reset --hard && git -C "${dir}" clean -fd)`);
}

/** The clone's published timestamp.json, or null when nothing is published yet. @param {string} dir */
function publishedTimestamp(dir) {
  const file = path.join(dir, SITE, "metadata", "timestamp.json");
  return fs.existsSync(file) ? fs.readFileSync(file) : null;
}

/**
 * Brings the clone up to `origin/main` and takes the workflow's newer timestamp into the local
 * repository, before anything is signed or copied. `offline` goes on, with a warning, when the
 * pull fails (the clone's copy is then used as it is).
 * @param {import("./paths.mjs").Settings} s @param {{ offline?: boolean }} [o]
 */
export function syncPages(s, { offline = false } = {}) {
  checkClone(s.pagesDir);
  const pull = runGit(s.pagesDir, ["pull", "--ff-only", "-q", "origin", "main"]);
  if (pull.out === null) {
    if (!offline) fail(`git pull --ff-only in ${s.pagesDir} failed (${pull.err}). Signing or copying now could roll back the workflow's timestamp: fix it, or pass --offline to go on with the clone as it is`);
    console.warn(`warning: git pull in ${s.pagesDir} failed (${pull.err}); going on with the clone as it is (--offline)`);
  }
  adoptTimestamp(s.repoDir, publishedTimestamp(s.pagesDir), `${s.pagesDir}'s timestamp.json`);
}

/** Every file of `dir`, `/`-separated, with its sha256. @param {string} dir @returns {Map<string, string>} */
export function localFiles(dir, base = dir, out = new Map()) {
  if (!fs.existsSync(dir)) return out;
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) localFiles(p, base, out);
    else if (e.isFile()) out.set(path.relative(base, p).split(path.sep).join("/"), sha256(fs.readFileSync(p)));
  }
  return out;
}

/** Where a file goes in the order of copies: 0 content, 1 roots, 2-4 the other metadata, 5 feeds. @param {string} name */
function rank(name) {
  if (name.startsWith("updater/")) return 5;
  if (/^metadata\/\d+\.root\.json$/.test(name)) return 1;
  const i = METADATA_ORDER.indexOf(name.replace(/^metadata\//, ""));
  if (name.startsWith("metadata/") && i !== -1) return 2 + i;
  return 0;
}

/**
 * The local files to copy into the site, in order (installers left out), and the site's
 * repository files the local repository lacks (left in place; the site's own index.html is not one).
 * @param {Map<string, string>} local @param {Map<string, string>} site
 */
export function pagesPlan(local, site) {
  const copy = [...local.keys()].filter((n) => !n.startsWith(NOT_COPIED) && site.get(n) !== local.get(n));
  const rootNumber = (/** @type {string} */ n) => Number(n.match(/^metadata\/(\d+)\.root\.json$/)?.[1] ?? 0);
  copy.sort((a, b) => rank(a) - rank(b) || rootNumber(a) - rootNumber(b) || (a < b ? -1 : a > b ? 1 : 0));
  const extra = [...site.keys()].filter((n) => /^(metadata|targets|updater)\//.test(n) && !local.has(n)).sort();
  return { copy, extra };
}

/**
 * The installer addresses the feeds among `names` give (Tauri's `platforms.<os>-<arch>.url`).
 * @param {string} repoDir @param {string[]} names
 */
export function feedInstallers(repoDir, names) {
  const urls = [];
  for (const n of names.filter((f) => /^updater\/[^/]+\/latest\.json$/.test(f))) {
    /** @type {{ platforms?: Record<string, { url?: unknown }> }} */
    const feed = JSON.parse(fs.readFileSync(path.join(repoDir, ...n.split("/")), "utf8"));
    for (const p of Object.values(feed.platforms ?? {})) if (typeof p.url === "string") urls.push(p.url);
  }
  return [...new Set(urls)];
}

/**
 * Refuses when an installer a changed feed names does not download (a draft release, a missing
 * asset): the feed would offer every installed Papote an update it cannot fetch.
 * @param {string[]} urls @param {import("./verify.mjs").Get} fetch
 */
export async function requireInstallers(urls, fetch) {
  for (const url of urls) {
    let status;
    try {
      status = (await fetch(url, { method: "HEAD" })).status;
    } catch (e) {
      fail(`could not reach ${url} (${e instanceof Error ? e.message : e}): the feed is not pushed`);
    }
    if (status !== 200) fail(`${url} answers HTTP ${status}: publish the GitHub release first (release.mjs github), then run pages again`);
    console.log(`ok   ${url}`);
  }
}

/** The commit the release of `version` was built from (installers/build-<v>.json), or null. @param {string} installersDir @param {string} version */
export function builtCommit(installersDir, version) {
  const file = path.join(installersDir, `build-${version}.json`);
  if (!fs.existsSync(file)) return null;
  const commit = JSON.parse(fs.readFileSync(file, "utf8")).commit;
  if (typeof commit !== "string" || !/^[0-9a-f]{40}$/.test(commit)) fail(`${file} names no commit`);
  return commit;
}

/**
 * Copies the local repository into the clone, commits and pushes it (steps 1 to 5 of the file's
 * comment). Returns whether a commit was pushed.
 * @param {import("./paths.mjs").Settings} s
 * @param {{ message: string, signerCommit?: string | null, fetch?: import("./verify.mjs").Get }} o
 */
export async function pushPages(s, { message, signerCommit = null, fetch = get }) {
  syncPages(s);
  const site = path.join(s.pagesDir, SITE);
  const { copy, extra } = pagesPlan(localFiles(s.repoDir), localFiles(site));
  for (const n of extra) console.warn(`warning: only the Pages repository has ${SITE}/${n} (left in place)`);
  await requireInstallers(feedInstallers(s.repoDir, copy), fetch);
  if (copy.length > 0) console.log(`Copying ${copy.length} file(s) into ${site}, metadata last:\n  ${copy.join("\n  ")}`);
  for (const n of copy) {
    const to = path.join(site, ...n.split("/"));
    fs.mkdirSync(path.dirname(to), { recursive: true });
    fs.copyFileSync(path.join(s.repoDir, ...n.split("/")), to);
  }
  const signer = path.join(s.pagesDir, ...SIGNER_FILE.split("/"));
  if (signerCommit && (!fs.existsSync(signer) || fs.readFileSync(signer, "utf8").trim() !== signerCommit)) {
    fs.mkdirSync(path.dirname(signer), { recursive: true });
    fs.writeFileSync(signer, `${signerCommit}\n`);
    console.log(`The timestamp workflow will build papote-publish from ${signerCommit}.`);
  }
  git(s.pagesDir, ["add", "--all", "--", "."]);
  if (tryGit(s.pagesDir, ["diff", "--cached", "--quiet"]) !== null) {
    console.log("The Pages repository already has every file: nothing to push.");
    return false;
  }
  const before = git(s.pagesDir, ["rev-parse", "HEAD"]).trim();
  git(s.pagesDir, ["commit", "-q", "-m", message]);
  if (tryGit(s.pagesDir, ["push", "-q", "origin", "HEAD:main"], { show: true }) === null) {
    git(s.pagesDir, ["reset", "-q", "--hard", before]);
    fail(`git push from ${s.pagesDir} failed (see above); the commit was undone and nothing went public. If the timestamp workflow pushed meanwhile, run this again.`);
  }
  console.log(`Pushed "${message}" to the Pages repository.`);
  return true;
}

/**
 * Reads PAGES_URL back until its snapshot and feeds are the local ones and its timestamp is the
 * local one or newer (the workflow may re-sign it meanwhile); fails after `timeoutMs`. A query
 * string makes each read miss Pages' cache.
 * @param {string} repoDir @param {string} base
 * @param {{ fetch?: import("./verify.mjs").Get, timeoutMs?: number, intervalMs?: number, log?: (line: string) => void }} [o]
 */
export async function waitForPages(repoDir, base, { fetch = get, timeoutMs = 15 * 60_000, intervalMs = 20_000, log = console.log } = {}) {
  const files = ["metadata/snapshot.json", "metadata/timestamp.json"];
  const updater = path.join(repoDir, "updater");
  if (fs.existsSync(updater)) for (const ch of fs.readdirSync(updater).sort()) files.push(`updater/${ch}/latest.json`);
  const localVersion = JSON.parse(fs.readFileSync(path.join(repoDir, "metadata", "timestamp.json"), "utf8")).signed.version;
  const deadline = Date.now() + timeoutMs;
  let waiting = files;
  for (;;) {
    const still = [];
    for (const f of waiting) {
      const want = fs.readFileSync(path.join(repoDir, ...f.split("/")));
      try {
        const got = await fetch(`${base}/${f}?t=${Date.now()}`);
        if (got.status === 200 && sha256(got.body) === sha256(want)) continue;
        if (got.status === 200 && f === "metadata/timestamp.json" && JSON.parse(got.body.toString("utf8"))?.signed?.version > localVersion) continue;
      } catch {
        // not there yet
      }
      still.push(f);
    }
    if (still.length === 0) return log(`${base} serves what was pushed.`);
    if (Date.now() >= deadline) {
      fail(`${base} still does not serve the pushed ${still.join(", ")}: look at the Pages repository's Actions tab (the deploy workflow), then run \`release.mjs status --remote\``);
    }
    log(`Waiting for Pages to deploy: ${still.join(", ")} …`);
    waiting = still;
    await new Promise((r) => setTimeout(r, intervalMs));
  }
}

/**
 * The `pages` command: the release of `--version` (default: the workspace's) pushed, as the
 * commit "Papote <v>" or `--message`, and read back unless `--no-wait`.
 * @param {import("./paths.mjs").Settings} s @param {string[]} args
 */
export async function pages(s, args) {
  const version = option(args, "version") ?? workspaceVersion();
  if (!isVersion(version)) fail(`--version ${version} is not ${VERSION_FORMS}`);
  const message = option(args, "message") ?? `Papote ${version}`;
  const pushed = await pushPages(s, { message, signerCommit: builtCommit(s.installersDir, version) });
  if (pushed && !args.includes("--no-wait")) await waitForPages(s.repoDir, PAGES_URL);
}
