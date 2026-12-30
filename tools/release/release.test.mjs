// Run with `node --test tools/release/*.test.mjs`.
// The parts of the production release that need no key: settings, key checks, the minisign
// check, the password prompt, status and publish's helpers.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { PassThrough } from "node:stream";
import { test } from "node:test";
import { ReleaseError, checkout, refuseUnknown } from "../release-common/common.mjs";
import { samePublicKey, verifyMinisign } from "../release-common/keys.mjs";
import { tauriCli } from "../release-common/tauri-build.mjs";
import { checkUpdateKey } from "./build.mjs";
import { askHidden, updateKeyPassword } from "./password.mjs";
import { DEFAULT_PAGES_DIR, releaseRepositories, settings, tufKeys, updateKey, windowsPath } from "./paths.mjs";
import { packageAction, packageOf, publishState } from "./release.mjs";
import { compareVersions, roleLines, statusLines } from "./status.mjs";

/** A fresh temporary folder, removed after `use`. @param {(dir: string) => unknown} use */
async function inTemp(use) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-release-"));
  try {
    return await use(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

test("settings default to the local folder, the Pages clone beside the checkout, and no keys' folder", () => {
  const s = settings([], { LOCALAPPDATA: "C:\\L" });
  assert.equal(s.root, path.resolve("C:\\L\\papote-release"));
  assert.equal(s.repoDir, path.join(s.root, "repo"));
  assert.equal(s.keysDir, null);
  assert.equal(s.pagesDir, path.resolve(DEFAULT_PAGES_DIR));
  assert.throws(() => tufKeys(s, {}), /no keys' folder: set PAPOTE_TUF_ROOT_KEY or --keys <dir>/);
  assert.throws(() => updateKey(s, {}), /no keys' folder: set TAURI_SIGNING_PRIVATE_KEY/);
  const o = settings(["--keys", "D:\\k"], { PAPOTE_RELEASE_DIR: "D:\\r", PAPOTE_RELEASE_PAGES: "D:\\pages" });
  assert.deepEqual([o.root, o.keysDir, o.pagesDir], [path.resolve("D:\\r"), path.resolve("D:\\k"), path.resolve("D:\\pages")]);
});

test("settings refuse a release or a Pages clone inside the checkout, or one inside the other", () => {
  assert.throws(() => settings([], { PAPOTE_RELEASE_DIR: path.join(checkout, "rel") }), /inside the checkout/);
  assert.throws(() => settings([], { PAPOTE_RELEASE_PAGES: path.join(checkout, "pages") }), /PAPOTE_RELEASE_PAGES .* outside the checkout/);
  assert.throws(() => settings([], { PAPOTE_RELEASE_DIR: "D:\\r", PAPOTE_RELEASE_PAGES: "D:\\r\\repo" }), /must be a folder of its own/);
  assert.throws(() => settings([], { PAPOTE_RELEASE_DIR: "D:\\p\\release", PAPOTE_RELEASE_PAGES: "D:\\p" }), /must be a folder of its own/);
  assert.throws(() => settings(["--keys"], {}), /needs a value/);
});

test("the TUF keys come from the keys' folder or a variable, and a missing one is named", () =>
  inTemp((dir) => {
    const s = settings(["--keys", dir], { PAPOTE_RELEASE_DIR: path.join(dir, "release") });
    assert.throws(() => tufKeys(s, {}), /the root key: no key file at .*tuf-root\.der \(set PAPOTE_TUF_ROOT_KEY or --keys <dir>\)/);
    for (const r of ["root", "targets", "snapshot", "timestamp"]) fs.writeFileSync(path.join(dir, `tuf-${r}.der`), "");
    const other = path.join(dir, "elsewhere.der");
    fs.writeFileSync(other, "");
    const k = tufKeys(s, { PAPOTE_TUF_SNAPSHOT_KEY: other });
    assert.equal(k.root, path.join(dir, "tuf-root.der"));
    assert.equal(k.snapshot, other);
    assert.deepEqual(Object.keys(tufKeys(s, {}, ["timestamp"])), ["timestamp"]);
  }));

test("a key inside the checkout or the repository is refused", () =>
  inTemp((dir) => {
    const s = settings(["--keys", dir], { PAPOTE_RELEASE_DIR: dir });
    fs.mkdirSync(path.join(dir, "repo"));
    fs.writeFileSync(path.join(dir, "repo", "k.der"), "");
    assert.throws(() => tufKeys(s, { PAPOTE_TUF_ROOT_KEY: path.join(dir, "repo", "k.der") }, ["root"]), /inside the release repository/);
    assert.throws(() => tufKeys(s, { PAPOTE_TUF_ROOT_KEY: path.join(checkout, "Cargo.toml") }, ["root"]), /inside the checkout/);
  }));

test("the update key is a path with its .pub beside it; key contents are refused", () =>
  inTemp((dir) => {
    const s = settings(["--keys", dir], { PAPOTE_RELEASE_DIR: path.join(dir, "r") });
    assert.throws(() => updateKey(s, {}), /papote-update\.key/);
    fs.writeFileSync(path.join(dir, "papote-update.key"), "");
    assert.deepEqual(updateKey(s, {}), { key: path.join(dir, "papote-update.key"), pub: path.join(dir, "papote-update.key.pub") });
    assert.throws(() => updateKey(s, { TAURI_SIGNING_PRIVATE_KEY: "dW50cnVzdGVk".repeat(20) }), /holds a key, not a path/);
    const k = path.join(dir, "papote-update.key");
    assert.throws(() => updateKey(s, { PAPOTE_UPDATE_PUBKEY: k }), /names the private key/);
  }));

test("the release addresses are the shipped list of https addresses", () => {
  const list = releaseRepositories();
  assert.ok(list.length > 0 && list.every((u) => u.startsWith("https://") && !u.endsWith("/")), list.join(", "));
});

/** A minisign key pair and signer in Tauri's format (base64 of the .pub / .sig text). */
function minisign() {
  const { publicKey, privateKey } = crypto.generateKeyPairSync("ed25519");
  const id = crypto.randomBytes(8);
  const raw = Buffer.from(/** @type {string} */ (publicKey.export({ format: "jwk" }).x), "base64url");
  const pub = Buffer.from(`untrusted comment: minisign public key: X\n${Buffer.concat([Buffer.from("Ed"), id, raw]).toString("base64")}\n`).toString("base64");
  const sign = (/** @type {Buffer} */ data, comment = "timestamp:1\tfile:f\tversion:0.1.0", alg = "ED") => {
    const msg = alg === "ED" ? crypto.createHash("blake2b512").update(data).digest() : data;
    const s = crypto.sign(null, msg, privateKey);
    const global = crypto.sign(null, Buffer.concat([s, Buffer.from(comment)]), privateKey);
    const text = `untrusted comment: signature from tauri secret key\n${Buffer.concat([Buffer.from(alg), id, s]).toString("base64")}\ntrusted comment: ${comment}\n${global.toString("base64")}\n`;
    return Buffer.from(text).toString("base64");
  };
  return { pub, sign };
}

test("a minisign signature verifies against its key only, trusted comment included", () => {
  const a = minisign();
  const b = minisign();
  const data = Buffer.from("installer bytes");
  assert.equal(verifyMinisign(data, a.sign(data), a.pub), "timestamp:1\tfile:f\tversion:0.1.0");
  assert.equal(verifyMinisign(data, a.sign(data, "c", "Ed"), a.pub), "c");
  assert.match(verifyMinisign(Buffer.from("other"), a.sign(data), a.pub), /^invalid: the signature does not match/);
  assert.match(verifyMinisign(data, b.sign(data), a.pub), /^invalid: signed by another key/);
  const forged = Buffer.from(Buffer.from(a.sign(data), "base64").toString().replace("version:0.1.0", "version:9.9.9")).toString("base64");
  assert.match(verifyMinisign(data, forged, a.pub), /^invalid: the trusted comment/);
  assert.match(verifyMinisign(data, "garbage", a.pub), /^invalid: /);
  assert.ok(samePublicKey(a.pub, `${a.pub}\n`));
  assert.ok(!samePublicKey(a.pub, b.pub));
  assert.ok(!samePublicKey("", ""));
});

/** A stream that passes for a terminal. */
function fakeTty() {
  const input = /** @type {any} */ (new PassThrough());
  input.isTTY = true;
  input.raw = [];
  input.setRawMode = (/** @type {boolean} */ on) => input.raw.push(on);
  const output = new PassThrough();
  let shown = "";
  output.on("data", (c) => (shown += c));
  return { input, output, shown: () => shown };
}

test("the password prompt echoes nothing, erases on Backspace and restores the terminal", async () => {
  const t = fakeTty();
  const answer = askHidden("pw: ", t.input, t.output);
  t.input.write("sec\u007fcr");
  t.input.write("et\r");
  assert.equal(await answer, "secret");
  assert.equal(t.shown(), "pw: \n");
  assert.deepEqual(t.input.raw, [true, false]);
  const c = fakeTty();
  const cancelled = askHidden("pw: ", c.input, c.output);
  c.input.write("ab\u0003");
  await assert.rejects(cancelled, /cancelled/);
});

test("the password comes from the variable, even empty; without a terminal the refusal says how", async () => {
  assert.equal(await updateKeyPassword({ TAURI_SIGNING_PRIVATE_KEY_PASSWORD: "" }), "");
  const notTty = /** @type {any} */ (new PassThrough());
  await assert.rejects(updateKeyPassword({}, notTty, new PassThrough()), /winpty/);
});

test("refuseUnknown accepts known options and flags only", () => {
  refuseUnknown(["--only", "snapshot", "--no-upload"], { options: ["only"], flags: ["no-upload"] });
  assert.throws(() => refuseUnknown(["--onyl", "snapshot"], { options: ["only"] }), /unknown argument --onyl/);
  assert.throws(() => refuseUnknown(["stray"], {}), /unknown argument stray/);
});

test("status says what is due, and that an empty folder needs init", () =>
  inTemp((dir) => {
    const now = new Date("2026-12-04T00:00:00Z");
    const lines = roleLines(
      [
        { role: "root", version: 1, expires: "2029-12-01T00:00:00Z" },
        { role: "targets", version: 3, expires: "2026-12-20T00:00:00Z" },
        { role: "snapshot", version: 3, expires: "2027-01-01T00:00:00Z" },
        { role: "timestamp", version: 9, expires: "2026-12-03T00:00:00Z" },
      ],
      now,
    );
    assert.doesNotMatch(lines[0], /due/);
    assert.match(lines[1], /16 day\(s\) left\).*full refresh/);
    assert.doesNotMatch(lines[2], /due/);
    assert.match(lines[3], /EXPIRED 1 day\(s\) ago\).*refresh --only timestamp/);
    const s = settings([], { PAPOTE_RELEASE_DIR: dir });
    assert.match(statusLines(s, now).at(-1) ?? "", /No release repository .* run `node tools\/release\/release\.mjs init`/);
  }));

test("status reads a repository's roles, releases, plugins and feeds", () =>
  inTemp((dir) => {
    const s = settings([], { PAPOTE_RELEASE_DIR: dir });
    const meta = path.join(s.repoDir, "metadata");
    fs.mkdirSync(meta, { recursive: true });
    const put = (/** @type {string} */ f, /** @type {object} */ signed) => fs.writeFileSync(path.join(meta, f), JSON.stringify({ signed }));
    put("1.root.json", { version: 1, expires: "2029-12-04T00:00:00Z" });
    put("snapshot.json", { version: 2, expires: "2027-01-03T00:00:00Z" });
    put("timestamp.json", { version: 5, expires: "2026-12-11T00:00:00Z" });
    put("targets.json", {
      version: 2,
      expires: "2027-12-04T00:00:00Z",
      targets: {
        "papote/0.1.0/Papote_0.1.0_x64-setup.exe": { length: 1, custom: { channel: "stable" } },
        "papote/0.1.0/Papote_0.1.0_x64-setup.exe.sig": { length: 1, custom: { channel: "stable" } },
        "plugins/git/1.0.0/git-1.0.0.zip": { length: 1, custom: { channel: "stable" } },
        "plugins/git/1.0.0/logo.svg": { length: 1, custom: {} },
      },
    });
    fs.mkdirSync(path.join(s.repoDir, "updater", "stable"), { recursive: true });
    fs.writeFileSync(path.join(s.repoDir, "updater", "stable", "latest.json"), JSON.stringify({ version: "0.1.0" }));
    const text = statusLines(s, new Date("2026-12-04T00:00:00Z")).join("\n");
    assert.match(text, /timestamp v5 +expires 2026-12-11 \(7 day\(s\) left\)/);
    assert.match(text, /Papote releases: 0\.1\.0 \(stable\)\n/);
    assert.match(text, /Plugins: 1 \(git 1\.0\.0\)/);
    assert.match(text, /Feeds: stable 0\.1\.0/);
  }));

test("status names each plugin's highest version, whatever order the targets come in", () =>
  inTemp((dir) => {
    const s = settings([], { PAPOTE_RELEASE_DIR: dir });
    const meta = path.join(s.repoDir, "metadata");
    fs.mkdirSync(meta, { recursive: true });
    fs.writeFileSync(path.join(meta, "1.root.json"), JSON.stringify({ signed: { version: 1, expires: "2029-12-04T00:00:00Z" } }));
    const zip = (/** @type {string} */ id, /** @type {string} */ v) => [`plugins/${id}/${v}/${id}-${v}.zip`, { length: 1, custom: { channel: "stable" } }];
    fs.writeFileSync(
      path.join(meta, "targets.json"),
      JSON.stringify({
        signed: {
          version: 2,
          expires: "2027-12-04T00:00:00Z",
          targets: Object.fromEntries([zip("git", "0.1.1"), zip("git", "0.1.0"), zip("files", "0.9.0"), zip("files", "0.10.0")]),
        },
      }),
    );
    const text = statusLines(s, new Date("2026-12-04T00:00:00Z")).join("\n");
    assert.match(text, /Plugins: 2 \(git 0\.1\.1, files 0\.10\.0\)/);
  }));

test("versions are ordered part by part, as numbers", () => {
  assert.ok(compareVersions("0.10.0", "0.9.0") > 0);
  assert.ok(compareVersions("0.1.0", "0.1.1") < 0);
  assert.equal(compareVersions("1.0.0", "1.0.0"), 0);
});

test("a beta is below its plain version, and betas are ordered by their number", () => {
  const order = ["0.1.18", "0.2.0-beta.1", "0.2.0-beta.2", "0.2.0-beta.10", "0.2.0", "0.2.1", "0.2.1-beta.1"];
  const sorted = ["0.2.1", "0.2.0-beta.10", "0.1.18", "0.2.0", "0.2.0-beta.2", "0.2.0-beta.1"].sort(compareVersions);
  assert.deepEqual(sorted, order.slice(0, 6));
  for (let i = 0; i < order.length - 2; i++) assert.ok(compareVersions(order[i], order[i + 1]) < 0 && compareVersions(order[i + 1], order[i]) > 0, `${order[i]} < ${order[i + 1]}`);
  assert.ok(compareVersions("0.2.1-beta.1", "0.2.1") < 0);
  assert.ok(compareVersions("0.2.1-beta.1", "0.2.0") > 0);
  assert.equal(compareVersions("0.2.0-beta.3", "0.2.0-beta.3"), 0);
});

test("publish skips what is already published and tells a changed package apart", () =>
  inTemp((dir) => {
    const target = path.join(dir, "targets", "plugins", "git", "1.0.0");
    fs.mkdirSync(target, { recursive: true });
    fs.writeFileSync(path.join(target, "git-1.0.0.zip"), "A");
    const same = path.join(dir, "same.zip");
    const other = path.join(dir, "other.zip");
    fs.writeFileSync(same, "A");
    fs.writeFileSync(other, "B");
    assert.equal(publishState(dir, "plugins/git/1.0.0/git-1.0.0.zip", same), "same");
    assert.equal(publishState(dir, "plugins/git/1.0.0/git-1.0.0.zip", other), "differs");
    assert.equal(publishState(dir, "plugins/git/1.0.1/git-1.0.1.zip", other), "add");
    assert.deepEqual(packageOf("typescript-0.2.0.zip", ["type", "typescript"]), { id: "typescript", version: "0.2.0" });
    assert.throws(() => packageOf("demo-1.0.0.zip", ["git"]), ReleaseError);
  }));

test("publish finds a published plugin version by its id and version, whatever the zip's name", () =>
  inTemp((dir) => {
    const target = path.join(dir, "targets", "plugins", "git", "1.0.0");
    fs.mkdirSync(target, { recursive: true });
    fs.writeFileSync(path.join(target, "git-1.0.0.zip"), "A");
    const same = path.join(dir, "renamed.zip");
    const other = path.join(dir, "git-1.0.0-rebuilt.zip");
    fs.writeFileSync(same, "A");
    fs.writeFileSync(other, "B");
    assert.equal(packageAction(dir, "git", "1.0.0", same), "skip");
    assert.throws(() => packageAction(dir, "git", "1.0.0", other), /git 1\.0\.0 is already published as plugins\/git\/1\.0\.0\/git-1\.0\.0\.zip with other bytes/);
    assert.equal(packageAction(dir, "git", "1.0.1", other), "add");
  }));

test("the update key check signs with the password from the environment and verifies the pubkey", { skip: !fs.existsSync(tauriCli) && "needs the Tauri CLI (pnpm --dir shell install)", timeout: 60000 }, () =>
  inTemp((dir) => {
    const key = path.join(dir, "k.key");
    const made = spawnSync(process.execPath, [tauriCli, "signer", "generate", "--ci", "-w", key, "-p", "pw-for-test"], { encoding: "utf8" });
    assert.equal(made.status, 0, made.stderr);
    const pubkey = fs.readFileSync(`${key}.pub`, "utf8").trim();
    const scratch = path.join(dir, "scratch");
    checkUpdateKey(scratch, key, "pw-for-test", pubkey, {});
    assert.deepEqual(fs.readdirSync(scratch), []);
    assert.throws(() => checkUpdateKey(scratch, key, "wrong", pubkey, {}), /did not sign/);
    assert.throws(() => checkUpdateKey(scratch, key, "pw-for-test", minisign().pub, {}), /not the pair of tauri\.conf\.json's pubkey/);
    assert.deepEqual(fs.readdirSync(scratch), []);
  }));

test("windowsPath turns a Git Bash drive path into a Windows one, and refuses other Git Bash paths", () => {
  assert.equal(windowsPath("/c/projects/keys/release", "K", "win32"), "C:/projects/keys/release");
  assert.equal(windowsPath("/d", "K", "win32"), "D:/");
  assert.equal(windowsPath("C:/projects/keys", "K", "win32"), "C:/projects/keys");
  assert.equal(windowsPath("C:\keys", "K", "win32"), "C:\keys");
  assert.equal(windowsPath("//server/share", "K", "win32"), "//server/share");
  assert.throws(() => windowsPath("/tmp/keys", "PAPOTE_RELEASE_KEYS", "win32"), /PAPOTE_RELEASE_KEYS \/tmp\/keys is a Git Bash path.*cygpath -m \/tmp\/keys/);
  assert.equal(windowsPath("/tmp/keys", "K", "linux"), "/tmp/keys");
  if (process.platform === "win32") {
    assert.equal(settings([], { PAPOTE_RELEASE_KEYS: "/c/projects/keys/release" }).keysDir, path.resolve("C:/projects/keys/release"));
  }
});
