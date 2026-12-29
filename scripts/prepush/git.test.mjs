import assert from "node:assert/strict";
import { mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { changedFiles, diffText } from "./git.mjs";

test("a failing git diff fails changedFiles and diffText instead of reading as no change", () => {
  const dir = mkdtempSync(join(tmpdir(), "prepush-git-"));
  try {
    const bogus = "0".repeat(40);
    assert.throws(() => changedFiles(dir, bogus), /git diff --name-status failed|git ls-files failed/u);
    assert.throws(() => diffText(dir, bogus), /git diff failed/u);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
