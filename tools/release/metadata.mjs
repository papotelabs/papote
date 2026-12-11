// Reading the release repository's TUF metadata (versions, expiry dates, what it offers) and
// keeping the local copy's timestamp in step with the server's, whose scheduled job re-signs
// timestamp.json on its own (README: The server's timestamp job).

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fail } from "../release-common/common.mjs";

/** The metadata files, in the order a change must reach the server: a file before what names it. */
export const METADATA_ORDER = ["targets.json", "snapshot.json", "timestamp.json"];

/** @param {Buffer | string} bytes */
export function sha256(bytes) {
  return crypto.createHash("sha256").update(bytes).digest("hex");
}

/**
 * The `signed` part of a metadata file, or undefined when it is missing.
 * @param {string} repoDir @param {string} file
 * @returns {{ version: number, expires: string, [k: string]: any } | undefined}
 */
export function readSigned(repoDir, file) {
  const p = path.join(repoDir, "metadata", file);
  if (!fs.existsSync(p)) return undefined;
  return JSON.parse(fs.readFileSync(p, "utf8")).signed;
}

/**
 * What the repository holds: each role's version and expiry, the Papote releases and plugin
 * versions of targets.json with their channel, and each channel's feed.
 * @param {string} repoDir
 */
export function summary(repoDir) {
  const rootFile = fs.existsSync(path.join(repoDir, "metadata")) && fs.readdirSync(path.join(repoDir, "metadata")).some((f) => /^\d+\.root\.json$/.test(f))
    ? path.basename(latestRootPath(repoDir))
    : "1.root.json";
  const roles = [
    ["root", rootFile],
    ["targets", "targets.json"],
    ["snapshot", "snapshot.json"],
    ["timestamp", "timestamp.json"],
  ].map(([role, file]) => {
    const signed = readSigned(repoDir, file);
    return { role, version: signed?.version, expires: signed?.expires };
  });
  /** @type {Record<string, { length: number, custom?: Record<string, unknown> }>} */
  const targets = readSigned(repoDir, "targets.json")?.targets ?? {};
  const releases = [];
  const plugins = [];
  for (const [name, t] of Object.entries(targets)) {
    const parts = name.split("/");
    const channel = String(t.custom?.channel ?? "?") + (t.custom?.yanked === true ? ", yanked" : "");
    if (parts[0] === "papote" && parts[2]?.endsWith(".exe")) releases.push({ version: parts[1], channel });
    if (parts[0] === "plugins" && parts[3]?.endsWith(".zip")) plugins.push({ id: parts[1], version: parts[2], channel });
  }
  const feeds = [];
  const updater = path.join(repoDir, "updater");
  if (fs.existsSync(updater)) {
    for (const channel of fs.readdirSync(updater).sort()) {
      const latest = path.join(updater, channel, "latest.json");
      if (fs.existsSync(latest)) feeds.push({ channel, version: JSON.parse(fs.readFileSync(latest, "utf8")).version });
    }
  }
  return { roles, releases, plugins, feeds };
}

/**
 * The path of the newest `N.root.json` in `<repoDir>/metadata`. Fails when there is none.
 * @param {string} repoDir
 */
export function latestRootPath(repoDir) {
  const dir = path.join(repoDir, "metadata");
  const n = Math.max(0, ...fs.readdirSync(dir).map((f) => Number(f.match(/^(\d+)\.root\.json$/)?.[1] ?? 0)));
  if (n === 0) fail(`no N.root.json in ${dir}`);
  return path.join(dir, `${n}.root.json`);
}

/** The newest `N.root.json` of the repository, parsed: its `signed` part. @param {string} repoDir */
export function latestRoot(repoDir) {
  return JSON.parse(fs.readFileSync(latestRootPath(repoDir), "utf8")).signed;
}

