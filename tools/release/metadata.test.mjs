// Run with `node --test tools/release/metadata.test.mjs`. What `summary` shows of a rotated repository.

import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { summary } from "./metadata.mjs";

test("summary shows the newest root's version and expiry", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-meta-"));
  try {
    const meta = path.join(dir, "metadata");
    fs.mkdirSync(meta);
    const put = (/** @type {string} */ f, /** @type {number} */ version, /** @type {string} */ expires) =>
      fs.writeFileSync(path.join(meta, f), JSON.stringify({ signed: { version, expires } }));
    put("1.root.json", 1, "2029-12-04T00:00:00Z");
    assert.deepEqual(summary(dir).roles[0], { role: "root", version: 1, expires: "2029-12-04T00:00:00Z" });
    put("2.root.json", 2, "2030-01-01T00:00:00Z");
    put("10.root.json", 10, "2031-01-01T00:00:00Z");
    assert.deepEqual(summary(dir).roles[0], { role: "root", version: 10, expires: "2031-01-01T00:00:00Z" });
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});
