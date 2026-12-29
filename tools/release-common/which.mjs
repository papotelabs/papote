// The programs the release scripts start, found through PATH only. A bare `cargo` or `pnpm`
// started with the checkout as working folder is looked for in that folder first on Windows (by
// libuv and by cmd.exe), so a `cargo.exe` or `pnpm.cmd` dropped in the checkout would run instead.
// So every program is resolved here to an absolute path, from PATH's absolute entries; node is
// the one running this script (process.execPath).

import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fail } from "./common.mjs";

/**
 * The absolute path of `name` in the absolute folders of `env`'s PATH, or undefined. On Windows
 * each PATHEXT extension is tried (`.EXE` before `.CMD`, in PATHEXT's order) and the bare name
 * never, as `where` does.
 * @param {string} name @param {NodeJS.ProcessEnv} [env] @param {NodeJS.Platform} [platform]
 * @returns {string | undefined}
 */
export function which(name, env = process.env, platform = process.platform) {
  const win = platform === "win32";
  const p = win ? path.win32 : path.posix;
  const pathVar = win ? Object.entries(env).find(([k]) => k.toUpperCase() === "PATH")?.[1] : env.PATH;
  const exts = win ? (env.PATHEXT || ".COM;.EXE;.BAT;.CMD").split(";").filter((e) => e.startsWith(".")) : [""];
  for (const raw of (pathVar ?? "").split(win ? ";" : ":")) {
    const dir = raw.trim().replace(/^"(.*)"$/, "$1");
    if (dir === "" || !p.isAbsolute(dir)) continue;
    for (const ext of exts) {
      const file = p.join(dir, name + ext);
      try {
        const st = fs.statSync(file);
        if (!st.isFile()) continue;
        if (!win) fs.accessSync(file, fs.constants.X_OK);
        return file;
      } catch {
        // not here: the next folder
      }
    }
  }
  return undefined;
}

/**
 * cargo's absolute path: on PATH, else in rustup's own folder, `$CARGO_HOME/bin`, else
 * `<home>/.cargo/bin`: rustup installs it there and adds that folder to the PATH of a new login
 * only, so a shell or a sandbox started without it still has cargo there. An absolute folder only,
 * never one relative to the working folder; undefined when neither has it.
 * @param {NodeJS.ProcessEnv} [env] @param {NodeJS.Platform} [platform] @param {string} [home]
 * @returns {string | undefined}
 */
export function findCargo(env = process.env, platform = process.platform, home = os.homedir()) {
  const onPath = which("cargo", env, platform);
  if (onPath) return onPath;
  const p = platform === "win32" ? path.win32 : path.posix;
  const cargoHome = env.CARGO_HOME?.trim() || (home ? p.join(home, ".cargo") : "");
  if (cargoHome === "" || !p.isAbsolute(cargoHome)) return undefined;
  return which("cargo", { PATH: p.join(cargoHome, "bin"), PATHEXT: env.PATHEXT }, platform);
}

/**
 * `env` with `dir` first on its PATH (the key as `env` spells it on Windows, `Path` often).
 * @param {NodeJS.ProcessEnv} env @param {string} dir @param {NodeJS.Platform} [platform]
 */
export function withFirstOnPath(env, dir, platform = process.platform) {
  const win = platform === "win32";
  const key = (win ? Object.keys(env).find((k) => k.toUpperCase() === "PATH") : undefined) ?? "PATH";
  const rest = env[key];
  return { ...env, [key]: rest ? `${dir}${win ? ";" : ":"}${rest}` : dir };
}

/**
 * When `env`'s PATH has no cargo but rustup's folder does ([`findCargo`]), puts that folder first
 * on `env`'s PATH, in place, so every step started with it finds cargo, and the programs those
 * start too (the Tauri CLI, the plugins' builds). Returns the folder added; undefined when PATH
 * had cargo already, or nowhere has it (the step that needs it then says so).
 * @param {NodeJS.ProcessEnv} [env] @param {NodeJS.Platform} [platform] @param {string} [home]
 * @returns {string | undefined}
 */
export function putCargoOnPath(env = process.env, platform = process.platform, home = os.homedir()) {
  if (which("cargo", env, platform)) return undefined;
  const found = findCargo(env, platform, home);
  if (!found) return undefined;
  const dir = (platform === "win32" ? path.win32 : path.posix).dirname(found);
  const next = withFirstOnPath(env, dir, platform);
  for (const [k, v] of Object.entries(next)) if (env[k] !== v) env[k] = v;
  return dir;
}

/**
 * How to start `name`: its absolute path, and whether it needs a shell (a Windows `.cmd` or
 * `.bat`, which Node starts only through cmd.exe; the path is then quoted). Fails when PATH has none.
 * @param {string} name @param {NodeJS.ProcessEnv} [env]
 * @returns {{ command: string, shell: boolean }}
 */
export function tool(name, env = process.env) {
  if (name === "node") return { command: process.execPath, shell: false };
  const found = which(name, env);
  if (!found) fail(`${name} is not on PATH`);
  const shell = process.platform === "win32" && /\.(cmd|bat)$/i.test(found);
  if (shell && /["%^&|<>]/.test(found)) fail(`${found}: a path cmd.exe cannot be given safely`);
  return { command: shell ? `"${found}"` : found, shell };
}

/**
 * The absolute path of the executable `name` (cargo also in rustup's folder), found in PATH's
 * absolute folders, never in the working folder, for a `spawnSync` with no shell. Fails when none.
 * @param {string} name @param {NodeJS.ProcessEnv} [env]
 * @returns {string}
 */
export function programPath(name, env = process.env) {
  const found = name === "cargo" ? findCargo(env) : which(name, env);
  if (!found) fail(`${name} is not on PATH`);
  return found;
}

/** Variables that hold a credential: `*_TOKEN`, `*_PASSWORD`, `*_PASSWD`, `*_SECRET` (GITHUB_TOKEN, GH_TOKEN, NPM_TOKEN…). */
export const SECRET_VARIABLE = /(^|_)(TOKEN|PASSWORD|PASSWD|SECRET)$/;

/**
 * `env` without any credential variable, for a step that compiles or runs code it did not write
 * (cargo build scripts, pnpm lifecycle scripts): only the step that needs a secret gets it.
 * @param {NodeJS.ProcessEnv} env
 * @returns {NodeJS.ProcessEnv}
 */
export function withoutSecrets(env) {
  /** @type {NodeJS.ProcessEnv} */
  const out = {};
  for (const [k, v] of Object.entries(env)) if (!SECRET_VARIABLE.test(k.toUpperCase())) out[k] = v;
  return out;
}

/**
 * `env` for a child the release starts: on Windows, NoDefaultCurrentDirectoryInExePath makes
 * cmd.exe (a `.cmd` shim, pnpm's scripts) look for programs on PATH only, not in its working folder.
 * @param {NodeJS.ProcessEnv} env
 */
export function pathOnlyEnv(env) {
  return process.platform === "win32" ? { ...env, NoDefaultCurrentDirectoryInExePath: "1" } : { ...env };
}