/**
 * The bytes TUF signs: `value` in OLPC canonical JSON, as papote-publish (tough, olpc-cjson)
 * writes it: keys sorted by their UTF-8 bytes, no whitespace, only the quote and the backslash
 * escaped in strings, integers only.
 * @param {unknown} value
 * @returns {string}
 */
export function canonicalJson(value) {
  if (value === null || typeof value === "boolean") return String(value);
  if (typeof value === "number") {
    if (!Number.isSafeInteger(value)) throw new Error(`canonical JSON holds integers only, not ${value}`);
    return String(value);
  }
  if (typeof value === "string") return `"${value.replace(/[\\"]/g, (c) => `\\${c}`)}"`;
  if (Array.isArray(value)) return `[${value.map(canonicalJson).join(",")}]`;
  if (typeof value === "object") {
    const object = /** @type {Record<string, unknown>} */ (value);
    const keys = Object.keys(object).sort((a, b) => Buffer.compare(Buffer.from(a), Buffer.from(b)));
    return `{${keys.map((k) => `${canonicalJson(k)}:${canonicalJson(object[k])}`).join(",")}}`;
  }
  throw new Error(`canonical JSON cannot hold a ${typeof value}`);
}

/**
 * @typedef {{
 *   keys?: Record<string, { keytype?: string, keyval?: { public?: string } }>,
 *   roles?: Record<string, { keyids?: string[], threshold?: number }>,
 * }} Root The `signed` part of a root.json.
 */

/**
 * Whether `doc` (a parsed metadata file) carries valid Ed25519 signatures by distinct keys the
 * root lists for `role`, at least the role's threshold of them: what a TUF client checks.
 * @param {{ signed?: unknown, signatures?: unknown }} doc @param {Root} root @param {string} role
 */
export function signedByRole(doc, root, role) {
  const r = root.roles?.[role];
  const threshold = r?.threshold ?? 0;
  const keyids = r?.keyids;
  if (!Array.isArray(keyids) || !Number.isInteger(threshold) || threshold < 1) return false;
  let bytes;
  try {
    bytes = Buffer.from(canonicalJson(doc.signed));
  } catch {
    return false;
  }
  const valid = new Set();
  for (const sig of Array.isArray(doc.signatures) ? doc.signatures : []) {
    const keyid = sig?.keyid;
    const key = typeof keyid === "string" && keyids.includes(keyid) ? root.keys?.[keyid] : undefined;
    const pub = key?.keyval?.public;
    if (key?.keytype !== "ed25519" || typeof pub !== "string" || !/^[0-9a-f]{64}$/i.test(pub)) continue;
    if (typeof sig.sig !== "string" || !/^[0-9a-f]{128}$/i.test(sig.sig)) continue;
    const publicKey = crypto.createPublicKey({ key: { kty: "OKP", crv: "Ed25519", x: Buffer.from(pub, "hex").toString("base64url") }, format: "jwk" });
    if (crypto.verify(null, bytes, publicKey, Buffer.from(sig.sig, "hex"))) valid.add(keyid);
  }
  return valid.size >= threshold;
}

/**
 * What to do with the server's timestamp.json (`remote`) before signing or uploading: the
 * server's job raises its version, and a local one with a lower version would be refused by
 * clients as a rollback. "adopt" when it is newer, signed by the root's timestamp key and names
 * the local snapshot exactly (its version and sha256); "keep" when it is not newer; "refuse" when
 * it is not signed so, gives no sha256, or names another snapshot (the server holds metadata the
 * local copy lacks). Without the signature check, anyone who can write the server's folder could
 * plant a timestamp of a huge version that the next `publish` or `refresh` takes in.
 * @param {Buffer} local The local timestamp.json.
 * @param {Buffer} localSnapshot The local snapshot.json.
 * @param {Buffer} remote
 * @param {Root} root The local repository's newest root (latestRoot).
 * @returns {{ action: "keep" | "adopt" | "refuse", reason: string }}
 */
