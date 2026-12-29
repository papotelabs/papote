// Run with `node --test tools/catalogue`.

import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { packageFiles, readPackageFile, withNotices } from "../release-plugins/build.mjs";
import { packPapote } from "./build.mjs";
import { isOutside, loadCatalogue } from "./list.mjs";

/** The entry names of a zip's central directory, in order. @param {Buffer} bytes */
function zipNames(bytes) {
  const end = bytes.lastIndexOf(Buffer.from([0x50, 0x4b, 0x05, 0x06]));
  const names = [];
  let at = bytes.readUInt32LE(end + 16);
  for (let n = 0; n < bytes.readUInt16LE(end + 10); n++) {
    const length = bytes.readUInt16LE(at + 28);
    names.push(bytes.toString("utf8", at + 46, at + 46 + length));
    at += 46 + length + bytes.readUInt16LE(at + 30) + bytes.readUInt16LE(at + 32);
  }
  return names;
}

test("a Papote plugin is packed with every file its manifest names, as the release packs it", () => {
  const root = mkdtempSync(join(tmpdir(), "papote-catalogue-pack-"));
  try {
    const plugins = join(root, "plugins");
    const dir = join(plugins, "demo");
    mkdirSync(join(dir, "dist"), { recursive: true });
    mkdirSync(join(dir, "docs"), { recursive: true });
    mkdirSync(join(dir, "src"), { recursive: true });
    const manifest = { id: "demo", version: "1.2.0", guide: "GUIDE.md", logo: "logo.svg", description: "See ![shot](docs/shot.png)." };
    writeFileSync(join(dir, "plugin.json"), JSON.stringify(manifest));
    for (const [name, text] of [["dist/index.js", "x"], ["GUIDE.md", "# Guide"], ["logo.svg", "<svg/>"], ["docs/shot.png", "png"], ["src/index.ts", "not packed"]]) {
      writeFileSync(join(dir, name), text);
    }
    const notices = Buffer.from("notices");
    const out = join(root, "out");
    mkdirSync(out);
    const file = packPapote(plugins, "demo", notices, out);
    const release = withNotices(packageFiles(dir, manifest).map((name) => ({ name, data: readPackageFile(dir, name) })), notices).map((e) => e.name);
    assert.deepEqual(zipNames(readFileSync(file)), release);
    assert.ok(release.includes("GUIDE.md") && release.includes("logo.svg") && release.includes("docs/shot.png") && !release.includes("src/index.ts"), release.join());
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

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
