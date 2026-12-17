// Run with `node --test tools/release/metadata.test.mjs`. Reading the metadata, the signature
// check against the root, the timestamp taken from the Pages repository, and the check that a
// key file is the timestamp key (keys made here).

import assert from "node:assert/strict";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { adoptTimestamp, canonicalJson, checkTimestampKey, sha256, signedByRole, summary, timestampDecision } from "./metadata.mjs";

/** A fresh temporary folder, removed after `use`. @param {(dir: string) => unknown} use */
async function inTemp(use) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-meta-"));
  try {
    return await use(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/** Runs `use` with console.log silenced. @param {() => void} use */
function quietly(use) {
  const log = console.log;
  console.log = () => {};
  try {
    use();
  } finally {
    console.log = log;
  }
}

test("summary shows the newest root's version and expiry", () =>
  inTemp((dir) => {
    const meta = path.join(dir, "metadata");
    fs.mkdirSync(meta);
    const put = (/** @type {string} */ f, /** @type {number} */ version, /** @type {string} */ expires) =>
      fs.writeFileSync(path.join(meta, f), JSON.stringify({ signed: { version, expires } }));
    put("1.root.json", 1, "2029-12-04T00:00:00Z");
    assert.deepEqual(summary(dir).roles[0], { role: "root", version: 1, expires: "2029-12-04T00:00:00Z" });
    put("2.root.json", 2, "2030-01-01T00:00:00Z");
    put("10.root.json", 10, "2031-01-01T00:00:00Z");
    assert.deepEqual(summary(dir).roles[0], { role: "root", version: 10, expires: "2031-01-01T00:00:00Z" });
  }));

/** An Ed25519 role key: its PKCS#8 DER, its TUF key id, the root's entry for it, and a signer of metadata. */
function roleKey() {
  const { publicKey, privateKey } = crypto.generateKeyPairSync("ed25519");
  const hex = Buffer.from(/** @type {string} */ (publicKey.export({ format: "jwk" }).x), "base64url").toString("hex");
  const keyid = crypto.createHash("sha256").update(hex).digest("hex");
  const entry = { keytype: "ed25519", keyval: { public: hex }, scheme: "ed25519" };
  const sign = (/** @type {object} */ signed) => ({ keyid, sig: crypto.sign(null, Buffer.from(canonicalJson(signed)), privateKey).toString("hex") });
  return { keyid, entry, sign, der: privateKey.export({ format: "der", type: "pkcs8" }), pem: privateKey.export({ format: "pem", type: "pkcs8" }) };
}

/** A root giving each role of `roles` its key. @param {Record<string, ReturnType<typeof roleKey>>} roles */
function rootOf(roles, version = 1) {
  return {
    _type: "root",
    version,
    keys: Object.fromEntries(Object.values(roles).map((k) => [k.keyid, k.entry])),
    roles: Object.fromEntries(Object.entries(roles).map(([role, k]) => [role, { keyids: [k.keyid], threshold: 1 }])),
  };
}

/** Metadata bytes, signed by `by` (none: unsigned). @param {object} signed @param {ReturnType<typeof roleKey>[]} [by] */
const meta = (signed, by = []) => Buffer.from(JSON.stringify({ signatures: by.map((k) => k.sign(signed)), signed }));

const TIMESTAMP_KEY = roleKey();
const SNAPSHOT_KEY = roleKey();
const ROOT = rootOf({ timestamp: TIMESTAMP_KEY, snapshot: SNAPSHOT_KEY });

test("a newer published timestamp signed by the timestamp key and naming the local snapshot is adopted, any other kept or refused", () => {
  const snapshot = meta({ _type: "snapshot", version: 4 });
  /** @param {number} v @param {number} snap */
  const signed = (v, snap, hash = sha256(snapshot)) => ({ _type: "timestamp", version: v, meta: { "snapshot.json": { version: snap, hashes: { sha256: hash } } } });
  const ts = (/** @type {number} */ v, /** @type {number} */ snap, hash = sha256(snapshot)) => meta(signed(v, snap, hash), [TIMESTAMP_KEY]);
  const local = ts(10, 4);
  const decide = (/** @type {Buffer} */ remote) => timestampDecision(local, snapshot, remote, ROOT);
  assert.equal(decide(ts(12, 4)).action, "adopt");
  assert.equal(decide(ts(10, 4)).action, "keep");
  assert.equal(decide(ts(8, 4)).action, "keep");
  assert.equal(decide(ts(12, 5)).action, "refuse");
  assert.equal(decide(ts(12, 4, "0".repeat(64))).action, "refuse");
  assert.equal(decide(Buffer.from("<html>")).action, "refuse");
  assert.equal(decide(meta({ _type: "snapshot", version: 99 })).action, "refuse");

  // Pushed by someone who can write the Pages repository but holds no timestamp key.
  assert.match(decide(meta(signed(1e9, 4))).reason, /not signed by the repository's timestamp key/, "unsigned");
  assert.equal(decide(meta(signed(1e9, 4), [roleKey()])).action, "refuse", "a stranger's key");
  assert.equal(decide(meta(signed(1e9, 4), [SNAPSHOT_KEY])).action, "refuse", "another role's key");
  const forged = JSON.parse(ts(12, 4).toString());
  forged.signed.version = 1e9;
  assert.equal(decide(Buffer.from(JSON.stringify(forged))).action, "refuse", "a signed timestamp edited after");
  const noHash = { _type: "timestamp", version: 12, meta: { "snapshot.json": { version: 4 } } };
  assert.match(decide(meta(noHash, [TIMESTAMP_KEY])).reason, /no sha256/, "a timestamp without the snapshot's hash");
});

test("signatures are checked over canonical JSON exactly as papote-publish signs it", () => {
  // A timestamp papote-publish signed in the release test's repository (its test key; public metadata).
  const real = {
    signed: { _type: "timestamp", spec_version: "1.0.0", version: 2, expires: "2026-12-22T14:12:28.612785400Z", meta: { "snapshot.json": { length: 620, hashes: { sha256: "927c4c0dadb2c3393cac1ce66d8d4a78d1cfe8b1b5a9338a4d8332735bc3c87a" }, version: 2 } } },
    signatures: [{ keyid: "9d49fbc53171d536c4bb097d43d66ba29aab36d9c9284654209d49ac89a8a602", sig: "28562e2aba0a594983403f1b98093f4f01b561e00ece56c3538949287fa68c796f3720aebd9d332474f2251d8b4bc86f463e8909312f2fdd0b8306fb73edf20a" }],
  };
  const root = {
    keys: { "9d49fbc53171d536c4bb097d43d66ba29aab36d9c9284654209d49ac89a8a602": { keytype: "ed25519", keyval: { public: "94c807904f2c5227483c099f06fa9ad36decbc955f4df40b5f42dc5bc4fa80b4" } } },
    roles: { timestamp: { keyids: ["9d49fbc53171d536c4bb097d43d66ba29aab36d9c9284654209d49ac89a8a602"], threshold: 1 } },
  };
  assert.ok(signedByRole(real, root, "timestamp"));
  assert.ok(!signedByRole(real, root, "snapshot"), "a role the root does not give that key");
  assert.ok(!signedByRole({ ...real, signed: { ...real.signed, version: 3 } }, root, "timestamp"));
  assert.ok(!signedByRole(real, { ...root, roles: { timestamp: { keyids: root.roles.timestamp.keyids, threshold: 2 } } }, "timestamp"), "one signature under a threshold of two");
  assert.ok(!signedByRole({ ...real, signatures: [real.signatures[0], real.signatures[0]] }, { ...root, roles: { timestamp: { keyids: root.roles.timestamp.keyids, threshold: 2 } } }, "timestamp"), "the same key twice counts once");
  assert.equal(canonicalJson({ b: [1, "a\"\\\n"], a: null, é: true }), '{"a":null,"b":[1,"a\\"\\\\\n"],"é":true}');
  assert.throws(() => canonicalJson({ x: 1.5 }), /integers only/);
});

test("adoptTimestamp takes the workflow's newer timestamp, and nothing older, unsigned or absent", () =>
  inTemp((dir) => {
    const snapshot = meta({ _type: "snapshot", version: 4 });
    const body = (/** @type {number} */ v) => ({ _type: "timestamp", version: v, meta: { "snapshot.json": { version: 4, hashes: { sha256: sha256(snapshot) } } } });
    const ts = (/** @type {number} */ v) => meta(body(v), [TIMESTAMP_KEY]);
    const file = path.join(dir, "metadata", "timestamp.json");
    fs.mkdirSync(path.join(dir, "metadata"));
    fs.writeFileSync(path.join(dir, "metadata", "1.root.json"), JSON.stringify({ signatures: [], signed: ROOT }));
    fs.writeFileSync(path.join(dir, "metadata", "snapshot.json"), snapshot);
    fs.writeFileSync(file, ts(10));
    quietly(() => adoptTimestamp(dir, ts(11), "the clone"));
    assert.deepEqual(fs.readFileSync(file), ts(11), "adopted");
    adoptTimestamp(dir, ts(9), "the clone");
    assert.deepEqual(fs.readFileSync(file), ts(11), "an older one is not taken");
    adoptTimestamp(dir, null, "the clone");
    assert.deepEqual(fs.readFileSync(file), ts(11), "nothing published yet");
    assert.throws(() => adoptTimestamp(dir, meta(body(1e9)), "the clone"), /the clone: .*not signed by the repository's timestamp key.*Nothing was changed/);
    assert.deepEqual(fs.readFileSync(file), ts(11), "a planted one is not taken");
  }));

/** A repository folder whose newest root is `root`, numbered `n`. @param {string} dir @param {object} root @param {number} [n] */
function repoWithRoot(dir, root, n = 1) {
  const repo = path.join(dir, "repo");
  fs.mkdirSync(path.join(repo, "metadata"), { recursive: true });
  fs.writeFileSync(path.join(repo, "metadata", `${n}.root.json`), JSON.stringify({ signatures: [], signed: root }));
  return repo;
}

test("the timestamp key passes; the other roles' keys, a stranger's key and a non-key are refused", () =>
  inTemp((dir) => {
    const keys = { root: roleKey(), targets: roleKey(), snapshot: roleKey(), timestamp: roleKey() };
    const repo = repoWithRoot(dir, rootOf(keys));
    const put = (/** @type {string} */ name, /** @type {string | Buffer} */ bytes) => {
      fs.writeFileSync(path.join(dir, name), bytes);
      return path.join(dir, name);
    };
    assert.equal(checkTimestampKey(repo, put("timestamp.der", keys.timestamp.der)), keys.timestamp.keyid);
    assert.equal(checkTimestampKey(repo, put("timestamp.pem", keys.timestamp.pem)), keys.timestamp.keyid, "a PEM key is read too");
    for (const role of ["root", "targets", "snapshot"]) {
      const der = keys[/** @type {"root" | "targets" | "snapshot"} */ (role)].der;
      assert.throws(() => checkTimestampKey(repo, put(`${role}.der`, der)), new RegExp(`is the ${role} key.*Refused`));
    }
    assert.throws(() => checkTimestampKey(repo, put("stranger.der", roleKey().der)), /not a key of the repository's root/);
    assert.throws(() => checkTimestampKey(repo, put("junk.der", "not a key")), /is not a private key/);
    const ec = crypto.generateKeyPairSync("ec", { namedCurve: "P-256" }).privateKey.export({ format: "der", type: "pkcs8" });
    assert.throws(() => checkTimestampKey(repo, put("ec.der", ec)), /not an Ed25519 key/);
  }));

test("a key shared by the timestamp role and another is refused, and the newest root decides", () =>
  inTemp((dir) => {
    const shared = roleKey();
    const repo = repoWithRoot(dir, rootOf({ snapshot: shared, timestamp: shared }));
    fs.writeFileSync(path.join(dir, "shared.der"), shared.der);
    assert.throws(() => checkTimestampKey(repo, path.join(dir, "shared.der")), /is the snapshot key/);
    const rotated = roleKey();
    repoWithRoot(dir, rootOf({ snapshot: shared, timestamp: rotated }, 2), 2);
    fs.writeFileSync(path.join(dir, "rotated.der"), rotated.der);
    assert.equal(checkTimestampKey(repo, path.join(dir, "rotated.der")), rotated.keyid);
  }));
