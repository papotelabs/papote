// Runs programs without a shell. On Windows pnpm, npm and npx are .cmd shims, which only cmd.exe
// starts: they go through `<cmd.exe's full path> /d /s /c` and every argument must then be free of
// the characters cmd.exe would interpret (a refusal beats an injection). Elsewhere, and for every
// other program (cargo, git, node: real executables), the program is started directly. Every child
// gets the environment of childEnv.mjs, so a narrow PATH still finds the steps' programs.
import { spawnSync } from "node:child_process";
import { existsSync } from "node:fs";
import { childEnv, cmdExe, findProgram, pathFolders } from "./childEnv.mjs";

const SHIMS = new Set(["pnpm", "npm", "npx"]);
/** What an argument may hold to cross cmd.exe untouched: no space, quote, `& | < > ^ %` or `!`. */
const SAFE_ARG = /^[\w@+=:,./\\~-]+$/u;

/**
 * The program and arguments `spawn` takes to run `cmd args` on `platform`.
 * @param {string} cmd
 * @param {string[]} args
 * @param {string} [platform]
 * @param {import("./childEnv.mjs").Env} [env] where cmd.exe's path is read (`ComSpec`, `SystemRoot`).
 * @returns {{ file: string, args: string[] }}
 * @throws {Error} on Windows, for a shim's argument cmd.exe could interpret.
 */
export function resolveCommand(cmd, args, platform = process.platform, env = process.env) {
  if (platform !== "win32" || !SHIMS.has(cmd)) return { file: cmd, args };
  const bad = args.find((a) => !SAFE_ARG.test(a));
  if (bad !== undefined) throw new Error(`refusing to pass ${JSON.stringify(bad)} to ${cmd} through cmd.exe`);
  return { file: cmdExe(env), args: ["/d", "/s", "/c", cmd, ...args] };
}

/** @type {import("./childEnv.mjs").Env | undefined} */
let prepared;

/** The environment of every child, built once from this process's. */
export function stepEnv() {
  prepared ??= childEnv({ env: process.env, platform: process.platform, execPath: process.execPath, exists: existsSync }).env;
  return prepared;
}

/**
 * Runs `cmd args` in `cwd` and waits.
 * @param {string} cmd
 * @param {string[]} args
 * @param {{ cwd: string, capture?: boolean }} opts `capture`: collect stdout instead of showing the output.
 * @returns {{ code: number, stdout: string, missing: boolean, program: string, searched: string[] }}
 * `missing`: `program` (`cmd`, or cmd.exe for a shim) was not found in the `searched` folders of PATH.
 */
export function run(cmd, args, { cwd, capture = false }) {
  const env = stepEnv();
  const searched = pathFolders(env, process.platform);
  const { file, args: argv } = resolveCommand(cmd, args, process.platform, env);
  // cmd.exe answers a missing shim with exit code 1, like a failed step: look for it first.
  if (file !== cmd && findProgram(cmd, env, process.platform, existsSync) === null) {
    return { code: 1, stdout: "", missing: true, program: cmd, searched };
  }
  const r = spawnSync(file, argv, {
    cwd,
    env,
    encoding: "utf8",
    maxBuffer: 1 << 28,
    stdio: capture ? ["ignore", "pipe", "pipe"] : "inherit",
  });
  const missing = r.error !== undefined && "code" in r.error && r.error.code === "ENOENT";
  return { code: r.status ?? 1, stdout: r.stdout ?? "", missing, program: file, searched };
}

/**
 * The notes of a program that could not be started: its name and where it was looked for.
 * @param {{ program: string, searched: string[] }} r a `run` result with `missing`
 * @returns {string[]}
 */
export function missingNotes(r) {
  return [`${r.program} was not found on PATH`, `folders searched: ${r.searched.length > 0 ? r.searched.join("; ") : "none (PATH is empty)"}`];
}