export function timestampDecision(local, localSnapshot, remote, root) {
  const l = JSON.parse(local.toString("utf8")).signed;
  let doc;
  try {
    doc = JSON.parse(remote.toString("utf8"));
  } catch {
    return { action: "refuse", reason: "the server's timestamp.json is not JSON" };
  }
  const r = doc?.signed;
  if (r?._type !== "timestamp" || !Number.isInteger(r.version)) {
    return { action: "refuse", reason: "the server's timestamp.json is not a TUF timestamp" };
  }
  if (r.version <= l.version) return { action: "keep", reason: `the server's timestamp is version ${r.version}, the local one ${l.version}` };
  if (!signedByRole(doc, root, "timestamp")) {
    return { action: "refuse", reason: `the server's timestamp.json (version ${r.version}) is not signed by the repository's timestamp key: someone else wrote it` };
  }
  const named = r.meta?.["snapshot.json"];
  const snapshot = JSON.parse(localSnapshot.toString("utf8")).signed;
  if (typeof named?.hashes?.sha256 !== "string") {
    return { action: "refuse", reason: `the server's timestamp (version ${r.version}) gives no sha256 of snapshot.json` };
  }
  if (named.version !== snapshot.version || named.hashes.sha256 !== sha256(localSnapshot)) {
    return {
      action: "refuse",
      reason: `the server's timestamp (version ${r.version}) names snapshot version ${named?.version}, not the local snapshot (version ${snapshot.version}): the server has metadata this copy lacks`,
    };
  }
  return { action: "adopt", reason: `the server's job re-signed the timestamp (version ${r.version}, local ${l.version})` };
}

/**
 * Fetches `url` without caches: its bytes, or null on 404.
 * @param {string} url
 * @returns {Promise<Buffer | null>}
 */
export async function fetchBytes(url) {
  const res = await fetch(url, { cache: "no-store", headers: { "cache-control": "no-cache" }, signal: AbortSignal.timeout(30000) });
  if (res.status === 404) return null;
  if (!res.ok) throw new Error(`${url}: HTTP ${res.status}`);
  return Buffer.from(await res.arrayBuffer());
}

/**
 * Takes the server's timestamp.json into the local repository when its job made a newer one
 * (see timestampDecision), so what is signed next continues from it. `offline` skips the check
 * with a warning when the server cannot be reached.
 *
 * Returns the sha256 of the server's timestamp.json as read (null when it has none yet,
 * undefined when `offline` skipped it): `upload` checks, under the job's lock, that the server
 * still has that one before replacing it, so a timestamp the job signed meanwhile is never rolled
 * back.
 * @param {string} repoDir @param {string} base The first release address. @param {{ offline?: boolean }} [o]
 * @returns {Promise<string | null | undefined>}
 */
export async function syncTimestamp(repoDir, base, { offline = false } = {}) {
  const url = `${base}/metadata/timestamp.json`;
  let remote;
  try {
    remote = await fetchBytes(url);
  } catch (e) {
    const why = e instanceof Error ? (e.cause instanceof Error ? `${e.message}: ${e.cause.message}` : e.message) : String(e);
    if (offline) {
      console.warn(`warning: could not read ${url} (${why}); going on without it (--offline)`);
      return undefined;
    }
    fail(`could not read ${url} (${why}). Signing now could roll back the server's timestamp; retry, or pass --offline if the server has none yet`);
  }
  if (remote === null) return null;
  const file = path.join(repoDir, "metadata", "timestamp.json");
  const decision = timestampDecision(fs.readFileSync(file), fs.readFileSync(path.join(repoDir, "metadata", "snapshot.json")), remote, latestRoot(repoDir));
  if (decision.action === "refuse") fail(`${decision.reason}. Nothing was changed.`);
  if (decision.action === "adopt") {
    fs.writeFileSync(file, remote);
    console.log(`Took the server's timestamp.json: ${decision.reason}.`);
  }
  return sha256(remote);
}
