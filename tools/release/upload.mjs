// `upload`: mirrors the local release repository to the server's served folder over ssh.
//
// 1. The server's newer timestamp.json, if its job made one, is taken first (metadata.mjs).
// 2. `ssh <host>` lists the served folder with sha256sum; only files that differ are sent.
// 3. One tar stream (tar.mjs) goes over ssh into `<remote>/.upload/`, then each file is moved
//    into place with `mv` (a rename: a client reads the old file or the new one, never half):
//    targets and other files first, then the metadata (root, targets.json, snapshot.json,
//    timestamp.json last), then the feeds. A client never reads metadata naming a file not
//    yet there, nor a feed pointing at a missing installer.
// 4. Nothing is deleted on the server: packages are immutable and a yanked one stays. A file
//    only the server has is listed as a warning.
//    The metadata moves happen under the server timestamp job's lock, and only while the server
//    still has the timestamp.json step 1 read (applyScript).
// 5. Each release address is read back over HTTPS: its timestamp.json and feeds must be the
//    local ones.

import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fail } from "../release-common/common.mjs";
import { METADATA_ORDER, fetchBytes, sha256, syncTimestamp } from "./metadata.mjs";
import { server } from "./paths.mjs";
import { writeTar } from "./tar.mjs";

/** The staging folder inside the served one: same filesystem, so `mv` is a rename. */
export const STAGE = ".upload";

/** Every file of `dir`, `/`-separated, with its sha256. @param {string} dir @returns {Map<string, string>} */
export function localFiles(dir, base = dir, out = new Map()) {
  for (const e of fs.readdirSync(dir, { withFileTypes: true })) {
    const p = path.join(dir, e.name);
    if (e.isDirectory()) localFiles(p, base, out);
    else if (e.isFile()) out.set(path.relative(base, p).split(path.sep).join("/"), sha256(fs.readFileSync(p)));
  }
  return out;
}

/** The shell command listing the served folder's files with their sha256. @param {string} remoteDir */
export function listCommand(remoteDir) {
  return `test -d '${remoteDir}' || { echo 'no folder ${remoteDir}' >&2; exit 3; }; cd '${remoteDir}' && find . -path './${STAGE}' -prune -o -type f -print0 | xargs -0 -r sha256sum`;
}

/** `sha256sum` output (`<hash>  ./<path>`) as a map. @param {string} text @returns {Map<string, string>} */
export function parseListing(text) {
  const out = new Map();
  for (const line of text.split(/\r?\n/)) {
    if (line.trim() === "") continue;
    const m = line.match(/^([0-9a-f]{64}) [ *]\.\/(.+)$/);
    if (!m) fail(`unexpected line from the server's listing: ${line}`);
    out.set(m[2], m[1]);
  }
  return out;
}

