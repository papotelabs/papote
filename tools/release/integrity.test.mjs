// Run with `node --test tools/release/integrity.test.mjs`. The installer that goes to GitHub must be
// the one TUF signed, and a published version is never built again. No key, network or sleep.

import assert from "node:assert/strict";
import crypto from "node:crypto";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { installerName } from "../release-common/common.mjs";
import { checkAgainstTargets, refuseIfPublished } from "./integrity.mjs";

const V = "1.2.3";
const digest = (/** @type {string} */ algo, /** @type {Buffer} */ b) => crypto.createHash(algo).update(b).digest("hex");

/**
 * A repository whose targets.json signs `bytes` for V's installer, and the matching asset.
 * @param {string} dir @param {Buffer} signedBytes @param {Buffer} shipped
 */
function setup(dir, signedBytes, shipped) {
  const repo = path.join(dir, "repo");
  fs.mkdirSync(path.join(repo, "metadata"), { recursive: true });
  const name = installerName(V);
  const targets = { [`papote/${V}/${name}`]: { length: signedBytes.length, hashes: { sha256: digest("sha256", signedBytes), sha512: digest("sha512", signedBytes) }, custom: {} } };
  fs.writeFileSync(path.join(repo, "metadata", "targets.json"), JSON.stringify({ signed: { targets } }));
  const file = path.join(dir, name);
  fs.writeFileSync(file, shipped);
  return { repo, assets: [{ name, file, size: shipped.length, sha256: digest("sha256", shipped) }] };
}

/** @param {(dir: string) => void} use */
function inTemp(use) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-integrity-"));
  try {
    use(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

test("the installer TUF signed is accepted", () => {
  inTemp((dir) => {
    const { repo, assets } = setup(dir, Buffer.from("signed installer"), Buffer.from("signed installer"));
    checkAgainstTargets(repo, V, assets);
  });
});

test("a rebuilt installer of the same length is refused on its hash", () => {
  inTemp((dir) => {
    const { repo, assets } = setup(dir, Buffer.from("signed installer"), Buffer.from("rebuilt installeR".slice(0, 16)));
    assert.throws(() => checkAgainstTargets(repo, V, assets), /differs from the one TUF signed \(sha256\)/);
  });
});

test("an installer of another length is refused on its length", () => {
  inTemp((dir) => {
    const { repo, assets } = setup(dir, Buffer.from("signed installer"), Buffer.from("longer rebuilt installer"));
    assert.throws(() => checkAgainstTargets(repo, V, assets), /differs from the one TUF signed \(\d+ bytes, signed 16\)/);
  });
});

test("a sha512 mismatch is refused even when length and sha256 agree", () => {
  inTemp((dir) => {
    const { repo, assets } = setup(dir, Buffer.from("signed installer"), Buffer.from("signed installer"));
    const p = path.join(repo, "metadata", "targets.json");
    const doc = JSON.parse(fs.readFileSync(p, "utf8"));
    doc.signed.targets[`papote/${V}/${installerName(V)}`].hashes.sha512 = "0".repeat(128);
    fs.writeFileSync(p, JSON.stringify(doc));
    assert.throws(() => checkAgainstTargets(repo, V, assets), /\(sha512\)/);
  });
});

test("an installer missing from targets.json is refused", () => {
  inTemp((dir) => {
    const { repo, assets } = setup(dir, Buffer.from("x"), Buffer.from("x"));
    assert.throws(() => checkAgainstTargets(repo, "9.9.9", [{ ...assets[0], name: installerName("9.9.9") }]), /not in the signed targets\.json/);
  });
});

test("build refuses a version already published, and takes a new one", () => {
  inTemp((dir) => {
    const { repo } = setup(dir, Buffer.from("x"), Buffer.from("x"));
    assert.throws(() => refuseIfPublished(repo, V), /already published/);
    refuseIfPublished(repo, "1.2.4");
    refuseIfPublished(path.join(dir, "empty"), V); // no targets.json yet: first release
  });
});
