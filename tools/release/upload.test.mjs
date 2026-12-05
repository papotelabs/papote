// Run with `node --test tools/release/upload.test.mjs`. The upload's parts: the tar writer, the
// plan and its order, the server-side script (run here with this machine's sh and tar when
// Git Bash's tools are on PATH), and the timestamp kept in step with the server's.

import assert from "node:assert/strict";
import { spawn, spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { PassThrough } from "node:stream";
import { test } from "node:test";
import http from "node:http";
import { canonicalJson, sha256, signedByRole, syncTimestamp, timestampDecision } from "./metadata.mjs";
import { header, writeTar } from "./tar.mjs";
import { STAGE, applyScript, listCommand, localFiles, parseListing, uploadPlan } from "./upload.mjs";

const hasShell = ["sh", "tar", "sha256sum", "find", "xargs"].every((p) => spawnSync(p, ["--version"]).status === 0);

/** @param {(dir: string) => unknown} use */
async function inTemp(use) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-upload-"));
  try {
    return await use(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/** Reads a ustar archive back: name → contents. @param {Buffer} b */
function untar(b) {
  /** @type {Record<string, string>} */
  const out = {};
  let at = 0;
  while (at + 512 <= b.length && b[at] !== 0) {
    const h = b.subarray(at, at + 512);
    const str = (/** @type {number} */ o, /** @type {number} */ n) => h.toString("utf8", o, o + n).replace(/\0.*$/s, "");
    const sum = [...h].reduce((a, c, i) => a + (i >= 148 && i < 156 ? 32 : c), 0);
    assert.equal(parseInt(str(148, 8), 8), sum, "checksum");
    const size = parseInt(str(124, 12), 8);
    const name = [str(345, 155), str(0, 100)].filter(Boolean).join("/");
    out[name] = b.toString("utf8", at + 512, at + 512 + size);
    at += 512 + Math.ceil(size / 512) * 512;
  }
  return out;
}

/** The repository files a test uploads. @param {string} dir */
function fakeRepo(dir) {
  const files = {
    "metadata/1.root.json": "root",
    "metadata/targets.json": "targets",
    "metadata/snapshot.json": "snapshot",
    "metadata/timestamp.json": "timestamp",
    "targets/papote/0.1.0/Papote_0.1.0_x64-setup.exe": "x".repeat(1500),
    "targets/papote/0.1.0/Papote_0.1.0_x64-setup.exe.sig": "sig",
    [`targets/plugins/${"long-id-".repeat(8)}/0.1.0-${"pre.".repeat(6)}1/typescript-0.1.0.zip`]: "zip",
    "updater/stable/latest.json": "{}",
  };
  for (const [name, text] of Object.entries(files)) {
    fs.mkdirSync(path.dirname(path.join(dir, name)), { recursive: true });
    fs.writeFileSync(path.join(dir, name), text);
  }
  return files;
}

test("the tar holds each file whole, long names split into prefix and name", () =>
  inTemp(async (dir) => {
    const files = fakeRepo(dir);
    const out = new PassThrough();
    /** @type {Buffer[]} */
    const chunks = [];
    out.on("data", (c) => chunks.push(c));
    await writeTar(Object.keys(files).map((name) => ({ name, path: path.join(dir, name) })), out);
    const bytes = Buffer.concat(chunks);
    assert.equal(bytes.length % 512, 0);
    assert.deepEqual(untar(bytes), files);
  }));

test("a tar name that could escape or does not fit is refused", () => {
  for (const bad of ["../x", "a/../b", "/abs", "a b", "a'b", "-x/../y"]) assert.throws(() => header(bad, 0, 0), /refusing/, bad);
  assert.throws(() => header(`a/${"b".repeat(101)}`, 0, 0), /too long/);
});

test("the plan sends what differs, content first, metadata bottom-up, feeds last", () => {
  const local = new Map([
    ["updater/stable/latest.json", "f2"],
    ["metadata/timestamp.json", "t2"],
    ["metadata/snapshot.json", "s2"],
    ["metadata/targets.json", "g2"],
    ["metadata/2.root.json", "r2"],
    ["metadata/1.root.json", "r1"],
    ["targets/plugins/git/1.0.0/git-1.0.0.zip", "z"],
    ["targets/papote/0.1.0/Papote_0.1.0_x64-setup.exe", "i"],
  ]);
  const remote = new Map([
    ["metadata/1.root.json", "r1"],
    ["targets/plugins/git/1.0.0/git-1.0.0.zip", "z"],
    ["metadata/timestamp.json", "t1"],
    ["targets/old/only-here.zip", "o"],
  ]);
  const { send, extra } = uploadPlan(local, remote);
  assert.deepEqual(send, [
    "targets/papote/0.1.0/Papote_0.1.0_x64-setup.exe",
    "metadata/2.root.json",
    "metadata/targets.json",
    "metadata/snapshot.json",
    "metadata/timestamp.json",
    "updater/stable/latest.json",
  ]);
  assert.deepEqual(extra, ["targets/old/only-here.zip"]);
  assert.deepEqual(uploadPlan(local, new Map(local)).send, []);
});

test("the server's listing is parsed, and a strange line refused", () => {
  const h = "a".repeat(64);
  assert.deepEqual(parseListing(`${h}  ./metadata/timestamp.json\n${h} *./targets/x.zip\n`), new Map([["metadata/timestamp.json", h], ["targets/x.zip", h]]));
  assert.throws(() => parseListing("nonsense"), /unexpected line/);
  assert.throws(() => applyScript("/srv", ["metadata/x'; rm -rf /'"]), /refusing to upload/);
});

/** Git Bash has no flock: a no-op stands in when it is missing (the lock itself is the server's). */
const FLOCK_STUB = "command -v flock >/dev/null || flock() { :; }\n";

/**
 * Runs `script` with sh, `stdin` written to it; resolves to its output, after checking it exits `want`.
 * @param {string} script @param {(w: NodeJS.WritableStream) => Promise<void>} feed @param {number} [want]
 */
async function sh(script, feed, want = 0) {
  const child = spawn("sh", ["-c", FLOCK_STUB + script], { stdio: ["pipe", "pipe", "pipe"] });
  child.stderr.on("data", () => {});
  let out = "";
  child.stdout.on("data", (c) => (out += c));
  const code = new Promise((resolve) => child.on("close", resolve));
  try {
    await feed(child.stdin);
  } catch (e) {
    child.kill();
    throw e;
  }
  assert.equal(await code, want);
  return out;
}

/** A path as Git Bash's sh reads it. @param {string} p */
const posix = (p) => spawnSync("cygpath", ["-u", p], { encoding: "utf8" }).stdout?.trim() || p.replace(/\\/g, "/");

test("the server script unpacks into the staging folder, moves every file and leaves no stage", { skip: !hasShell && "needs sh, tar, sha256sum, find and xargs" }, () =>
  inTemp(async (dir) => {
    const repo = path.join(dir, "repo");
    const served = path.join(dir, "served");
    fs.mkdirSync(path.join(served, "targets", "old"), { recursive: true });
    fs.writeFileSync(path.join(served, "targets", "old", "keep.zip"), "kept");
    fs.writeFileSync(path.join(served, "metadata.txt"), "");
    const files = fakeRepo(repo);
    const remoteDir = posix(served);
    const end = async (/** @type {NodeJS.WritableStream} */ w) => void w.end();
    const before = parseListing(await sh(listCommand(remoteDir), end));
    const { send } = uploadPlan(localFiles(repo), before);
    assert.equal(send.length, Object.keys(files).length);
    await sh(applyScript(remoteDir, send), (w) => writeTar(send.map((n) => ({ name: n, path: path.join(repo, ...n.split("/")) })), w));
    for (const [name, text] of Object.entries(files)) assert.equal(fs.readFileSync(path.join(served, ...name.split("/")), "utf8"), text);
    assert.equal(fs.readFileSync(path.join(served, "targets", "old", "keep.zip"), "utf8"), "kept");
    assert.ok(!fs.existsSync(path.join(served, STAGE)));
    const after = parseListing(await sh(listCommand(remoteDir), end));
    assert.deepEqual(uploadPlan(localFiles(repo), after).send, []);
  }));

test("the server's listing of a missing folder fails", { skip: !hasShell && "needs sh" }, () => {
  const r = spawnSync("sh", ["-c", listCommand("/no/such/papote/folder")], { encoding: "utf8" });
  assert.equal(r.status, 3);
  assert.match(r.stderr, /no folder/);
});

/** An Ed25519 role key: its TUF key id, the root's entry for it, and a signer of metadata. */
function roleKey() {
  const { publicKey, privateKey } = crypto.generateKeyPairSync("ed25519");
  const hex = Buffer.from(/** @type {string} */ (publicKey.export({ format: "jwk" }).x), "base64url").toString("hex");
  const keyid = crypto.createHash("sha256").update(hex).digest("hex");
  const entry = { keytype: "ed25519", keyval: { public: hex }, scheme: "ed25519" };
  const sign = (/** @type {object} */ signed) => ({ keyid, sig: crypto.sign(null, Buffer.from(canonicalJson(signed)), privateKey).toString("hex") });
  return { keyid, entry, sign };
}

/** A root whose timestamp role is `timestamp`'s key and snapshot role `snapshot`'s. @param {ReturnType<typeof roleKey>} timestamp @param {ReturnType<typeof roleKey>} snapshot */
function rootOf(timestamp, snapshot) {
  return {
    _type: "root",
    version: 1,
    keys: { [timestamp.keyid]: timestamp.entry, [snapshot.keyid]: snapshot.entry },
    roles: { timestamp: { keyids: [timestamp.keyid], threshold: 1 }, snapshot: { keyids: [snapshot.keyid], threshold: 1 } },
  };
}

/** Metadata bytes, signed by `by` (none: unsigned). @param {object} signed @param {ReturnType<typeof roleKey>[]} [by] */
const meta = (signed, by = []) => Buffer.from(JSON.stringify({ signatures: by.map((k) => k.sign(signed)), signed }));

const TIMESTAMP_KEY = roleKey();
const SNAPSHOT_KEY = roleKey();
const ROOT = rootOf(TIMESTAMP_KEY, SNAPSHOT_KEY);

test("a newer server timestamp signed by the timestamp key and naming the local snapshot is adopted, any other kept or refused", () => {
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

  // Planted by someone who can write the server's folder but holds no timestamp key.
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

/** Serves `body` at /metadata/timestamp.json on 127.0.0.1; `use` gets the base URL. @param {Buffer | null} body @param {(base: string) => Promise<void>} use */
async function serving(body, use) {
  const server = http.createServer((req, res) => {
    if (body && req.url === "/metadata/timestamp.json") res.end(body);
    else res.writeHead(404).end();
  });
  await new Promise((resolve) => server.listen(0, "127.0.0.1", () => resolve(undefined)));
  const address = server.address();
  try {
    await use(`http://127.0.0.1:${typeof address === "object" && address ? address.port : 0}`);
  } finally {
    server.close();
  }
}

test("syncTimestamp adopts the job's newer timestamp and returns the hash upload must find under the lock", () =>
  inTemp(async (dir) => {
    const snapshot = meta({ _type: "snapshot", version: 4 });
    const ts = (/** @type {number} */ v) => meta({ _type: "timestamp", version: v, meta: { "snapshot.json": { version: 4, hashes: { sha256: sha256(snapshot) } } } }, [TIMESTAMP_KEY]);
    fs.mkdirSync(path.join(dir, "metadata"));
    fs.writeFileSync(path.join(dir, "metadata", "1.root.json"), JSON.stringify({ signatures: [], signed: ROOT }));
    fs.writeFileSync(path.join(dir, "metadata", "snapshot.json"), snapshot);
    fs.writeFileSync(path.join(dir, "metadata", "timestamp.json"), ts(10));
    const log = console.log;
    console.log = () => {};
    try {
      await serving(ts(11), async (base) => assert.equal(await syncTimestamp(dir, base), sha256(ts(11))));
      assert.deepEqual(fs.readFileSync(path.join(dir, "metadata", "timestamp.json")), ts(11), "adopted");
      await serving(ts(9), async (base) => assert.equal(await syncTimestamp(dir, base), sha256(ts(9))));
      assert.deepEqual(fs.readFileSync(path.join(dir, "metadata", "timestamp.json")), ts(11), "an older one is not taken");
      await serving(null, async (base) => assert.equal(await syncTimestamp(dir, base), null));
      const planted = meta({ _type: "timestamp", version: 1e9, meta: { "snapshot.json": { version: 4, hashes: { sha256: sha256(snapshot) } } } });
      await serving(planted, (base) => assert.rejects(syncTimestamp(dir, base), /not signed by the repository's timestamp key/));
      assert.deepEqual(fs.readFileSync(path.join(dir, "metadata", "timestamp.json")), ts(11), "a planted one is not taken");
    } finally {
      console.log = log;
    }
  }));

test("the server script moves the metadata only while the server still has the timestamp upload read", { skip: !hasShell && "needs sh, tar and sha256sum" }, () =>
  inTemp(async (dir) => {
    const repo = path.join(dir, "repo");
    const served = path.join(dir, "served");
    fakeRepo(repo);
    fs.mkdirSync(path.join(served, "metadata"), { recursive: true });
    fs.writeFileSync(path.join(served, "metadata", "timestamp.json"), "the job's");
    const names = uploadPlan(localFiles(repo), new Map()).send;
    const tar = (/** @type {NodeJS.WritableStream} */ w) => writeTar(names.map((n) => ({ name: n, path: path.join(repo, ...n.split("/")) })), w);
    const read = (/** @type {string} */ n) => fs.readFileSync(path.join(served, ...n.split("/")), "utf8");

    await sh(applyScript(posix(served), names, sha256("what upload read")), tar, 4);
    assert.equal(read("metadata/timestamp.json"), "the job's", "the job's newer timestamp is not rolled back");
    assert.ok(!fs.existsSync(path.join(served, "metadata", "snapshot.json")), "no metadata moved");
    assert.ok(!fs.existsSync(path.join(served, "updater")), "no feed moved");
    assert.equal(read("targets/papote/0.1.0/Papote_0.1.0_x64-setup.exe.sig"), "sig", "content may go first");

    await sh(applyScript(posix(served), names, sha256("the job's")), tar);
    assert.equal(read("metadata/timestamp.json"), "timestamp");
    assert.equal(read("updater/stable/latest.json"), "{}");
    fs.rmSync(path.join(served, "metadata", "timestamp.json"));
    await sh(applyScript(posix(served), names, null), tar);
    assert.equal(read("metadata/timestamp.json"), "timestamp", "null: the server had none");
  }));

test("the server script takes the job's lock on the metadata folder before moving metadata", () => {
  const script = applyScript("/srv/r", ["targets/a.zip", "metadata/timestamp.json"], "b".repeat(64));
  const lines = script.split("\n");
  const at = (/** @type {string} */ s) => lines.findIndex((l) => l.includes(s));
  assert.ok(at("m 'targets/a.zip'") < at("flock -w"), "content before the lock");
  assert.ok(at("flock -w") < at("sha256sum") && at("sha256sum") < at("m 'metadata/timestamp.json'"));
  assert.match(script, /exec 9<"\$M"/);
  assert.ok(!applyScript("/srv/r", ["targets/a.zip"], null).includes("sha256sum"), "no check when the timestamp is not sent");
  assert.throws(() => applyScript("/srv/r", ["metadata/timestamp.json"], "'; rm -rf /"), /not a sha256/);
});
