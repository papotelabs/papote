// Microsoft's vcruntime140.dll, for the one program Papote ships and does not compile: rtk, whose
// ready-made rtk.exe imports it. Papote's own programs link it statically (the static_vcruntime
// crate). The Visual Studio that builds Papote brings the DLL under VC\Redist; Microsoft allows
// shipping the files of that folder, unmodified, in a program's own folder:
// https://learn.microsoft.com/visualstudio/releases/2022/redistribution

import fs from "node:fs";
import path from "node:path";
import { fail } from "./common.mjs";

export const VCRUNTIME = "vcruntime140.dll";

/** The folders of `dir` whose name matches `name`, as paths; none when it cannot be read. @param {string} dir @param {RegExp} name */
function folders(dir, name) {
  try {
    return fs.readdirSync(dir, { withFileTypes: true }).filter((e) => e.isDirectory() && name.test(e.name)).map((e) => path.join(dir, e.name));
  } catch {
    return [];
  }
}

/** Where Visual Studio installs. Not from ProgramFiles(x86) alone: a stripped environment lacks it. @param {NodeJS.ProcessEnv} env */
export function programFolders(env) {
  const drive = `${env.SystemDrive || "C:"}\\`;
  return [...new Set([env.ProgramFiles || `${drive}Program Files`, env["ProgramFiles(x86)"] || `${drive}Program Files (x86)`])];
}

/**
 * The newest x64 vcruntime140.dll of the installed Visual Studios (any year, any edition).
 * @param {string[]} roots The Program Files folders.
 */
export function findVcRuntime(roots) {
  const found = roots
    .flatMap((root) => folders(path.join(root, "Microsoft Visual Studio"), /^\d{4}$|^\d{2}$/))
    .flatMap((year) => folders(year, /./))
    .flatMap((edition) => folders(path.join(edition, "VC", "Redist", "MSVC"), /^\d+\.\d+\.\d+$/))
    .flatMap((version) => folders(path.join(version, "x64"), /^Microsoft\.VC\d+\.CRT$/).map((dir) => ({ version: path.basename(version), file: path.join(dir, VCRUNTIME) })))
    .filter((f) => fs.existsSync(f.file))
    .sort((a, b) => b.version.localeCompare(a.version, "en", { numeric: true }));
  const newest = found[0];
  if (!newest) fail(`no ${VCRUNTIME} under VC\\Redist\\MSVC of a Visual Studio in ${roots.join(" or ")}: install its "Desktop development with C++" workload`);
  return newest.file;
}
