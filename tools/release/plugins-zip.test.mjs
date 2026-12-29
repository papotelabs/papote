// Run with `node --test tools/release/*.test.mjs`.
// Which plugin.json a package's check reads: the one Papote's installer would install
// (crates/papote-plugin-host/src/installed/{unzip,package}.rs), or none when a zip has no single answer.

import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { after, before, describe, test } from "node:test";
import { crc32, deflateRawSync } from "node:zlib";
import { zip } from "../release-plugins/zip.mjs";
import { readPackageManifest } from "./plugins.mjs";

/** @type {string} */
let dir;
before(() => {
  dir = fs.mkdtempSync(path.join(os.tmpdir(), "plugins-zip-test-"));
});
after(() => fs.rmSync(dir, { recursive: true, force: true }));

let n = 0;
/** Writes a zip of `files` (name → text or manifest object) and returns its path. @param {[string, string | object][]} files */
function put(files) {
  const file = path.join(dir, `p${n++}.zip`);
  fs.writeFileSync(file, zip(files.map(([name, v]) => ({ name, data: Buffer.from(typeof v === "string" ? v : JSON.stringify(v)) }))));
  return file;
}

/** Writes `bytes` as a zip and returns its path. @param {Buffer} bytes */
function putBytes(bytes) {
  const file = path.join(dir, `p${n++}.zip`);
  fs.writeFileSync(file, bytes);
  return file;
}

/**
 * A zip.mjs zip with its central directory rewritten by `edit` (each entry's header, name and extra).
 * @param {Buffer} bytes @param {(e: { header: Buffer, name: Buffer, extra: Buffer }, i: number) => void} edit
 */
function rewriteCentral(bytes, edit) {
  const end = bytes.lastIndexOf(Buffer.from([0x50, 0x4b, 0x05, 0x06]));
  const start = bytes.readUInt32LE(end + 16);
  const count = bytes.readUInt16LE(end + 10);
  const out = [];
  let at = start;
  for (let i = 0; i < count; i++) {
    const nameLength = bytes.readUInt16LE(at + 28);
    const e = { header: Buffer.from(bytes.subarray(at, at + 46)), name: Buffer.from(bytes.subarray(at + 46, at + 46 + nameLength)), extra: Buffer.alloc(0) };
    edit(e, i);
    e.header.writeUInt16LE(e.name.length, 28);
    e.header.writeUInt16LE(e.extra.length, 30);
    out.push(e.header, e.name, e.extra);
    at += 46 + nameLength;
  }
  const directory = Buffer.concat(out);
  const record = Buffer.from(bytes.subarray(end, end + 22));
  record.writeUInt32LE(directory.length, 12);
  return Buffer.concat([bytes.subarray(0, start), directory, record]);
}

/**
 * An entry for `rawZip`: its name's bytes, its data, and the header fields the tests vary.
 * @typedef {{ name: string | Buffer, data?: string | object, flags?: number, madeBy?: number, external?: number, descriptor?: boolean, deflate?: boolean, centralExtra?: Buffer, localExtra?: Buffer, localSizes?: number }} RawEntry
 */

/**
 * The local part (headers and data) and the central headers of `entries`, written by hand to
 * shape a zip as other tools do (data descriptors, flags, attributes, raw name bytes).
 * @param {RawEntry[]} entries
 */
