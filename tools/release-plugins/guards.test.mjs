import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, parse } from "node:path";
import { test } from "node:test";
import { ReleaseError } from "../release-common/common.mjs";
import { MARKER, checkKeyPaths, checkOutDir, keyPath } from "./guards.mjs";

/** @param {(dir: string) => void} body */
function inTemp(body) {
  const dir = mkdtempSync(join(tmpdir(), "guards-"));
  try {
    body(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

test("a key outside the checkout is accepted, one inside it or missing is refused", () => {
  inTemp((dir) => {
    const checkout = join(dir, "checkout");
    mkdirSync(checkout);
    const inside = join(checkout, "k.der");
    const outside = join(dir, "k.der");
    writeFileSync(inside, "x");
    writeFileSync(outside, "x");
    assert.equal(keyPath({ K: outside }, "K", checkout), outside);
    assert.equal(keyPath({}, "K", checkout), undefined);
    assert.throws(() => keyPath({ K: inside }, "K", checkout), ReleaseError);
    assert.throws(() => keyPath({ K: join(dir, "none") }, "K", checkout), /existing key file/);
  });
});

test("a key folder named like the checkout's prefix is not inside it", () => {
  inTemp((dir) => {
    const checkout = join(dir, "repo");
    mkdirSync(checkout);
    mkdirSync(join(dir, "repo-keys"));
    const key = join(dir, "repo-keys", "k.der");
    writeFileSync(key, "x");
    assert.equal(keyPath({ K: key }, "K", checkout), key);
  });
});

test("every key variable is checked before a build", () => {
  inTemp((dir) => {
    const checkout = join(dir, "checkout");
    mkdirSync(checkout);
    const inside = join(checkout, "k.der");
    writeFileSync(inside, "x");
    assert.doesNotThrow(() => checkKeyPaths({}, checkout));
    assert.throws(() => checkKeyPaths({ PAPOTE_TUF_SNAPSHOT_KEY: inside }, checkout), /PAPOTE_TUF_SNAPSHOT_KEY is inside the checkout/);
  });
});

test("--out refuses a drive root, the checkout, the home folder and what holds them", () => {
  inTemp((dir) => {
    const checkout = join(dir, "work", "checkout");
    const home = join(dir, "home");
    mkdirSync(checkout, { recursive: true });
    mkdirSync(home);
    const where = { checkout, home };
    assert.throws(() => checkOutDir(parse(dir).root, where), /drive root/);
    assert.throws(() => checkOutDir(checkout, where), /checkout/);
    assert.throws(() => checkOutDir(join(dir, "work"), where), /checkout/);
    assert.throws(() => checkOutDir(home, where), /home folder/);
    assert.throws(() => checkOutDir(dir, where), ReleaseError);
  });
});

test("--out accepts a new or empty folder, a marked one and the owned default; refuses another non-empty one", () => {
  inTemp((dir) => {
    const where = { checkout: join(dir, "checkout"), home: join(dir, "home"), owned: join(dir, "owned") };
    assert.doesNotThrow(() => checkOutDir(join(dir, "new"), where));
    const empty = join(dir, "empty");
    mkdirSync(empty);
    assert.doesNotThrow(() => checkOutDir(empty, where));
    const full = join(dir, "full");
    mkdirSync(full);
    writeFileSync(join(full, "precious.txt"), "x");
    assert.throws(() => checkOutDir(full, where), new RegExp(`no ${MARKER}`));
    writeFileSync(join(full, MARKER), "");
    assert.doesNotThrow(() => checkOutDir(full, where));
    mkdirSync(where.owned);
    writeFileSync(join(where.owned, "old.txt"), "x");
    assert.doesNotThrow(() => checkOutDir(where.owned, where));
    writeFileSync(join(dir, "file"), "x");
    assert.throws(() => checkOutDir(join(dir, "file"), where), /not a folder/);
  });
});
