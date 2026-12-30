// Which plugin.json of a package zip is checked before it is signed: the one Papote's installer
// would install, picked by the installer's own rules, or none (a refusal) when a zip has no
// single answer. The rules, from crates/papote-plugin-host/src/installed:
// - unzip.rs: an entry with a part `__MACOSX` or `.DS_Store`, at any depth, is skipped before any
//   check; a name is split on `/`, empty and `.` parts dropped; `..`, an absolute name, a drive,
//   `\`, `:` and the other characters Windows refuses, a device name or a part ending in a dot or
//   a space are refused; two entries of one path are refused. A folder is a name ending in `/` or
//   a folder mode, read as the `zip` crate's get_unix_mode reads it (folderOf below).
// - package.rs plugin_root: `plugin.json` as a file at the root wins; else the zip's one top-level
//   item, which must be a folder holding plugin.json.
// Names are read as the `zip` crate (9.10.1, types.rs name) reads them: valid UTF-8 as UTF-8,
// whatever the UTF-8 flag (Windows Explorer, tar.exe and Finder write such names unflagged); else
// as CP437, here each byte >= 0x80 as a private-use character (entryName).
// Refused besides, as the installer could read them otherwise: two names that differ only by case
// (Windows and macOS file systems take them for one), the Info-ZIP Unicode Path field 0x7075 (it
// renames an entry), a zip64 field 0x0001 where a size is saturated (it changes sizes), a zip64
// zip, and every end record the crate could skip for an earlier one (readEntries): bytes before
// the central directory or after the end record, another end record signature, a record over
// several disks. Our own packages (tools/release-plugins/zip.mjs) and ordinary zips have none.

import { inflateRawSync } from "node:zlib";
import { fail } from "../release-common/common.mjs";

const END = 0x06054b50;
const END_SIGNATURE = Buffer.from([0x50, 0x4b, 0x05, 0x06]);
const CENTRAL = 0x02014b50;
const LOCAL = 0x04034b50;
const ZIP64_LOCATOR = 0x07064b50;
const SATURATED = 0xffffffff;
const TYPE_MASK = 0o170000;
const FOLDER_MODE = 0o040000;
/**
 * The span at the end of a file where the `zip` crate looks for end records (zip_archive.rs
 * get_metadata: size_of::<Zip32CentralDirectoryEnd>() = 32, a signature, 64 KiB of comment), wider
 * than the 65,557 bytes (22 and a 65,535-byte comment) a record can end a file from.
 */
const END_SEARCH = 32 + 4 + 0x10000;

/** @typedef {{ name: string, raw: Buffer, parts: string[], folder: boolean, method: number, packed: number, size: number, local: number }} Entry */

/**
 * The parts of an entry's name as unzip.rs parts_of gives them, or a reason it refuses the name.
 * @param {string} name
 * @returns {string[] | string}
 */