function rawParts(entries) {
  /** @type {Buffer[]} */
  const locals = [];
  /** @type {Buffer[]} */
  const headers = [];
  let offset = 0;
  for (const e of entries) {
    const name = typeof e.name === "string" ? Buffer.from(e.name) : e.name;
    const plain = Buffer.from(typeof e.data === "string" ? e.data : e.data === undefined ? "" : JSON.stringify(e.data));
    const packed = e.deflate ? deflateRawSync(plain) : plain;
    const crc = crc32(plain);
    const flags = (e.flags ?? 0) | (e.descriptor ? 0x08 : 0);
    const localExtra = e.localExtra ?? Buffer.alloc(0);
    const local = Buffer.alloc(30);
    local.writeUInt32LE(0x04034b50, 0);
    local.writeUInt16LE(20, 4);
    local.writeUInt16LE(flags, 6);
    local.writeUInt16LE(e.deflate ? 8 : 0, 8);
    if (!e.descriptor) {
      local.writeUInt32LE(crc, 14);
      local.writeUInt32LE(e.localSizes ?? packed.length, 18);
      local.writeUInt32LE(e.localSizes ?? plain.length, 22);
    }
    local.writeUInt16LE(name.length, 26);
    local.writeUInt16LE(localExtra.length, 28);
    const descriptor = Buffer.alloc(e.descriptor ? 16 : 0);
    if (e.descriptor) [0x08074b50, crc, packed.length, plain.length].forEach((v, i) => descriptor.writeUInt32LE(v, 4 * i));
    const centralExtra = e.centralExtra ?? Buffer.alloc(0);
    const header = Buffer.alloc(46);
    header.writeUInt32LE(0x02014b50, 0);
    header.writeUInt16LE(e.madeBy ?? 20, 4);
    header.writeUInt16LE(20, 6);
    header.writeUInt16LE(flags, 8);
    header.writeUInt16LE(e.deflate ? 8 : 0, 10);
    header.writeUInt32LE(crc, 16);
    header.writeUInt32LE(packed.length, 20);
    header.writeUInt32LE(plain.length, 24);
    header.writeUInt16LE(name.length, 28);
    header.writeUInt16LE(centralExtra.length, 30);
    header.writeUInt32LE(e.external ?? 0, 38);
    header.writeUInt32LE(offset, 42);
    headers.push(Buffer.concat([header, name, centralExtra]));
    const written = Buffer.concat([local, name, localExtra, packed, descriptor]);
    locals.push(written);
    offset += written.length;
  }
  return { local: Buffer.concat(locals), headers };
}

/** An end record: `count` entries (`onDisk` of them on this disk), a directory of `size` bytes at `start`. @param {number} count @param {number} size @param {number} start @param {number} [onDisk] */
function endRecord(count, size, start, onDisk = count) {
  const record = Buffer.alloc(22);
  record.writeUInt32LE(0x06054b50, 0);
  record.writeUInt16LE(onDisk, 8);
  record.writeUInt16LE(count, 10);
  record.writeUInt32LE(size, 12);
  record.writeUInt32LE(start, 16);
  return record;
}

/** A whole zip of `entries`, by rawParts. @param {RawEntry[]} entries */
function rawZip(entries) {
  const { local, headers } = rawParts(entries);
  const directory = Buffer.concat(headers);
  return Buffer.concat([local, directory, endRecord(headers.length, directory.length, local.length)]);
}

/** `text` with each `\x80`–`\xff` character written as that one byte (a CP437 name). @param {string} text */
const oem = (text) => Buffer.from(text, "latin1");

const good = { id: "acme", version: "1.0.0", permissions: [] };
const evil = { id: "acme", version: "1.0.0", permissions: ["program:*"] };

