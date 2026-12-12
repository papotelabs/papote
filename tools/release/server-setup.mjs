// `server-setup`: installs or updates the release server's timestamp job (README: The server's
// timestamp job). Run by the person, never an agent: it sends the timestamp key to the server.
//
// 1. Checks, here, that the key given is the repository's timestamp key and no other role's.
// 2. Prepares the server (server-units.mjs prepareScript): packages, the job's user and group,
//    the metadata folder shared with the login user, rustup with the workspace's Rust version.
// 3. Sends the workspace's sources as they are in the working tree (committed or not: what this
//    PC's papote-publish is built from) and builds papote-publish there, so its glibc is the
//    server's own, then installs it.
// 4. Sends the key over ssh's stdin, straight into its 0700 folder (`--keep-key` skips this).
// 5. Installs the service and timer, runs the job once, prints its journal; then reads the
//    timestamp back over HTTPS, adopts it locally and prints `status --remote`.

import { spawn, spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { checkout, fail, isFile } from "../release-common/common.mjs";
import { fetchBytes, latestRoot, syncTimestamp } from "./metadata.mjs";
import { requireRepository, server, tufKeys } from "./paths.mjs";
import { buildScript, keyScript, prepareScript, sourcesScript, unitsScript } from "./server-units.mjs";
import { printStatus } from "./status.mjs";
import { writeTar } from "./tar.mjs";

/** What of the checkout the server's build needs: the workspace (cargo loads every member). */
export const SOURCE_PATHS = ["Cargo.toml", "Cargo.lock", ".cargo", "crates"];

export { latestRoot };

/**
 * Reads the private key at `keyPath` and checks it is the repository's timestamp key: its public
 * key must be one the newest root lists for the timestamp role, and for no other role, so the
 * root, targets or snapshot key can never reach the server. Ed25519 (PKCS#8 DER or PEM) only:
 * the keys the README makes. Returns the bytes to send; nothing of the key is printed.
 * @param {string} repoDir @param {string} keyPath
 * @returns {{ bytes: Buffer, keyId: string }}
 */
export function checkTimestampKey(repoDir, keyPath) {
  const bytes = fs.readFileSync(keyPath);
  let jwk;
  try {
    const pem = bytes.subarray(0, 11).toString("latin1") === "-----BEGIN ";
    const key = pem ? crypto.createPrivateKey(bytes) : crypto.createPrivateKey({ key: bytes, format: "der", type: "pkcs8" });
    jwk = crypto.createPublicKey(key).export({ format: "jwk" });
  } catch {
    bytes.fill(0);
    fail(`${keyPath} is not a private key (PKCS#8 DER or PEM)`);
  }
  if (jwk.kty !== "OKP" || jwk.crv !== "Ed25519" || typeof jwk.x !== "string") {
    bytes.fill(0);
    fail(`${keyPath} is not an Ed25519 key: only those are checked, and the release's keys are Ed25519`);
  }
  const publicHex = Buffer.from(jwk.x, "base64url").toString("hex");
  const root = latestRoot(repoDir);
  /** @type {Record<string, { keytype?: string, keyval?: { public?: string } }>} */
  const keys = root.keys ?? {};
  const ids = Object.entries(keys).filter(([, k]) => k.keytype === "ed25519" && k.keyval?.public === publicHex).map(([id]) => id);
  /** @type {Record<string, { keyids?: string[] }>} */
  const roles = root.roles ?? {};
  const held = Object.entries(roles).filter(([, r]) => r.keyids?.some((id) => ids.includes(id))).map(([role]) => role).sort();
  const other = held.filter((r) => r !== "timestamp");
  if (other.length > 0 || !held.includes("timestamp")) {
    bytes.fill(0);
    if (other.length > 0) fail(`${keyPath} is the ${other.join(" and ")} key of the repository: only the timestamp key may go to the server. Refused.`);
    fail(`${keyPath} is not a key of the repository's root: it is not the timestamp key. Refused.`);
  }
  return { bytes, keyId: ids[0] };
}

/** The workspace's Rust version (`rust-version` in Cargo.toml), the toolchain built with. @param {string} [file] */
export function rustVersion(file = path.join(checkout, "Cargo.toml")) {
  const m = fs.readFileSync(file, "utf8").match(/^rust-version\s*=\s*"([0-9.]+)"/m);
  if (!m) fail(`no rust-version in ${file}`);
  return m[1];
}

/** Runs git in the checkout. @param {string[]} args */
function git(args) {
  const r = spawnSync("git", args, { cwd: checkout, encoding: "utf8", maxBuffer: 64 * 1024 * 1024 });
  if (r.error || r.status !== 0) fail(`git ${args.join(" ")} failed: ${r.error?.message ?? r.stderr.trim()}`);
  return r.stdout;
}

/**
 * The files to build from, `/`-separated: tracked and untracked-but-not-ignored files under
 * SOURCE_PATHS as they are on disk (a deleted tracked file is left out), and a label naming the
 * commit and whether the working tree differs from it.
 */
export function sourceFiles() {
  const names = git(["ls-files", "-z", "--cached", "--others", "--exclude-standard", "--", ...SOURCE_PATHS])
    .split("\0")
    .filter((n) => n !== "" && isFile(path.join(checkout, n)));
  const unique = [...new Set(names)].sort();
  const dirty = git(["status", "--porcelain", "--", ...SOURCE_PATHS]).trim() !== "";
  const label = `${git(["rev-parse", "--short", "HEAD"]).trim()}${dirty ? " with the working tree's uncommitted changes" : ""}`;
  return { names: unique, label };
}

/**
 * Runs `script` over ssh, its output shown; `input`, when given, writes the remote command's
 * stdin. Resolves to the exit code.
 * @param {string} host @param {string} script @param {(stdin: NodeJS.WritableStream) => Promise<void>} [input]
 * @returns {Promise<number>}
 */
async function ssh(host, script, input) {
  const child = spawn("ssh", [host, script], { stdio: [input ? "pipe" : "inherit", "inherit", "inherit"] });
  const exited = new Promise((resolve, reject) => {
    child.on("error", reject);
    child.on("close", resolve);
  });
  if (input && child.stdin) await input(child.stdin);
  return /** @type {number} */ (await exited);
}

/** Fails unless the step's ssh exited 0. @param {number} code @param {string} step */
function check(code, step) {
  if (code !== 0) fail(`${step} failed on the server (ssh exit ${code}): see above. server-setup can be run again.`);
}

/** The server's timestamp, signed part, or null when it has none. @param {string} base */
async function remoteTimestamp(base) {
  const bytes = await fetchBytes(`${base}/metadata/timestamp.json`);
  return bytes === null ? null : JSON.parse(bytes.toString("utf8")).signed;
}

/**
 * The job set up, or updated, on the server; see the file's comment.
 * @param {import("./paths.mjs").Settings} s @param {string[]} args @param {NodeJS.ProcessEnv} env @param {string[]} bases
 */
export async function serverSetup(s, args, env, bases) {
  requireRepository(s);
  const host = server(s);
  const keepKey = args.includes("--keep-key");
  /** @type {{ bytes: Buffer, keyId: string } | undefined} */
  let key;
  if (!keepKey) {
    const keyPath = tufKeys(s, env, ["timestamp"]).timestamp;
    key = checkTimestampKey(s.repoDir, keyPath);
    console.log(`${keyPath} is the repository's timestamp key (key id ${key.keyId.slice(0, 16)}…), and no other role's.`);
  }
  /** @type {{ version: number, expires: string } | null} */
  let before = null;
  try {
    const toolchain = rustVersion();
    const { names, label } = sourceFiles();
    before = await remoteTimestamp(bases[0]);
    if (!before) fail(`${bases[0]} serves no metadata/timestamp.json: run release.mjs upload first`);
    console.log(`The server's timestamp now: version ${before.version}, expires ${before.expires}.`);

    console.log(`\n[1/5] Preparing ${host}: packages, the user papote-release, ${s.remoteDir}/metadata, Rust ${toolchain}`);
    check(await ssh(host, prepareScript(s.remoteDir, toolchain)), "Preparing");

    console.log(`\n[2/5] Sending ${names.length} source files (${label})`);
    const files = names.map((n) => ({ name: n, path: path.join(checkout, ...n.split("/")) }));
    check(await ssh(host, sourcesScript(), (stdin) => writeTar(files, stdin)), "Sending the sources");

    console.log("\n[3/5] Building papote-publish on the server (about 10 minutes the first time, less after)");
    check(await ssh(host, buildScript(toolchain)), "The build");

    if (key) {
      console.log("\n[4/5] Sending the timestamp key over ssh");
      const bytes = key.bytes;
      check(await ssh(host, keyScript(bytes.length), async (stdin) => void stdin.end(bytes)), "Installing the key");
    } else {
      console.log("\n[4/5] Keeping the key already on the server (--keep-key)");
    }

    console.log("\n[5/5] Installing the timer and running the job once");
    check(await ssh(host, unitsScript(s.remoteDir)), "The job's first run");
  } finally {
    key?.bytes.fill(0);
  }

  const after = await remoteTimestamp(bases[0]);
  if (!after || !before) fail(`${bases[0]} no longer serves metadata/timestamp.json`);
  console.log(`\nThe server's timestamp after the job: version ${after.version}, expires ${after.expires}.`);
  if (!raised(before, after)) {
    fail(`the job ran but ${bases[0]}/metadata/timestamp.json did not move (version ${before.version} -> ${after.version}): read the journal above`);
  }
  await syncTimestamp(s.repoDir, bases[0]);
  console.log("");
  await printStatus(s, bases[0]);
  console.log("\nDone: the job re-signed the timestamp, and will again daily (the timer's NEXT column above).");
}

/**
 * Whether the job raised the server's timestamp: a higher version and a later expiry.
 * @param {{ version: number, expires: string }} before @param {{ version: number, expires: string }} after
 */
export function raised(before, after) {
  return after.version > before.version && Date.parse(after.expires) > Date.parse(before.expires);
}
