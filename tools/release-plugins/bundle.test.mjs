// Run with `node --test tools/release-plugins/bundle.test.mjs`.

import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { loadList } from "./list.mjs";
import { bundleProblems } from "./bundle.mjs";

/** A fake export holding the plugins `ids`. @param {string} dir @param {string[]} ids */
function exportOf(dir, ids) {
  mkdirSync(join(dir, "metadata"), { recursive: true });
  for (const f of ["1.root.json", "targets.json", "snapshot.json", "timestamp.json"]) writeFileSync(join(dir, "metadata", f), "{}");
  for (const id of ids) {
    const v = join(dir, "targets", "plugins", id, "1.0.0");
    mkdirSync(v, { recursive: true });
    writeFileSync(join(v, `${id}-1.0.0.zip`), "");
  }
  mkdirSync(join(dir, "targets", "plugins"), { recursive: true });
}

/** Runs `check` on a fresh folder. @param {(dir: string) => void} make */
function problemsOf(make) {
  const dir = mkdtempSync(join(tmpdir(), "papote-bundle-"));
  try {
    make(dir);
    return bundleProblems(dir);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

test("an export of exactly the listed plugins has no problem", () => {
  assert.deepEqual(problemsOf((d) => exportOf(d, loadList())), []);
});

test("a missing plugin, an extra one and a test plugin are each said", () => {
  const ids = loadList();
  const problems = problemsOf((d) => exportOf(d, [...ids.slice(1), "demo", "dice-faces", "notes"]));
  assert.deepEqual(problems, [
    `${ids[0]} is missing`,
    "demo is a test plugin and must not ship",
    "dice-faces is a test plugin and must not ship",
    "notes is not in the catalogue list's bundled plugins",
  ]);
});

test("a folder that is not a signed export, or not there, is refused", () => {
  assert.ok(problemsOf((d) => mkdirSync(join(d, "targets", "plugins"), { recursive: true })).some((p) => p.includes("not a signed export")));
  assert.deepEqual(bundleProblems(join(tmpdir(), "papote-no-such-bundle")).length, 1);
});
