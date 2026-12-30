// Run with `node --test tools/release/shipped-libraries.test.mjs`. The programs are made
// here: the smallest PE files that hold an import table and a delay-load one.

import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { zip } from "../release-plugins/zip.mjs";
import { ReleaseError, checkout } from "../release-common/common.mjs";
import { importedLibraries, isPartOfWindows, missingLibraries } from "../release-common/pe-imports.mjs";
import { installedFiles, shippedLibraryProblems } from "../release-common/shipped-libraries.mjs";
import { VCRUNTIME, findVcRuntime, programFolders } from "../release-common/vcruntime.mjs";

const HOOKS = '  File "/oname=papote-server.exe" "${X}"\n  File "/oname=rtk.exe" "${Y}"\n  File "/oname=rtk-LICENSE.txt" "${Z}"\n';

/**
 * A PE file with one section, at address 0x1000 and file offset 0x400.
 * @param {string[]} imports @param {string[]} [delayed] @param {{ plus?: boolean }} [o] `plus`: 64-bit.
 */
function program(imports, delayed = [], { plus = true } = {}) {
  const b = Buffer.alloc(0x1400);
  const [pe, optional, optionalSize] = [0x80, 0x98, plus ? 240 : 224];
  b.write("MZ", 0, "latin1");
  b.writeUInt32LE(pe, 0x3c);
  b.write("PE\0\0", pe, "latin1");
  b.writeUInt16LE(1, pe + 6);
  b.writeUInt16LE(optionalSize, pe + 20);
  b.writeUInt16LE(plus ? 0x20b : 0x10b, optional);
  const directories = optional + (plus ? 112 : 96);
  b.writeUInt32LE(16, directories - 4);
  const section = optional + optionalSize;
  b.writeUInt32LE(0x1000, section + 12);
  b.writeUInt32LE(0x1000, section + 16);
  b.writeUInt32LE(0x400, section + 20);
  let text = 0x800;
  const table = (/** @type {string[]} */ names, /** @type {number} */ directory, /** @type {number} */ at, /** @type {number} */ size, /** @type {number} */ name) => {
    if (names.length === 0) return;
    b.writeUInt32LE(0x1000 + at, directories + directory * 8);
    names.forEach((n, i) => {
      b.writeUInt32LE(0x1000 + text, 0x400 + at + i * size + name);
      b.write(n, 0x400 + text, "latin1");
      text += n.length + 1;
    });
  };
  table(imports, 1, 0, 20, 12);
  table(delayed, 13, 0x400, 32, 4);
  return b;
}

