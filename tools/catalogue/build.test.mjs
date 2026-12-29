// Run with `node --test tools/catalogue`.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { isOutside, loadCatalogue } from "./list.mjs";

const build = join(dirname(fileURLToPath(import.meta.url)), "build.mjs");

/** @param {string[]} args */
const runBuild = (args) => spawnSync(process.execPath, [build, ...args], { encoding: "utf8" });

test("--outside-only refuses a Papote plugin before building anything", () => {
  const papote = loadCatalogue().find((e) => !isOutside(e));
  assert.ok(papote, "the catalogue lists a Papote plugin");
  const r = runBuild([papote.id, "--outside-only"]);
  assert.notEqual(r.status, 0);
  assert.match(r.stderr + r.stdout, /Papote plugin: --outside-only builds outside plugins only/);
});

test("an id that is not listed is refused with --outside-only too", () => {
  const r = runBuild(["no-such-plugin", "--outside-only"]);
  assert.notEqual(r.status, 0);
  assert.match(r.stderr + r.stdout, /not in the catalogue list/);
});
