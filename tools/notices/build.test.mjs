// Run with `node --test tools/notices/build.test.mjs`. The Lucide entry of the app's notices: its
// version comes from the shell's generated icon data (shell/scripts/lucide-icons.mjs).

import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { checkout } from "../release-common/common.mjs";
import { lucideVersion } from "./build.mjs";

test("the Lucide entry names the lucide-static version the shell's data was generated from", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "lucide-notice-"));
  try {
    const file = path.join(dir, "drawings.json");
    fs.writeFileSync(file, JSON.stringify({ version: "1.2.3", icons: {}, aliases: {} }));
    assert.equal(lucideVersion(file), "1.2.3 (lucide-static)");
    fs.writeFileSync(file, JSON.stringify({ icons: {} }));
    assert.throws(() => lucideVersion(file), /names no lucide-static version/);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
  assert.match(lucideVersion(path.join(checkout, "shell", "src", "ui", "lib", "lucide", "drawings.json")), /^\d+\.\d+\.\d+ \(lucide-static\)$/);
});
