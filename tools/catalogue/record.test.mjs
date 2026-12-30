// Run with `node --test tools/catalogue`.

import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { packageRecord, writeRecord } from "./record.mjs";

const entry = { id: "notes", repository: "https://github.com/acme/notes", commit: "a".repeat(40) };

test("the record names the plugin, its source and the zip's SHA-256", () => {
  const bytes = Buffer.from("zip bytes");
  assert.deepEqual(packageRecord(entry, { version: "1.2.3" }, bytes), {
    id: "notes",
    version: "1.2.3",
    repository: entry.repository,
    commit: entry.commit,
    sha256: createHash("sha256").update(bytes).digest("hex"),
    file: "notes-1.2.3.zip",
  });
});

test("writeRecord puts the JSON beside the zip", () => {
  const dir = mkdtempSync(join(tmpdir(), "catalogue-record-"));
  try {
    const zip = join(dir, "notes-1.2.3.zip");
    writeFileSync(zip, "abc");
    const file = writeRecord(entry, { version: "1.2.3" }, zip);
    assert.equal(file, join(dir, "notes-1.2.3.json"));
    const record = JSON.parse(readFileSync(file, "utf8"));
    assert.equal(record.sha256, createHash("sha256").update("abc").digest("hex"));
    assert.equal(record.commit, entry.commit);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