/** Runs `use` in a throwaway folder. @param {(dir: string) => void} use */
function inFolder(use) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "papote-shipped-"));
  try {
    use(dir);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

/** Writes `bytes` at `file`, its folder made. @param {string} file @param {Buffer | string} bytes */
function put(file, bytes) {
  fs.mkdirSync(path.dirname(file), { recursive: true });
  fs.writeFileSync(file, bytes);
}

test("the import table and the delay-load one are both read, 64-bit and 32-bit", () => {
  assert.deepEqual(importedLibraries(program(["KERNEL32.dll", "VCRUNTIME140.dll"], ["dbghelp.dll"]), "a.exe"), ["KERNEL32.dll", "VCRUNTIME140.dll", "dbghelp.dll"]);
  assert.deepEqual(importedLibraries(program(["ntdll.dll"], [], { plus: false }), "a.exe"), ["ntdll.dll"]);
  assert.deepEqual(importedLibraries(program([]), "a.exe"), []);
});

test("a file that cannot be read is refused, never taken as importing nothing", () => {
  const outside = program(["a.dll"]);
  outside.writeUInt32LE(0x9000, 0x98 + 112 + 8);
  const unknown = program([]);
  unknown.writeUInt16LE(0x107, 0x98);
  const unended = program(["a.dll"]).subarray(0, 0x400 + 0x800 + 3);
  for (const [bytes, why] of /** @type {[Buffer, RegExp][]} */ ([
    [Buffer.from("not a program"), /a\.exe: its import table cannot be read \(not a Windows program\)/],
    [Buffer.alloc(0), /not a Windows program/],
    [outside, /address 0x9000 is in no section/],
    [unknown, /an unknown header/],
    [unended, /a name that does not end/],
    [program(["a.dll"]).subarray(0, 0x90), /cannot be read/],
  ])) assert.throws(() => importedLibraries(bytes, "a.exe"), (e) => e instanceof ReleaseError && why.test(e.message));
});

test("Windows' own libraries, whatever their case; the Visual C++ runtime is not one", () => {
  for (const yes of ["KERNEL32.dll", "ws2_32.dll", "api-ms-win-crt-heap-l1-1-0.dll"]) assert.ok(isPartOfWindows(yes), yes);
  for (const no of ["VCRUNTIME140.dll", "vcruntime140_1.dll", "MSVCP140.dll", "libssl-3-x64.dll", "api-ms-win.exe"]) assert.equal(isPartOfWindows(no), false, no);
});

test("a library shipped beside the program is there, and its own imports count too", () => {
  const rtk = { name: "rtk.exe", bytes: program(["kernel32.dll", "VCRUNTIME140.dll"]) };
  assert.deepEqual(missingLibraries([rtk], "here"), ["here: rtk.exe imports VCRUNTIME140.dll, which is neither part of Windows nor shipped beside it"]);
  assert.deepEqual(missingLibraries([rtk, { name: "vcruntime140.dll", bytes: program(["kernel32.dll"]) }], "here"), []);
  assert.deepEqual(missingLibraries([rtk, { name: "vcruntime140.dll", bytes: program(["other.dll"]) }], "here").length, 1);
});

test("the install folder's files are those the NSIS hook installs, and the app", () => {
  const real = installedFiles(fs.readFileSync(path.join(checkout, "crates", "papote-app", "windows", "installer-hooks.nsh"), "utf8"));
  for (const f of ["papote-app.exe", "papote-server.exe", "papote-plugin-runner.exe", "rtk.exe", VCRUNTIME]) assert.ok(real.includes(f), f);
  assert.throws(() => installedFiles("!macro NSIS_HOOK_POSTINSTALL"), /no longer installs papote-server\.exe/);
});

test("what the installer carries is checked, the programs in the plugins' packages included", () => inFolder((dir) => {
  const [release, plugins] = [path.join(dir, "release"), path.join(dir, "builtin-plugins")];
  const good = program(["kernel32.dll"]);
  for (const f of ["papote-app.exe", "papote-server.exe", "rtk.exe"]) put(path.join(release, f), good);
  const pack = (/** @type {Buffer} */ exe) => put(path.join(plugins, "targets", "plugins", "monitor", "1.0.0", "monitor-1.0.0.zip"),
    zip([{ name: "plugin.json", data: Buffer.from("{}") }, { name: "dist/backend/monitor.exe", data: exe }]));
  pack(good);
  assert.deepEqual(shippedLibraryProblems(release, plugins, HOOKS), []);
  pack(program(["VCRUNTIME140.dll"]));
  put(path.join(release, "papote-server.exe"), program([], ["VCRUNTIME140.dll"]));
  assert.deepEqual(shippedLibraryProblems(release, plugins, HOOKS), [
    "the install folder: papote-server.exe imports VCRUNTIME140.dll, which is neither part of Windows nor shipped beside it",
    "monitor-1.0.0.zip/dist/backend: monitor.exe imports VCRUNTIME140.dll, which is neither part of Windows nor shipped beside it",
  ]);
}));

test("the newest runtime of the installed Visual Studios is taken, never the debug or the 32-bit one", () => inFolder((dir) => {
  const at = (/** @type {string[]} */ ...parts) => path.join(dir, "Microsoft Visual Studio", ...parts, VCRUNTIME);
  assert.throws(() => findVcRuntime([dir, path.join(dir, "absent")]), /no vcruntime140\.dll under .* install its "Desktop development with C\+\+" workload/);
  put(at("2022", "Community", "VC", "Redist", "MSVC", "14.44.1", "debug_nonredist", "x64", "Microsoft.VC143.DebugCRT"), "debug");
  put(at("2022", "Community", "VC", "Redist", "MSVC", "14.50.1", "x86", "Microsoft.VC143.CRT"), "x86");
  put(at("2019", "BuildTools", "VC", "Redist", "MSVC", "14.9.30133", "x64", "Microsoft.VC142.CRT"), "old");
  const newest = at("2022", "Community", "VC", "Redist", "MSVC", "14.44.35112", "x64", "Microsoft.VC143.CRT");
  put(newest, "new");
  assert.equal(findVcRuntime([dir]), newest);
}));

test("the Program Files folders are found in a stripped environment too", () => {
  assert.deepEqual(programFolders({ SystemDrive: "D:" }), ["D:\\Program Files", "D:\\Program Files (x86)"]);
  assert.deepEqual(programFolders({ ProgramFiles: "E:\\P", "ProgramFiles(x86)": "E:\\P86" }), ["E:\\P", "E:\\P86"]);
  assert.deepEqual(programFolders({}), ["C:\\Program Files", "C:\\Program Files (x86)"]);
});
