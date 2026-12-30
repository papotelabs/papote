// Refuses a release whose programs would not start on a fresh Windows (pe-imports.mjs says why):
// those the installer puts in the install folder, and those inside the built-in plugins' packages.

import fs from "node:fs";
import path from "node:path";
import { entryData, readEntries } from "../release/plugins-zip.mjs";
import { checkout, fail } from "./common.mjs";
import { isProgram, missingLibraries } from "./pe-imports.mjs";

const HOOKS = path.join(checkout, "crates", "papote-app", "windows", "installer-hooks.nsh");
/** The largest program read from a package. */
const MAX_PROGRAM = 512 * 1024 * 1024;

/**
 * The files of the install folder: the app, which Tauri adds, and what the NSIS hook adds, read
 * from the hook itself so that a file added there is checked too.
 * @param {string} hooks The text of installer-hooks.nsh.
 */
export function installedFiles(hooks) {
  const added = [...hooks.matchAll(/^\s*File\s+"\/oname=([^"]+)"/gm)].map((m) => String(m[1]));
  if (!added.includes("papote-server.exe")) fail("installer-hooks.nsh no longer installs papote-server.exe the way this check reads it");
  return ["papote-app.exe", ...added];
}

/**
 * The missing libraries of the programs in a plugin's package, each folder on its own.
 * @param {string} zip
 */
function packageProblems(zip) {
  const bytes = fs.readFileSync(zip);
  /** @type {Map<string, { name: string, bytes: Buffer }[]>} */
  const folders = new Map();
  for (const entry of readEntries(bytes, zip)) {
    if (entry.folder || !isProgram(entry.name)) continue;
    const folder = path.posix.dirname(entry.name);
    const files = folders.get(folder) ?? [];
    files.push({ name: path.posix.basename(entry.name), bytes: entryData(bytes, entry, MAX_PROGRAM, zip) });
    folders.set(folder, files);
  }
  return [...folders].flatMap(([folder, files]) => missingLibraries(files, `${path.basename(zip)}/${folder}`));
}

/**
 * What would not start on a fresh Windows, of what the installer carries.
 * @param {string} releaseDir Cargo's release folder, where the installer takes its files.
 * @param {string} plugins The built-in plugins' export the installer carries.
 * @param {string} [hooks]
 * @returns {string[]}
 */
export function shippedLibraryProblems(releaseDir, plugins, hooks = fs.readFileSync(HOOKS, "utf8")) {
  const programs = installedFiles(hooks).filter(isProgram).map((name) => ({ name, bytes: fs.readFileSync(path.join(releaseDir, name)) }));
  const packages = fs.readdirSync(path.join(plugins, "targets", "plugins"), { recursive: true, encoding: "utf8" }).filter((f) => f.endsWith(".zip")).sort();
  return [
    ...missingLibraries(programs, "the install folder"),
    ...packages.flatMap((f) => packageProblems(path.join(plugins, "targets", "plugins", f))),
  ];
}
