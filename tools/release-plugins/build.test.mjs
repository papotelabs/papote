// Run with `node --test tools/release-plugins`.

import assert from "node:assert/strict";
import { inflateRawSync } from "node:zlib";
import { mkdirSync, mkdtempSync, rmSync, symlinkSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { isPackable, packageFiles, withNotices } from "./build.mjs";
import { NEVER, loadList, noticesDir, noticesFile } from "./list.mjs";
import { zip } from "./zip.mjs";

/** Reads a zip through its central directory, as any reader does. @param {Buffer} bytes */
function unzip(bytes) {
  const end = bytes.length - 22;
  assert.equal(bytes.readUInt32LE(end), 0x06054b50);
  const count = bytes.readUInt16LE(end + 10);
  let at = bytes.readUInt32LE(end + 16);
  /** @type {Record<string, string>} */
  const files = {};
  for (let i = 0; i < count; i++) {
    assert.equal(bytes.readUInt32LE(at), 0x02014b50);
    const packed = bytes.readUInt32LE(at + 20);
    const nameLength = bytes.readUInt16LE(at + 28);
    const local = bytes.readUInt32LE(at + 42);
    const name = bytes.toString("utf8", at + 46, at + 46 + nameLength);
    const start = local + 30 + bytes.readUInt16LE(local + 26) + bytes.readUInt16LE(local + 28);
    files[name] = inflateRawSync(bytes.subarray(start, start + packed)).toString("utf8");
    at += 46 + nameLength;
  }
  return files;
}

test("a zip reads back whole and is the same bytes every time", () => {
  const entries = [
    { name: "plugin.json", data: Buffer.from('{"id":"x"}') },
    { name: "dist/views/tab.js", data: Buffer.from("export {};\n".repeat(50)) },
    { name: "naïve.md", data: Buffer.from("") },
  ];
  const a = zip(entries);
  assert.deepEqual(unzip(a), { "plugin.json": '{"id":"x"}', "dist/views/tab.js": "export {};\n".repeat(50), "naïve.md": "" });
  assert.deepEqual(zip(entries), a);
});

test("a package holds plugin.json, dist and what the manifest names, nothing else", () => {
  const dir = mkdtempSync(join(tmpdir(), "papote-pack-"));
  try {
    for (const d of ["dist/backend", "backend/src", "node_modules/x", "screenshots", "agents"]) mkdirSync(join(dir, d), { recursive: true });
    const put = (/** @type {string} */ name) => writeFileSync(join(dir, name), name);
    for (const f of ["plugin.json", "dist/backend/p.wasm", "backend/src/lib.rs", "node_modules/x/i.js", "package.json", "GUIDE.md", "screenshots/a.png", "agents/w.md", "unnamed.txt"]) put(f);
    const manifest = {
      id: "p",
      guide: "GUIDE.md",
      about: "see ![a](screenshots/a.png) and [site](https://example.com/x)",
      backend: { component: "dist/backend/p.wasm" },
      agents: ["agents/w.md", "agents/missing.md", "../outside.md"],
    };
    assert.deepEqual(packageFiles(dir, manifest), ["GUIDE.md", "agents/w.md", "dist/backend/p.wasm", "plugin.json", "screenshots/a.png"]);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("a package carries the plugin's notices at its root, in name order, and refuses a second copy", () => {
  const entries = [
    { name: "README.md", data: Buffer.from("r") },
    { name: "dist/views/tab.js", data: Buffer.from("t") },
    { name: "plugin.json", data: Buffer.from("{}") },
  ];
  const packed = withNotices(entries, Buffer.from("THIRD-PARTY NOTICES: P\n"));
  assert.deepEqual(packed.map((e) => e.name), ["README.md", "THIRD-PARTY-NOTICES.txt", "dist/views/tab.js", "plugin.json"]);
  assert.equal(unzip(zip(packed))["THIRD-PARTY-NOTICES.txt"], "THIRD-PARTY NOTICES: P\n");
  assert.throws(() => withNotices([...entries, { name: "third-party-notices.txt", data: Buffer.from("") }], Buffer.from("")), /its own THIRD-PARTY-NOTICES\.txt/);
  assert.equal(noticesFile("diagrams", "0.1.9"), join(noticesDir, "diagrams-0.1.9.txt"));
});

/** Makes a link at `at` to `target` (a junction for a folder on Windows); false when the system refuses it. @param {string} target @param {string} at @param {"file" | "dir"} kind */
function link(target, at, kind) {
  try {
    symlinkSync(target, at, kind === "dir" && process.platform === "win32" ? "junction" : kind);
    return true;
  } catch {
    return false;
  }
}

test("a link is never packed: not a named file, not one under dist/, not a folder leading outside", (t) => {
  const root = mkdtempSync(join(tmpdir(), "papote-pack-links-"));
  try {
    const dir = join(root, "plugin");
    const outside = join(root, "home");
    for (const d of [join(dir, "dist", "views"), join(dir, "assets"), join(outside, ".ssh")]) mkdirSync(d, { recursive: true });
    writeFileSync(join(outside, ".ssh", "id_ed25519"), "PRIVATE KEY");
    for (const f of ["plugin.json", "dist/views/tab.js", "assets/real.png"]) writeFileSync(join(dir, f), f);
    const manifest = { id: "p", logo: "logo.png", icons: ["keys/id_ed25519", "assets/real.png"], dist: "dist/secret/id_ed25519" };

    // Folder links: a junction on Windows, which needs no privilege.
    assert.ok(link(join(outside, ".ssh"), join(dir, "keys"), "dir"), "a folder link can be made");
    assert.ok(link(join(outside, ".ssh"), join(dir, "dist", "secret"), "dir"));
    assert.deepEqual(packageFiles(dir, manifest), ["assets/real.png", "dist/views/tab.js", "plugin.json"]);
    assert.ok(!isPackable(dir, "keys/id_ed25519"), "a file reached through a folder link that leaves the plugin");

    // A whole dist/ that is a link.
    const other = join(root, "plugin2");
    mkdirSync(other);
    writeFileSync(join(other, "plugin.json"), "{}");
    assert.ok(link(join(outside, ".ssh"), join(other, "dist"), "dir"));
    assert.deepEqual(packageFiles(other, {}), ["plugin.json"]);

    // A file link needs a privilege on Windows (Developer Mode); skip that part without it.
    if (!link(join(outside, ".ssh", "id_ed25519"), join(dir, "logo.png"), "file")) return t.diagnostic("file symlinks not allowed here: the logo.png case is not run");
    assert.ok(link(join(dir, "assets", "real.png"), join(dir, "dist", "views", "inside.png"), "file"));
    assert.ok(!isPackable(dir, "logo.png"), "a file link to outside");
    assert.ok(!isPackable(dir, "dist/views/inside.png"), "a file link, even to a file inside");
    assert.deepEqual(packageFiles(dir, manifest), ["assets/real.png", "dist/views/tab.js", "plugin.json"]);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test("the list is the twenty-five, without the test plugins", () => {
  const ids = loadList();
  assert.equal(ids.length, 25);
  assert.ok(ids.includes("openai"));
  for (const never of NEVER) assert.ok(!ids.includes(never), never);
  assert.deepEqual(NEVER, ["demo", "dice-faces"]);
});

test("the release reads the bundled entries of the catalogue list, and refuses an invalid list", () => {
  const dir = mkdtempSync(join(tmpdir(), "papote-list-"));
  try {
    const write = (/** @type {unknown[]} */ plugins) => {
      const file = join(dir, "catalogue.json");
      writeFileSync(file, JSON.stringify({ plugins }));
      return file;
    };
    const outside = { id: "ext", repository: "https://example.com/a/b.git", commit: "a".repeat(40), path: ".", publisher: "P", reviewedBy: "R", reviewedOn: "2026-12-28", permissions: [] };
    assert.deepEqual(loadList(write([{ id: "files", path: "files", bundled: true }, { id: "git", path: "git" }, outside])), ["files"]);
    assert.throws(() => loadList(write([{ id: "git", path: "git" }])), /no entry is bundled/);
    assert.throws(() => loadList(write([{ id: "demo", path: "demo", bundled: true }])), /test plugin/);
    assert.throws(() => loadList(write([])), /list of plugin entries/);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