export function partsOf(name) {
  if (name.startsWith("/") || name.startsWith("\\") || /^[A-Za-z]:/.test(name)) return "an absolute name";
  // What Windows refuses in a name, the control characters (C0 and C1, as Rust's is_control) included.
  if (/[\u0000-\u001f\u007f-\u009f\\:<>"|?*]/.test(name)) return "a character Windows refuses";
  /** @type {string[]} */
  const parts = [];
  for (const part of name.split("/")) {
    if (part === "" || part === ".") continue;
    if (part === "..") return "a `..` part";
    if (isDeviceName(part) || /[. ]$/.test(part)) return "a part Windows refuses";
    parts.push(part);
  }
  return parts;
}

/** Whether `part` is a Windows device name, whatever its case or extension (unzip.rs is_device_name). @param {string} part */
function isDeviceName(part) {
  const stem = (part.split(".")[0] ?? part).trimEnd().toUpperCase();
  return /^(CON|PRN|AUX|NUL|CONIN\$|CONOUT\$)$/.test(stem) || /^(COM|LPT)[0-9¹²³]$/.test(stem);
}

/**
 * The central directory's entries of a zip, refused (a ReleaseError) when it is not one, is
 * damaged, or holds what the installer's zip reader would read otherwise than this one.
 * @param {Buffer} bytes @param {string} file For messages.
 * @returns {Entry[]}
 */
export function readEntries(bytes, file) {
  const end = bytes.lastIndexOf(END_SIGNATURE);
  if (end < 0 || end + 22 > bytes.length || bytes.readUInt32LE(end) !== END) fail(`${file} is not a zip`);
  checkEndRecord(bytes, end, file);
  const count = bytes.readUInt16LE(end + 10);
  const start = bytes.readUInt32LE(end + 16);
  /** @type {Entry[]} */
  const entries = [];
  let at = start;
  for (let n = 0; n < count; n++) {
    if (at + 46 > end || bytes.readUInt32LE(at) !== CENTRAL) fail(`${file} has a damaged directory`);
    const nameLength = bytes.readUInt16LE(at + 28);
    const extraLength = bytes.readUInt16LE(at + 30);
    const next = at + 46 + nameLength + extraLength + bytes.readUInt16LE(at + 32);
    if (next > end) fail(`${file} has a damaged directory`);
    const raw = bytes.subarray(at + 46, at + 46 + nameLength);
    const name = entryName(raw, file);
    extraProblem(bytes.subarray(at + 46 + nameLength, at + 46 + nameLength + extraLength), `${file}: ${name}`);
    const entry = { name, raw, parts: [], folder: false, method: bytes.readUInt16LE(at + 10), packed: bytes.readUInt32LE(at + 20), size: bytes.readUInt32LE(at + 24), local: bytes.readUInt32LE(at + 42) };
    if (entry.packed === SATURATED || entry.size === SATURATED || entry.local === SATURATED || bytes.readUInt16LE(at + 34) !== 0) fail(`${file}: ${name} uses zip64 or another disk`);
    entry.folder = folderOf(raw, bytes.readUInt8(at + 5), bytes.readUInt32LE(at + 38));
    entries.push(entry);
    at = next;
  }
  if (at !== end) fail(`${file}: its central directory is not where its end record says (bytes before or after it)`);
  return entries;
}

/**
 * Refuses the end record at `end` unless the `zip` crate takes it too. The crate tries the end
 * records of the file's last END_SEARCH bytes from the last one back, and skips one
 * (format/find_central_directory.rs) when it is cut short or its comment runs past the file; when
 * it spans disks or counts fewer entries on its disk (offset 8) than in all (offset 10); when its
 * counts or offsets are zip64's saturated values and a zip64 locator or record fails; when its
 * directory starts at or after it, or holds no central header at its start. Once it takes a record
 * whose directory ends where the record starts, it never falls back (zip_archive.rs get_metadata).
 * Each is refused here, and a second record signature in that span too, so that no earlier record
 * is ever read.
 * @param {Buffer} bytes @param {number} end @param {string} file
 */
function checkEndRecord(bytes, end, file) {
  if (end + 22 + bytes.readUInt16LE(end + 20) !== bytes.length) fail(`${file}: its end record does not end the file (bytes after it, or a comment of another length)`);
  const other = bytes.subarray(Math.max(0, bytes.length - END_SEARCH), end + 3).lastIndexOf(END_SIGNATURE);
  if (other >= 0) fail(`${file} has two end records: the installer's zip reader may read the earlier one`);
  if (end >= 20 && bytes.readUInt32LE(end - 20) === ZIP64_LOCATOR) fail(`${file} is a zip64 zip: a package never needs it`);
  if (bytes.readUInt16LE(end + 4) !== 0 || bytes.readUInt16LE(end + 6) !== 0) fail(`${file} spans several disks`);
  if (bytes.readUInt16LE(end + 8) !== bytes.readUInt16LE(end + 10)) fail(`${file}: its end record counts other entries on its disk than in all (the installer's zip reader would skip it)`);
  const count = bytes.readUInt16LE(end + 10);
  const size = bytes.readUInt32LE(end + 12);
  const start = bytes.readUInt32LE(end + 16);
  if (count === 0xffff || size === SATURATED || start === SATURATED) fail(`${file} is a zip64 zip: a package never needs it`);
  if (start + size !== end) fail(`${file}: its central directory is not where its end record says (bytes before or after it)`);
}

/**
 * Whether an entry is a folder, as unzip.rs is_folder decides from the `zip` crate's is_dir (a
 * name ending in `/` or `\`) and unix_mode (format/functions.rs get_unix_mode): no mode when the
 * attributes are 0; a Unix system's high 16 bits; a DOS system's folder bit 0x10; another
 * system's high 16 bits when not 0.
 * @param {Buffer} raw @param {number} system The high byte of "version made by". @param {number} external
 */
function folderOf(raw, system, external) {
  const last = raw.at(-1);
  if (last === 0x2f || last === 0x5c) return true;
  if (external === 0) return false;
  const high = external >>> 16;
  if (system === 0) return (external & 0x10) !== 0;
  return (high & TYPE_MASK) === FOLDER_MODE;
}

/**
 * An entry's name as the `zip` crate reads it (types.rs name), whatever the UTF-8 flag: valid
 * UTF-8 as UTF-8, a byte order mark kept; else CP437. A CP437 name keeps its ASCII bytes, as the
 * crate does, and each byte >= 0x80 becomes the private-use character U+E000 + byte: it cannot
 * collide with an ASCII path or a refused control character, and a UTF-8 name holding one of
 * those characters is refused, so that two names read alike here are read alike by the crate.
 * @param {Buffer} raw @param {string} file
 */
function entryName(raw, file) {
  let name;
  try {
    name = new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(raw);
  } catch {
    return Array.from(raw, (b) => String.fromCharCode(b >= 0x80 ? 0xe000 + b : b)).join("");
  }
  if (/[\uE080-\uE0FF]/.test(name)) fail(`${file}: the entry ${JSON.stringify(name)} holds a private-use character this check uses for CP437 names: refused`);
  return name;
}

/**
 * Refuses an extra field the `zip` crate reads to change an entry's name or sizes: Info-ZIP
 * Unicode Path 0x7075 always; zip64 0x0001 when one of the header's sizes is saturated
 * (`saturated`), as the crate reads its fields only in place of a saturated value
 * (extra_fields/zip64_extended_information.rs parse) and otherwise skips it.
 * @param {Buffer} extra @param {string} where @param {boolean} [saturated]
 */
function extraProblem(extra, where, saturated = false) {
  for (let at = 0; at < extra.length; ) {
    if (at + 4 > extra.length) fail(`${where}: a damaged extra field`);
    const id = extra.readUInt16LE(at);
    if (id === 0x7075 || (id === 0x0001 && saturated)) fail(`${where}: extra field 0x${id.toString(16).padStart(4, "0")} (${id === 1 ? "zip64" : "Info-ZIP Unicode Path"}) may change what the installer reads: refused`);
    at += 4 + extra.readUInt16LE(at + 2);
    if (at > extra.length) fail(`${where}: a damaged extra field`);
  }
}

/**
 * The entry the installer takes as the package's plugin.json, by its rules (the header of this
 * file); refused when the zip has no single answer.
 * @param {Entry[]} all @param {string} file
 * @returns {Entry}
 */
export function manifestEntry(all, file) {
  /** @type {Entry[]} */
  const entries = [];
  /** @type {Map<string, string>} each path's spelling, by its lower case, folders above entries included */
  const spelled = new Map();
  const exact = new Set();
  /** @type {Set<string>} */
  const folders = new Set();
  for (const e of all) {
    if (e.name.split("/").some((p) => p === "__MACOSX" || p === ".DS_Store")) continue;
    const parts = partsOf(e.name);
    if (typeof parts === "string") fail(`${file}: the entry ${JSON.stringify(e.name)} has ${parts}: the installer refuses it`);
    if (parts.length === 0) continue;
    const key = parts.join("/");
    if (exact.has(key)) fail(`${file} has two entries of one path: ${key}`);
    exact.add(key);
    for (let i = 1; i <= parts.length; i++) {
      const p = parts.slice(0, i).join("/");
      const other = spelled.get(p.toLowerCase());
      if (other !== undefined && other !== p) fail(`${file}: ${other} and ${p} differ only by case: one path on Windows and macOS`);
      spelled.set(p.toLowerCase(), p);
      if (i < parts.length) folders.add(p);
    }
    entries.push({ ...e, parts });
  }
  for (const e of entries) if (!e.folder && folders.has(e.parts.join("/"))) fail(`${file}: ${e.parts.join("/")} is both a file and a folder`);
  const root = entries.find((e) => !e.folder && e.parts.join("/") === "plugin.json");
  if (root) return root;
  const tops = [...new Set(entries.map((e) => e.parts[0]))].sort();
  const top = tops.length === 1 ? tops[0] : undefined;
  const nested = top === undefined ? undefined : entries.find((e) => !e.folder && e.parts.length === 2 && e.parts[0] === top && e.parts[1] === "plugin.json");
  if (!nested) fail(`${file} has no plugin.json at its root or in its one top folder (top-level items: ${tops.join(", ") || "none"})`);
  return nested;
}

/**
 * The bytes of `entry`, stored or deflated, at most `max` of them; refused when they cannot be read.
 * @param {Buffer} bytes @param {Entry} entry @param {number} max @param {string} file
 */
export function entryData(bytes, entry, max, file) {
  const at = entry.local;
  if (at + 30 > bytes.length || bytes.readUInt32LE(at) !== LOCAL) fail(`${file}: ${entry.name} has a damaged local header`);
  const nameLength = bytes.readUInt16LE(at + 26);
  const extraLength = bytes.readUInt16LE(at + 28);
  // On raw bytes: a CP437 name has no UTF-8 spelling to compare with.
  if (!bytes.subarray(at + 30, at + 30 + nameLength).equals(entry.raw)) fail(`${file}: ${entry.name}'s local header names another file`);
  const saturated = bytes.readUInt32LE(at + 18) === SATURATED || bytes.readUInt32LE(at + 22) === SATURATED;
  extraProblem(bytes.subarray(at + 30 + nameLength, at + 30 + nameLength + extraLength), `${file}: ${entry.name}`, saturated);
  const data = bytes.subarray(at + 30 + nameLength + extraLength, at + 30 + nameLength + extraLength + entry.packed);
  if (entry.method !== 8 && entry.method !== 0) fail(`${file}: ${entry.name} uses compression method ${entry.method}`);
  return entry.method === 8 ? inflateRawSync(data, { maxOutputLength: max }) : data.subarray(0, entry.size);
}