describe("the manifest checked is the one installed", () => {
  test("__MACOSX and .DS_Store are skipped wherever they are, first or not", () => {
    const file = put([
      ["__MACOSX/plugin.json", evil],
      ["__MACOSX/acme/._plugin.json", "fork"],
      ["acme/plugin.json", good],
      ["acme/dist/index.js", "x"],
      ["acme/.DS_Store", "ds"],
      [".DS_Store", "ds"],
    ]);
    assert.deepEqual(readPackageManifest(file), good);
  });

  test("the plugin in its one top folder; a root plugin.json wins over a deeper one", () => {
    assert.deepEqual(readPackageManifest(put([["acme/", ""], ["acme/plugin.json", good], ["acme/dist/index.js", "x"]])), good);
    assert.deepEqual(readPackageManifest(put([["plugin.json", good], ["examples/plugin.json", evil]])), good);
    assert.deepEqual(readPackageManifest(put([["./plugin.json", good], ["dist//index.js", "x"]])), good);
  });

  test("two entries of one path are refused, never one chosen", () => {
    assert.throws(() => readPackageManifest(put([["plugin.json", good], ["plugin.json", evil]])), /two entries of one path: plugin\.json/);
    assert.throws(() => readPackageManifest(put([["plugin.json", good], ["./plugin.json", evil]])), /two entries of one path: plugin\.json/);
  });

  test("names that differ only by case are refused", () => {
    assert.throws(() => readPackageManifest(put([["plugin.json", good], ["PLUGIN.JSON", evil]])), /differ only by case/);
    assert.throws(() => readPackageManifest(put([["Plugin.json", evil], ["Acme/plugin.json", good]])), /differ only by case|plugin\.json/);
    assert.throws(() => readPackageManifest(put([["acme/plugin.json", good], ["Acme/dist/index.js", "x"]])), /differ only by case/);
  });

  test("two top folders, or a top folder beside another file, hold no single manifest", () => {
    assert.throws(() => readPackageManifest(put([["a/plugin.json", good], ["b/plugin.json", evil]])), /no plugin\.json at its root or in its one top folder.*a, b/);
    assert.throws(() => readPackageManifest(put([["acme/plugin.json", good], ["README.txt", "hi"]])), /no plugin\.json at its root or in its one top folder/);
  });

  test("a name the installer refuses is refused", () => {
    assert.throws(() => readPackageManifest(put([["plugin.json", good], ["../evil.js", "x"]])), /\.\.\/evil\.js.*refuses/);
    assert.throws(() => readPackageManifest(put([["plugin.json", good], ["a\\b.js", "x"]])), /refuses/);
  });
});

describe("names as the installer's zip reader decodes them: UTF-8 when valid, CP437 otherwise, whatever the flag", () => {
  test("`dist/é.js` as CP437 byte 0x82, or as UTF-8 with no flag, is accepted", () => {
    for (const name of [oem("dist/\x82.js"), Buffer.from("dist/é.js")]) {
      assert.deepEqual(readPackageManifest(putBytes(rawZip([{ name: "plugin.json", data: good }, { name, data: "x" }]))), good);
    }
  });

  test("a top folder with an OEM (CP437) name holds the plugin", () => {
    const bytes = rawZip([{ name: oem("acm\x82/plugin.json"), data: good }, { name: oem("acm\x82/dist/index.js"), data: "x" }]);
    assert.deepEqual(readPackageManifest(putBytes(bytes)), good);
  });

  test("a name marked UTF-8 but not UTF-8 is read as CP437, as the installer does", () => {
    const bytes = rawZip([{ name: "plugin.json", data: good }, { name: oem("dist/\x82.js"), data: "x", flags: 0x0800 }]);
    assert.deepEqual(readPackageManifest(putBytes(bytes)), good);
  });

  test("a UTF-8 name holding the private-use characters CP437 bytes are read as is refused", () => {
    const bytes = rawZip([{ name: "plugin.json", data: good }, { name: "dist/\u{E082}.js", data: "x", flags: 0x0800 }]);
    assert.throws(() => readPackageManifest(putBytes(bytes)), /private-use/);
  });

  test("a Finder zip: data descriptors, no UTF-8 flag, a decomposed UTF-8 name, __MACOSX entries", () => {
    const unix = 0x0315;
    const file = 0o100644 * 0x10000;
    const folder = 0o040755 * 0x10000;
    /** @type {(name: string, data?: string | object) => RawEntry} */
    const entry = (name, data) => ({ name, data, madeBy: unix, external: name.endsWith("/") ? folder : file, descriptor: true, deflate: true });
    const bytes = rawZip([
      entry("acme/"),
      entry("acme/plugin.json", good),
      entry("acme/dist/"),
      entry("acme/dist/cafe\u0301.js", "x"),
      entry("acme/.DS_Store", "ds"),
      entry("__MACOSX/"),
      entry("__MACOSX/acme/"),
      entry("__MACOSX/acme/._plugin.json", "fork"),
    ]);
    assert.deepEqual(readPackageManifest(putBytes(bytes)), good);
  });

  test("a folder told by its attributes, not its name: DOS folder bit, or a Unix mode from a non-Unix system", () => {
    for (const [madeBy, external] of [[0x0014, 0x10], [0x0a14, 0o040755 * 0x10000]]) {
      const bytes = rawZip([{ name: "acme", madeBy, external }, { name: "acme/plugin.json", data: good }]);
      assert.deepEqual(readPackageManifest(putBytes(bytes)), good);
    }
    // A Unix entry's DOS bits are not read: `acme` is then a file under which plugin.json cannot be.
    const unixFile = rawZip([{ name: "acme", madeBy: 0x0314, external: 0o100644 * 0x10000 + 0x10 }, { name: "acme/plugin.json", data: good }]);
    assert.throws(() => readPackageManifest(putBytes(unixFile)), /both a file and a folder/);
  });
});