/** Where a file goes in the order of moves: 0 content, 1 roots, 2-4 the other metadata, 5 feeds. @param {string} name */
function rank(name) {
  if (name.startsWith("updater/")) return 5;
  if (/^metadata\/\d+\.root\.json$/.test(name)) return 1;
  const i = METADATA_ORDER.indexOf(name.replace(/^metadata\//, ""));
  if (name.startsWith("metadata/") && i !== -1) return 2 + i;
  return 0;
}

/**
 * The files to send, in the order they must appear on the server, and the server's files the
 * local copy lacks (left in place).
 * @param {Map<string, string>} local @param {Map<string, string>} remote
 */
export function uploadPlan(local, remote) {
  const send = [...local.keys()].filter((n) => remote.get(n) !== local.get(n));
  const rootNumber = (/** @type {string} */ n) => Number(n.match(/^metadata\/(\d+)\.root\.json$/)?.[1] ?? 0);
  send.sort((a, b) => rank(a) - rank(b) || rootNumber(a) - rootNumber(b) || (a < b ? -1 : a > b ? 1 : 0));
  const extra = [...remote.keys()].filter((n) => !local.has(n) && !n.startsWith(`${STAGE}/`)).sort();
  return { send, extra };
}

/**
 * The shell script run on the server: unpack the tar on stdin into the staging folder, move
 * each file into place in `names`' order, remove the staging folder.
 *
 * The metadata and feeds are moved under an flock on `<remote>/metadata`, the lock the server's
 * timestamp job runs under (server-setup.mjs). When `timestamp.json` is sent and
 * `serverTimestamp` is given (the sha256 of the server's timestamp.json as syncTimestamp read it,
 * or null when it had none), the script first checks the server still has that one: if the job
 * re-signed it meanwhile, no metadata is moved, so its newer version is never rolled back.
 *
 * A file moved into a setgid folder (`metadata/` once server-setup ran) takes the folder's group
 * and group write, so the job's user can rewrite timestamp.json in place.
 * @param {string} remoteDir @param {string[]} names @param {string | null} [serverTimestamp]
 */
export function applyScript(remoteDir, names, serverTimestamp) {
  for (const n of names) {
    if (!/^[A-Za-z0-9._+-][A-Za-z0-9._+/-]*$/.test(n) || n.split("/").includes("..")) fail(`refusing to upload ${JSON.stringify(n)}`);
  }
  if (serverTimestamp && !/^[0-9a-f]{64}$/.test(serverTimestamp)) fail(`not a sha256: ${serverTimestamp}`);
  const late = (/** @type {string} */ n) => n.startsWith("metadata/") || n.startsWith("updater/");
  const moves = (/** @type {string[]} */ list) => list.map((n) => `m '${n}'`).join("; ") || ":";
  const check = names.includes("metadata/timestamp.json") && serverTimestamp !== undefined
    ? [
        'if [ -e "$M/timestamp.json" ]; then t=$(sha256sum < "$M/timestamp.json" | cut -c1-64); else t=; fi',
        `[ "$t" = '${serverTimestamp ?? ""}' ] || { echo "upload: the server's timestamp.json changed since it was read (its job re-signed it): no metadata was moved. Run upload again." >&2; exit 4; }`,
      ]
    : [];
  return [
    "set -eu",
    `D='${remoteDir}'`,
    `S="$D/${STAGE}"`,
    'M="$D/metadata"',
    'rm -rf "$S"',
    'mkdir -p "$S"',
    'tar -xf - -C "$S"',
    'm() { d=$(dirname "$D/$1"); mkdir -p "$d"; chmod a+r "$S/$1"; if [ -g "$d" ]; then chgrp --reference="$d" "$S/$1" || { echo "upload: cannot give $1 the group of $d: is $(id -un) in it? Run server-setup again (with ssh connection sharing, close the shared connection first: ssh -O exit)." >&2; exit 5; }; chmod g+w "$S/$1"; fi; mv -f "$S/$1" "$D/$1"; }',
    moves(names.filter((n) => !late(n))),
    'mkdir -p "$M"',
    'exec 9<"$M"',
    'flock -w 120 9 || { echo "upload: the timestamp job on the server held its lock for 2 minutes: no metadata was moved. Run upload again." >&2; exit 4; }',
    ...check,
    moves(names.filter(late)),
    'rm -rf "$S"',
  ].join("\n");
}

/** Runs ssh `host` `command` and returns its output. @param {string} host @param {string} command */
function sshOutput(host, command) {
  const r = spawnSync("ssh", [host, command], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024, stdio: ["inherit", "pipe", "inherit"] });
  if (r.error) fail(`could not start ssh: ${r.error.message}`);
  if (r.status !== 0) fail(`ssh ${host} failed (exit ${r.status}): see above`);
  return r.stdout;
}

/**
 * Sends `names` from `repoDir` and moves them into place.
 * @param {import("./paths.mjs").Settings} s @param {string[]} names @param {string | null} serverTimestamp
 */
async function send(s, names, serverTimestamp) {
  const child = spawn("ssh", [server(s), applyScript(s.remoteDir, names, serverTimestamp)], { stdio: ["pipe", "inherit", "inherit"] });
  const exited = new Promise((resolve, reject) => {
    child.on("error", reject);
    child.on("close", resolve);
  });
  await writeTar(names.map((n) => ({ name: n, path: path.join(s.repoDir, ...n.split("/")) })), child.stdin);
  const code = await exited;
  if (code !== 0) fail(`the upload failed on the server (ssh exit ${code}); re-run upload: files already moved are skipped`);
}

/**
 * Reads each release address back: its timestamp.json and feeds must be the local ones.
 * The first address must match; another that does not is a warning (a mirror's TLS or DNS).
 * @param {string} repoDir @param {string[]} bases
 */
async function confirm(repoDir, bases) {
  const files = ["metadata/timestamp.json"];
  const updater = path.join(repoDir, "updater");
  if (fs.existsSync(updater)) for (const ch of fs.readdirSync(updater).sort()) files.push(`updater/${ch}/latest.json`);
  let bad = false;
  for (const [i, base] of bases.entries()) {
    for (const f of files) {
      const want = sha256(fs.readFileSync(path.join(repoDir, ...f.split("/"))));
      let got;
      try {
        const bytes = await fetchBytes(`${base}/${f}`);
        got = bytes === null ? "404" : sha256(bytes) === want ? "ok" : "differs";
      } catch (e) {
        got = `unreachable (${e instanceof Error ? (e.cause instanceof Error ? e.cause.message : e.message) : e})`;
      }
      console.log(`${got === "ok" ? "ok  " : "BAD "} ${base}/${f}${got === "ok" ? "" : `: ${got}`}`);
      if (got !== "ok" && i === 0) bad = true;
    }
  }
  if (bad) fail(`${bases[0]} does not serve what was uploaded (a cache? the Caddy root?)`);
}

/**
 * Mirrors the local repository to the server and confirms it over HTTPS.
 * @param {import("./paths.mjs").Settings} s @param {string[]} bases The release addresses.
 */
export async function upload(s, bases) {
  const host = server(s);
  const serverTimestamp = (await syncTimestamp(s.repoDir, bases[0])) ?? null;
  console.log(`Listing ${host}:${s.remoteDir} …`);
  const remote = parseListing(sshOutput(host, listCommand(s.remoteDir)));
  const { send: names, extra } = uploadPlan(localFiles(s.repoDir), remote);
  for (const n of extra) console.warn(`warning: only the server has ${n} (left in place)`);
  if (names.length === 0) {
    console.log("The server already has every file.");
  } else {
    console.log(`Sending ${names.length} file(s), metadata last:\n  ${names.join("\n  ")}`);
    await send(s, names, serverTimestamp);
    console.log("Uploaded.");
  }
  await confirm(s.repoDir, bases);
}
