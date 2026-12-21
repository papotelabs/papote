// The environment prepush gives the programs it starts. An agent's command tool starts prepush
// with a narrow PATH (the folders of the programs that conversation already ran: often no
// System32, no Git) and, on Windows, maybe no PATHEXT nor ComSpec. So prepush finds its programs
// itself: PATH keeps what it holds and gains the folders where node, pnpm, cmd.exe, git and cargo
// are installed, when they exist. Pure functions: the caller passes the environment, the platform
// and the `exists` check.
import { posix, win32 } from "node:path";

/** Windows' own PATHEXT when the variable is not set. */
const WINDOWS_PATHEXT = [".COM", ".EXE", ".BAT", ".CMD"];

/**
 * @typedef {Record<string, string | undefined>} Env
 */

/**
 * The key `env` holds `name` under: Windows' names ignore case (`Path`, `PATH`).
 * @param {Env} env
 * @param {string} name
 * @param {string} platform
 */
function keyOf(env, name, platform) {
  if (platform !== "win32" || env[name] !== undefined) return name;
  const lower = name.toLowerCase();
  return Object.keys(env).find((k) => k.toLowerCase() === lower) ?? name;
}

/**
 * The value of `name` in `env`; unset and empty are both undefined.
 * @param {Env} env
 * @param {string} name
 * @param {string} platform
 * @returns {string | undefined}
 */
export function envValue(env, name, platform) {
  const value = env[keyOf(env, name, platform)];
  return value === undefined || value === "" ? undefined : value;
}

/**
 * The folders of `env`'s PATH, in order, empty entries left out.
 * @param {Env} env
 * @param {string} platform
 * @returns {string[]}
 */
export function pathFolders(env, platform) {
  const windows = platform === "win32";
  return (envValue(env, "PATH", platform) ?? "")
    .split(windows ? ";" : ":")
    .map((f) => (windows ? f.replaceAll('"', "") : f).trim())
    .filter((f) => f !== "");
}

/** A folder as compared with another: no trailing separator; on Windows, case and `/` ignored. */
function folderKey(/** @type {string} */ folder, /** @type {boolean} */ windows) {
  const trimmed = (windows ? win32.normalize(folder) : folder).replace(/[\\/]+$/u, "");
  return windows ? trimmed.toLowerCase() : trimmed;
}

/**
 * The full path of cmd.exe: `ComSpec`, else `<SystemRoot>\System32\cmd.exe`, else the bare name.
 * @param {Env} env a Windows environment
 */
export function cmdExe(env) {
  const root = envValue(env, "SystemRoot", "win32") ?? envValue(env, "windir", "win32");
  return envValue(env, "ComSpec", "win32") ?? (root === undefined ? "cmd.exe" : win32.join(root, "System32", "cmd.exe"));
}

/**
 * The folders where the steps' programs are installed, whether or not they exist.
 * @param {(name: string) => string | undefined} get
 * @param {boolean} windows
 * @param {string} execPath
 * @returns {string[]}
 */
function candidates(get, windows, execPath) {
  const p = windows ? win32 : posix;
  /** @param {string | undefined} base @param {string[]} rest */
  const under = (base, ...rest) => (base === undefined ? [] : [p.join(base, ...rest)]);
  const node = p.isAbsolute(execPath) ? [p.dirname(execPath)] : [];
  if (!windows) return [...node, ...under(get("HOME"), ".cargo", "bin")];
  const drive = get("SystemDrive");
  const programs = get("ProgramFiles") ?? (drive === undefined ? undefined : `${drive}\\Program Files`);
  return [
    ...node,
    ...under(get("APPDATA"), "npm"),
    ...under(get("PNPM_HOME")),
    ...under(get("LOCALAPPDATA"), "pnpm"),
    ...under(get("SystemRoot") ?? get("windir"), "System32"),
    ...under(programs, "Git", "cmd"),
    ...under(get("LOCALAPPDATA"), "Programs", "Git", "cmd"),
    ...under(get("USERPROFILE") ?? get("HOME"), ".cargo", "bin"),
  ];
}

/**
 * The environment for prepush's children: `env`, its PATH followed by the folders of node, npm's
 * and pnpm's shims, System32, Git and cargo that exist and that it lacks (on Unix: node's and
 * cargo's only); on Windows also a PATHEXT that lists `.CMD` and a ComSpec. Nothing PATH holds
 * is dropped or moved.
 * @param {{ env: Env, platform: string, execPath: string, exists: (path: string) => boolean }} host
 * @returns {{ env: Env, added: string[] }} `added`: the folders appended to PATH.
 */
export function childEnv({ env, platform, execPath, exists }) {
  const windows = platform === "win32";
  const get = (/** @type {string} */ name) => envValue(env, name, platform);
  /** @type {Env} */
  const out = { ...env };
  const held = new Set(pathFolders(env, platform).map((f) => folderKey(f, windows)));
  /** @type {string[]} */
  const added = [];
  for (const folder of candidates(get, windows, execPath)) {
    const key = folderKey(folder, windows);
    if (held.has(key) || !exists(folder)) continue;
    held.add(key);
    added.push(folder);
  }
  if (added.length > 0) {
    const current = get("PATH");
    out[keyOf(env, "PATH", platform)] = [...(current === undefined ? [] : [current]), ...added].join(windows ? ";" : ":");
  }
  if (!windows) return { env: out, added };
  const exts = (get("PATHEXT") ?? "").split(";").filter((e) => e !== "");
  const listed = new Set(exts.map((e) => e.toUpperCase()));
  if (!listed.has(".CMD")) {
    out[keyOf(env, "PATHEXT", platform)] = [...exts, ...WINDOWS_PATHEXT.filter((e) => !listed.has(e))].join(";");
  }
  const cmd = cmdExe(env);
  if (get("ComSpec") === undefined && win32.isAbsolute(cmd) && exists(cmd)) out[keyOf(env, "ComSpec", platform)] = cmd;
  return { env: out, added };
}

/**
 * Where PATH holds `name`, as cmd.exe looks for it: in each folder, the name with each PATHEXT
 * extension on Windows, the bare name elsewhere. Null when no folder has it.
 * @param {string} name a program name without folder
 * @param {Env} env
 * @param {string} platform
 * @param {(path: string) => boolean} exists
 * @returns {string | null}
 */
export function findProgram(name, env, platform, exists) {
  const windows = platform === "win32";
  const p = windows ? win32 : posix;
  const exts = windows ? (envValue(env, "PATHEXT", platform)?.split(";").filter((e) => e !== "") ?? WINDOWS_PATHEXT) : [""];
  for (const folder of pathFolders(env, platform)) {
    for (const ext of exts) {
      const file = p.join(folder, name + ext);
      if (exists(file)) return file;
    }
  }
  return null;
}
