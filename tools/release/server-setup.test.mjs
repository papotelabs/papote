// Run with `node --test tools/release/server-setup.test.mjs`. The parts of server-setup that need
// no server: the timestamp key's check (with keys made here), the sources sent, the unit files
// and the scripts run over ssh (their syntax checked with this machine's sh when there is one).

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { header } from "./tar.mjs";
import { checkTimestampKey, latestRoot, raised, rustVersion, sourceFiles } from "./server-setup.mjs";
import { BIN, KEY_DIR, KEY_PATH, buildScript, keyScript, prepareScript, serviceUnit, sourcesScript, timerUnit, unitsScript } from "./server-units.mjs";

const hasSh = spawnSync("sh", ["-c", "exit 0"]).status === 0;

/** A fresh temporary folder, removed after `use`. @param {(dir: string) => unknown} use */
async function inTemp(use) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-server-setup-"));
  try {
    return await use(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/** An Ed25519 key: its PKCS#8 DER and its public key as hex, as a TUF root lists it. */
function ed25519() {
  const { privateKey, publicKey } = crypto.generateKeyPairSync("ed25519");
  const der = privateKey.export({ format: "der", type: "pkcs8" });
  const x = /** @type {string} */ (publicKey.export({ format: "jwk" }).x);
  return { der, hex: Buffer.from(x, "base64url").toString("hex") };
}

/**
 * A repository folder whose `N.root.json` gives each role of `roles` the key of that name in
 * `keys`; writes each key to `<dir>/<name>.der`.
 * @param {string} dir @param {Record<string, string>} roles role → key name @param {number} [n]
 */
function repoWith(dir, roles, n = 1) {
  /** @type {Record<string, { der: Buffer, hex: string }>} */
  const keys = {};
  for (const name of new Set(Object.values(roles))) keys[name] = ed25519();
  const id = (/** @type {string} */ name) => crypto.createHash("sha256").update(keys[name].hex).digest("hex");
  const root = {
    signed: {
      _type: "root",
      version: n,
      keys: Object.fromEntries(Object.keys(keys).map((name) => [id(name), { keytype: "ed25519", keyval: { public: keys[name].hex }, scheme: "ed25519" }])),
      roles: Object.fromEntries(Object.entries(roles).map(([role, name]) => [role, { keyids: [id(name)], threshold: 1 }])),
    },
  };
  fs.mkdirSync(path.join(dir, "repo", "metadata"), { recursive: true });
  fs.writeFileSync(path.join(dir, "repo", "metadata", `${n}.root.json`), JSON.stringify(root));
  for (const [name, k] of Object.entries(keys)) fs.writeFileSync(path.join(dir, `${name}.der`), k.der);
  return path.join(dir, "repo");
}

const FOUR = { root: "root", targets: "targets", snapshot: "snapshot", timestamp: "timestamp" };

test("the timestamp key is accepted and its bytes returned; the other roles' keys are refused", () =>
  inTemp((dir) => {
    const repo = repoWith(dir, FOUR);
    const ok = checkTimestampKey(repo, path.join(dir, "timestamp.der"));
    assert.deepEqual(ok.bytes, fs.readFileSync(path.join(dir, "timestamp.der")));
    assert.match(ok.keyId, /^[0-9a-f]{64}$/);
    for (const role of ["root", "targets", "snapshot"]) {
      assert.throws(() => checkTimestampKey(repo, path.join(dir, `${role}.der`)), new RegExp(`is the ${role} key.*Refused`));
    }
  }));

test("a key the root does not list, one shared with another role, and a non-key are refused", () =>
  inTemp((dir) => {
    const repo = repoWith(dir, FOUR);
    fs.writeFileSync(path.join(dir, "stranger.der"), ed25519().der);
    assert.throws(() => checkTimestampKey(repo, path.join(dir, "stranger.der")), /not a key of the repository's root/);
    fs.writeFileSync(path.join(dir, "junk.der"), "not a key");
    assert.throws(() => checkTimestampKey(repo, path.join(dir, "junk.der")), /is not a private key/);
    const { privateKey } = crypto.generateKeyPairSync("ec", { namedCurve: "P-256" });
    fs.writeFileSync(path.join(dir, "p256.der"), privateKey.export({ format: "der", type: "pkcs8" }));
    assert.throws(() => checkTimestampKey(repo, path.join(dir, "p256.der")), /not an Ed25519 key/);

    const shared = path.join(dir, "shared");
    fs.mkdirSync(shared);
    const repo2 = repoWith(shared, { root: "root", targets: "targets", snapshot: "both", timestamp: "both" });
    assert.throws(() => checkTimestampKey(repo2, path.join(shared, "both.der")), /is the snapshot key/);
  }));

test("the newest root decides, and a PEM key is read too", () =>
  inTemp((dir) => {
    const repo = repoWith(dir, FOUR, 1);
    const old = path.join(dir, "old-timestamp.der");
    fs.renameSync(path.join(dir, "timestamp.der"), old);
    repoWith(dir, FOUR, 2);
    assert.equal(latestRoot(repo).version, 2);
    assert.throws(() => checkTimestampKey(repo, old), /not a key of the repository's root/, "a rotated-out key");
    const pem = crypto.createPrivateKey({ key: fs.readFileSync(path.join(dir, "timestamp.der")), format: "der", type: "pkcs8" }).export({ format: "pem", type: "pkcs8" });
    fs.writeFileSync(path.join(dir, "timestamp.pem"), pem);
    assert.ok(checkTimestampKey(repo, path.join(dir, "timestamp.pem")).keyId);
  }));

test("the sources are the workspace from the working tree, each a name the tar takes", () => {
  const { names, label } = sourceFiles();
  for (const n of ["Cargo.toml", "Cargo.lock", "crates/papote-artifacts/Cargo.toml", "crates/papote-artifacts/src/main.rs", "crates/release-repositories.json"]) {
    assert.ok(names.includes(n), n);
  }
  assert.ok(names.every((n) => /^(Cargo\.(toml|lock)|\.cargo\/|crates\/)/.test(n) && !n.includes("/target/")), "only the workspace");
  for (const n of names) header(n, 0, 0);
  assert.match(label, /^[0-9a-f]{7,}/);
  assert.match(rustVersion(), /^\d+\.\d+(\.\d+)?$/);
});

test("the service runs the timestamp refresh as its own user, under the lock, with write access to the metadata only", () => {
  const unit = serviceUnit("/var/www/releases");
  const lines = unit.split("\n");
  assert.ok(lines.includes(`ExecStart=/usr/bin/flock /var/www/releases/metadata ${BIN} --repo /var/www/releases refresh --only timestamp --key ${KEY_PATH}`));
  for (const want of ["Type=oneshot", "User=papote-release", "ProtectSystem=strict", "ReadWritePaths=/var/www/releases/metadata", "NoNewPrivileges=yes", "PrivateTmp=yes", "PrivateNetwork=yes", "ProtectHome=yes", "CapabilityBoundingSet="]) {
    assert.ok(lines.includes(want), want);
  }
  assert.equal(lines.filter((l) => l.startsWith("ReadWritePaths=")).length, 1);
  const timer = timerUnit().split("\n");
  for (const want of ["OnCalendar=daily", "RandomizedDelaySec=1h", "Persistent=true", "WantedBy=timers.target"]) assert.ok(timer.includes(want), want);
});

test("the remote scripts are valid sh and carry no key", () => {
  const scripts = {
    prepare: prepareScript("/var/www/releases", "1.88"),
    sources: sourcesScript(),
    build: buildScript("1.88"),
    key: keyScript(48),
    units: unitsScript("/var/www/releases"),
  };
  if (hasSh) {
    for (const [name, script] of Object.entries(scripts)) {
      const r = spawnSync("sh", ["-n", "-c", script], { encoding: "utf8" });
      assert.equal(r.status, 0, `${name}: ${r.stderr}`);
    }
  }
  assert.match(scripts.prepare, /chmod g\+rwxs/);
  assert.match(scripts.prepare, /usermod -aG "\$U" "\$\(id -un\)"/);
  assert.match(scripts.prepare, new RegExp(`install -d -m 0700 -o "\\$U" -g "\\$U" '${KEY_DIR}'`));
  assert.match(scripts.build, /cargo \+'1\.88' build --locked --release -p papote-artifacts --bin papote-publish/);
  assert.match(scripts.key, /umask 077; cat >/);
  assert.ok(!/\/tmp\b/.test(scripts.key), "the key never goes through /tmp");
  assert.ok(scripts.units.includes(serviceUnit("/var/www/releases")) && scripts.units.includes(timerUnit()));
  assert.match(scripts.units, /systemctl enable --now papote-timestamp\.timer/);
  assert.match(scripts.units, /journalctl -u papote-timestamp\.service/);
});

test("a strange toolchain or key size is refused, and a raised timestamp is one with a higher version and later expiry", () => {
  assert.throws(() => buildScript("1.88'; rm -rf ~; '"), /not a version/);
  assert.throws(() => prepareScript("/var/www/releases", "stable"), /not a version/);
  assert.throws(() => keyScript(0), /bytes/);
  const before = { version: 3, expires: "2026-12-10T00:00:00Z" };
  assert.ok(raised(before, { version: 4, expires: "2026-12-11T00:00:00Z" }));
  assert.ok(!raised(before, { version: 3, expires: "2026-12-11T00:00:00Z" }));
  assert.ok(!raised(before, { version: 4, expires: "2026-12-10T00:00:00Z" }));
});