describe("what the installer's zip reader would read otherwise is refused", () => {
  test("an Info-ZIP Unicode Path, or a zip64 field over a saturated size", () => {
    const base = zip([{ name: "plugin.json", data: Buffer.from(JSON.stringify(good)) }]);
    const unicode = rewriteCentral(base, (e) => {
      e.extra = Buffer.from([0x75, 0x70, 5, 0, 1, 0, 0, 0, 0]);
    });
    assert.throws(() => readPackageManifest(putBytes(unicode)), /extra field 0x7075/);
    const saturated = rewriteCentral(base, (e) => e.header.writeUInt32LE(0xffffffff, 24));
    assert.throws(() => readPackageManifest(putBytes(saturated)), /zip64/);
    const zip64 = Buffer.from([0x01, 0x00, 16, 0, ...Buffer.alloc(16)]);
    const local = rawZip([{ name: "plugin.json", data: good, localExtra: zip64, localSizes: 0xffffffff }]);
    assert.throws(() => readPackageManifest(putBytes(local)), /extra field 0x0001/);
  });

  test("a zip64 field where no size is saturated changes nothing the installer reads: accepted", () => {
    const zip64 = Buffer.from([0x01, 0x00, 0, 0]);
    const bytes = rawZip([{ name: "plugin.json", data: good, centralExtra: zip64, localExtra: zip64 }]);
    assert.deepEqual(readPackageManifest(putBytes(bytes)), good);
  });

  test("two end records, the last one naming fewer entries on its disk than in all: the installer would fall back to the first", () => {
    for (const onDisk of [0, 1]) {
      const { local, headers } = rawParts([{ name: "plugin.json", data: evil }, { name: "plugin.json", data: good }]);
      const [hidden, shown] = headers;
      const firstEnd = endRecord(1, hidden.length, local.length);
      const bytes = Buffer.concat([local, hidden, firstEnd, shown, endRecord(1, shown.length, local.length + hidden.length + 22, onDisk)]);
      assert.throws(() => readPackageManifest(putBytes(bytes)), /end records/);
    }
    const one = rawZip([{ name: "plugin.json", data: good }]);
    one.writeUInt16LE(0, one.length - 22 + 8);
    assert.throws(() => readPackageManifest(putBytes(one)), /entries on its disk/);
  });

  test("bytes after the end record, or before the directory", () => {
    const base = zip([{ name: "plugin.json", data: Buffer.from(JSON.stringify(good)) }]);
    assert.throws(() => readPackageManifest(putBytes(Buffer.concat([base, Buffer.from("trailing")]))), /end record/);
    assert.throws(() => readPackageManifest(putBytes(Buffer.concat([Buffer.from("prefix"), base]))), /directory/);
  });
});
