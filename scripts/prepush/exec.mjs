// Runs programs without a shell. On Windows pnpm, npm and npx are .cmd shims, which only cmd.exe
// starts: they go through `cmd.exe /d /s /c` and every argument must then be free of the characters
// cmd.exe would interpret (a refusal beats an injection). Elsewhere, and for every other program
// (cargo, git, node: real executables), the program is started directly.
import { spawnSync } from "node:child_process";

const SHIMS = new Set(["pnpm", "npm", "npx"]);
/** What an argument may hold to cross cmd.exe untouched: no space, quote, `& | < > ^ %` or `!`. */
const SAFE_ARG = /^[\w@+=:,./\\~-]+$/u;

/**
 * The program and arguments `spawn` takes to run `cmd args` on `platform`.
 * @param {string} cmd
 * @param {string[]} args
 * @param {string} [platform]
 * @returns {{ file: string, args: string[] }}
 * @throws {Error} on Windows, for a shim's argument cmd.exe could interpret.
 */
export function resolveCommand(cmd, args, platform = process.platform) {
  if (platform !== "win32" || !SHIMS.has(cmd)) return { file: cmd, args };
  const bad = args.find((a) => !SAFE_ARG.test(a));
  if (bad !== undefined) throw new Error(`refusing to pass ${JSON.stringify(bad)} to ${cmd} through cmd.exe`);
  return { file: "cmd.exe", args: ["/d", "/s", "/c", cmd, ...args] };
}

/**
 * Runs `cmd args` in `cwd` and waits.
 * @param {string} cmd
 * @param {string[]} args
 * @param {{ cwd: string, capture?: boolean }} opts `capture`: collect stdout instead of showing the output.
 * @returns {{ code: number, stdout: string, missing: boolean }} `missing`: the program was not found.
 */
export function run(cmd, args, { cwd, capture = false }) {
  const { file, args: argv } = resolveCommand(cmd, args);
  const r = spawnSync(file, argv, {
    cwd,
    encoding: "utf8",
    maxBuffer: 1 << 28,
    stdio: capture ? ["ignore", "pipe", "pipe"] : "inherit",
  });
  const missing = r.error !== undefined && "code" in r.error && r.error.code === "ENOENT";
  return { code: r.status ?? 1, stdout: r.stdout ?? "", missing };
}
