// Which libraries (DLLs) a Windows program needs to start, read from its PE import table and its
// delay-load one, and which of them a fresh Windows would not have. Papote 0.2.0 shipped programs
// that import VCRUNTIME140.dll, which Windows does not include and no installer brought: they ended
// with 0xc0000135 on a computer without the Visual C++ runtime. The computer that builds a release
// always has that runtime, so only the tables can tell.
//
// A library a program loads by itself while it runs (LoadLibrary) is in no table: not seen here.

import { fail } from "./common.mjs";

/**
 * The libraries every Windows 10 and 11 has, among those Papote's programs import. Add one only
 * after checking that a fresh Windows has it in System32: being on this PC proves nothing.
 */
const WINDOWS = new Set([
  "advapi32", "bcrypt", "bcryptprimitives", "combase", "comctl32", "crypt32", "dwmapi", "gdi32", "imm32", "iphlpapi",
  "kernel32", "ntdll", "ole32", "oleaut32", "pdh", "powrprof", "psapi", "shell32", "shlwapi", "user32", "userenv", "ws2_32",
].map((name) => `${name}.dll`));

/** Whether Windows itself has library `name`; its API sets (the Universal CRT's among them) are names it resolves. @param {string} name */
export function isPartOfWindows(name) {
  const lower = name.toLowerCase();
  return WINDOWS.has(lower) || /^(api|ext)-ms-win-[a-z0-9-]+\.dll$/.test(lower);
}

/** Whether `file` is named as a Windows program or library. @param {string} file */
export function isProgram(file) {
  return /\.(exe|dll|node)$/i.test(file);
}

const IMPORT_TABLE = { directory: 1, size: 20, name: 12 };
const DELAY_TABLE = { directory: 13, size: 32, name: 4 };

/**
 * The libraries `bytes` imports, those loaded at start and those loaded at first use, as the file
 * spells them. Fails when it is not a readable PE file: unread is not "imports nothing".
 * @param {Buffer} bytes @param {string} file For messages.
 * @returns {string[]}
 */
export function importedLibraries(bytes, file) {
  try {
    return read(bytes);
  } catch (e) {
    fail(`${file}: its import table cannot be read (${e instanceof Error ? e.message : e})`);
  }
}

/** @param {Buffer} bytes */
function read(bytes) {
  const pe = bytes.toString("latin1", 0, 2) === "MZ" ? bytes.readUInt32LE(0x3c) : -1;
  if (pe < 0 || bytes.toString("latin1", pe, pe + 4) !== "PE\0\0") throw new Error("not a Windows program");
  const optional = pe + 24;
  const magic = bytes.readUInt16LE(optional);
  if (magic !== 0x10b && magic !== 0x20b) throw new Error("an unknown header");
  const directories = optional + (magic === 0x20b ? 112 : 96);
  const directoryCount = bytes.readUInt32LE(directories - 4);
  const firstSection = optional + bytes.readUInt16LE(pe + 20);
  const sections = Array.from({ length: bytes.readUInt16LE(pe + 6) }, (_, i) => {
    const at = firstSection + i * 40;
    return { start: bytes.readUInt32LE(at + 12), size: bytes.readUInt32LE(at + 16), file: bytes.readUInt32LE(at + 20) };
  });
  /** Where an address of the loaded program is in the file. @param {number} address */
  const offset = (address) => {
    const s = sections.find((s) => address >= s.start && address < s.start + s.size);
    if (!s) throw new Error(`address 0x${address.toString(16)} is in no section`);
    return address - s.start + s.file;
  };
  /** @param {{ directory: number, size: number, name: number }} table */
  const names = ({ directory, size, name }) => {
    const address = directory < directoryCount ? bytes.readUInt32LE(directories + directory * 8) : 0;
    /** @type {string[]} */
    const found = [];
    if (address === 0) return found;
    for (let at = offset(address); bytes.readUInt32LE(at + name) !== 0; at += size) {
      const from = offset(bytes.readUInt32LE(at + name));
      const end = bytes.indexOf(0, from);
      if (end < 0) throw new Error("a name that does not end");
      found.push(bytes.toString("latin1", from, end));
    }
    return found;
  };
  return [...names(IMPORT_TABLE), ...names(DELAY_TABLE)];
}

/**
 * What would keep programs from starting on a fresh Windows: each library one imports that is
 * neither part of Windows nor in `files`, which are the files of one folder.
 * @param {{ name: string, bytes: Buffer }[]} files @param {string} where The folder, for messages.
 * @returns {string[]}
 */
export function missingLibraries(files, where) {
  const beside = new Set(files.map((f) => f.name.toLowerCase()));
  return files.filter((f) => isProgram(f.name)).flatMap((f) =>
    importedLibraries(f.bytes, `${where}: ${f.name}`)
      .filter((library) => !isPartOfWindows(library) && !beside.has(library.toLowerCase()))
      .map((library) => `${where}: ${f.name} imports ${library}, which is neither part of Windows nor shipped beside it`));
}
