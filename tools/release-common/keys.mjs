// Key paths and Papote's update key (minisign), shared by the release scripts.
//
// Private keys are taken by PATH and only checked to exist: never opened, printed or copied.
// Public material (the update key's .pub, a .sig) is read to check the build.

import crypto from "node:crypto";
import fs from "node:fs";
import path from "node:path";
import { fail, isFile, isInside } from "./common.mjs";

/** The four TUF roles, in the order papote-publish's init takes them. */
export const ROLES = ["root", "targets", "snapshot", "timestamp"];

/**
 * The absolute path `value` names, checked to be an existing file kept outside each folder of
 * `outside` (the checkout, the release repository: both may be published or shared).
 * @param {string} label What the path is, for the message (an env var, a key's name).
 * @param {string} value
 * @param {{ dir: string, what: string }[]} [outside]
 * @param {string} [hint] How to give another path, for the message.
 */
export function keyFile(label, value, outside = [], hint = "") {
  const p = path.resolve(value);
  if (!isFile(p)) fail(`${label}: no key file at ${p}${hint ? ` (${hint})` : ""}`);
  for (const { dir, what } of outside) {
    if (isInside(p, dir)) fail(`${label} is inside ${what} (${p}): keep keys outside it`);
  }
  return p;
}

/** `--key <path>` for each distinct path, as papote-publish's signing commands take them. @param {string[]} paths */
export function keyArgs(paths) {
  return [...new Set(paths)].flatMap((p) => ["--key", p]);
}

/** The decoded text of a minisign public key as Tauri stores it (base64 of the .pub file). @param {string} b64 */
function publicKeyText(b64) {
  const key = b64.trim();
  if (!/^[A-Za-z0-9+/=]+$/.test(key)) return "";
  return Buffer.from(key, "base64").toString("utf8");
}

/**
 * Papote's public update key, the contents of the .pub `tauri signer generate` wrote (what
 * `plugins.updater.pubkey` holds).
 * @param {string} pubPath
 */
export function minisignPublicKey(pubPath) {
  if (!isFile(pubPath)) fail(`no public key at ${pubPath}: set PAPOTE_UPDATE_PUBKEY to the .pub file`);
  const key = fs.readFileSync(pubPath, "utf8").trim();
  if (!publicKeyText(key).startsWith("untrusted comment: minisign public key")) {
    fail(`${pubPath} is not a public key written by \`tauri signer generate\``);
  }
  return key;
}

/** Whether two Tauri pubkeys (base64 of a .pub) are the same key. @param {string} a @param {string} b */
export function samePublicKey(a, b) {
  const line = (/** @type {string} */ k) => publicKeyText(k).split(/\r?\n/)[1]?.trim() ?? "";
  return line(a) !== "" && line(a) === line(b);
}

/** The base64 lines of a minisign file's text, without comments. @param {string} text */
function lines(text) {
  return text.split(/\r?\n/).map((l) => l.trim()).filter((l) => l !== "");
}

/**
 * Whether `sigB64` (a Tauri `.sig`: base64 of a minisign signature) is a valid signature of
 * `data` by `pubB64` (a Tauri pubkey), the check Tauri's updater makes, trusted comment
 * included. Returns the trusted comment when valid, else a reason prefixed with "invalid: ".
 * @param {Buffer} data @param {string} sigB64 @param {string} pubB64
 */
export function verifyMinisign(data, sigB64, pubB64) {
  const pub = lines(publicKeyText(pubB64));
  const sig = lines(Buffer.from(sigB64.trim(), "base64").toString("utf8"));
  if (pub.length < 2 || sig.length < 4) return "invalid: not a minisign key or signature";
  const pk = Buffer.from(pub[1], "base64");
  const sl = Buffer.from(sig[1], "base64");
  const trusted = sig[2];
  const global = Buffer.from(sig[3], "base64");
  if (pk.length !== 42 || sl.length !== 74 || !trusted.startsWith("trusted comment: ")) {
    return "invalid: malformed key or signature";
  }
  if (!pk.subarray(2, 10).equals(sl.subarray(2, 10))) return "invalid: signed by another key (key ids differ)";
  const alg = sl.subarray(0, 2).toString("latin1");
  if (alg !== "Ed" && alg !== "ED") return `invalid: unknown algorithm ${alg}`;
  const key = crypto.createPublicKey({
    key: { kty: "OKP", crv: "Ed25519", x: pk.subarray(10).toString("base64url") },
    format: "jwk",
  });
  const message = alg === "ED" ? crypto.createHash("blake2b512").update(data).digest() : data;
  const signature = sl.subarray(10);
  if (!crypto.verify(null, message, key, signature)) return "invalid: the signature does not match the file";
  const comment = Buffer.from(trusted.slice("trusted comment: ".length), "utf8");
  if (!crypto.verify(null, Buffer.concat([signature, comment]), key, global)) {
    return "invalid: the trusted comment's signature does not match";
  }
  return comment.toString("utf8");
}
