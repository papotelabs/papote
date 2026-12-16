// Run with `node --test tools/release/cargo.test.mjs`. Where the release scripts find cargo: on
// PATH first, else in rustup's folder ($CARGO_HOME/bin, else ~/.cargo/bin), never a relative one.

import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { findCargo, putCargoOnPath, withFirstOnPath } from "../release-common/which.mjs";

const win = process.platform === "win32";
const exe = win ? "cargo.EXE" : "cargo";

/** A fresh temporary folder, removed after `use`. @param {(dir: string) => unknown} use */
function inTemp(use) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-cargo-"));
  try {
    return use(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/** A runnable file `cargo` in `dir`/bin; its path. @param {string} dir */
function fakeCargo(dir) {
  const bin = path.join(dir, "bin");
  fs.mkdirSync(bin, { recursive: true });
  const file = path.join(bin, exe);
  fs.writeFileSync(file, "");
  fs.chmodSync(file, 0o755);
  return file;
}

const base = win ? { PATHEXT: ".COM;.EXE;.BAT;.CMD" } : {};

test("PATH comes first", () => {
  inTemp((dir) => {
    const onPath = fakeCargo(path.join(dir, "path"));
    const home = fakeCargo(path.join(dir, "home", ".cargo"));
    assert.notEqual(onPath, home);
    assert.equal(findCargo({ ...base, PATH: path.dirname(onPath) }, process.platform, path.join(dir, "home")), onPath);
  });
});

test("off PATH: CARGO_HOME/bin, else ~/.cargo/bin", () => {
  inTemp((dir) => {
    const home = fakeCargo(path.join(dir, "home", ".cargo"));
    const env = { ...base, PATH: path.join(dir, "empty") };
    assert.equal(findCargo(env, process.platform, path.join(dir, "home")), home);
    const custom = fakeCargo(path.join(dir, "rust"));
    assert.equal(findCargo({ ...env, CARGO_HOME: path.join(dir, "rust") }, process.platform, path.join(dir, "home")), custom);
  });
});

test("nowhere, or a relative CARGO_HOME: none", () => {
  inTemp((dir) => {
    const env = { ...base, PATH: path.join(dir, "empty") };
    assert.equal(findCargo(env, process.platform, path.join(dir, "nobody")), undefined);
    fakeCargo(path.join(dir, "rel"));
    process.chdir(dir);
    try {
      assert.equal(findCargo({ ...env, CARGO_HOME: "rel" }, process.platform, path.join(dir, "nobody")), undefined);
    } finally {
      process.chdir(os.tmpdir());
    }
  });
});

test("putCargoOnPath adds rustup's folder only when PATH lacks cargo", () => {
  inTemp((dir) => {
    const home = path.join(dir, "home");
    const cargo = fakeCargo(path.join(home, ".cargo"));
    const empty = path.join(dir, "empty");
    const env = { ...base, PATH: empty };
    assert.equal(putCargoOnPath(env, process.platform, home), path.dirname(cargo));
    assert.equal(env.PATH, `${path.dirname(cargo)}${path.delimiter}${empty}`, "changed in place");
    assert.equal(findCargo(env, process.platform, path.join(dir, "nobody")), cargo, "now on PATH");
    // Already on PATH: left alone.
    const before = { ...env };
    assert.equal(putCargoOnPath(env, process.platform, home), undefined);
    assert.deepEqual(env, before);
    // Nowhere: left alone.
    const none = { ...base, PATH: empty };
    assert.equal(putCargoOnPath(none, process.platform, path.join(dir, "nobody")), undefined);
    assert.equal(none.PATH, empty);
  });
});

test("withFirstOnPath keeps Windows' own spelling of the key", () => {
  assert.deepEqual(withFirstOnPath({ Path: "C:\\a" }, "C:\\cargo", "win32"), { Path: "C:\\cargo;C:\\a" });
  assert.deepEqual(withFirstOnPath({}, "C:\\cargo", "win32"), { PATH: "C:\\cargo" });
  assert.deepEqual(withFirstOnPath({ PATH: "/usr/bin" }, "/home/a/.cargo/bin", "linux"), { PATH: "/home/a/.cargo/bin:/usr/bin" });
});
