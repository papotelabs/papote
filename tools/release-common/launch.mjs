// Starts a program with no shell option. A Windows `.cmd` or `.bat` shim (pnpm, npx) only cmd.exe
// starts: it goes through `cmd.exe /d /s /c "<line>"`, the line built here, and every argument must
// be free of what cmd.exe would interpret (a refusal beats an injection). Elsewhere, and for a real
// executable, the program is started directly. No import: scripts of any folder can use it.

/** What an argument may hold to cross cmd.exe untouched: no space, quote, `& | < > ^ %` or `!`. */
const SAFE_ARG = /^[\w@+=:,./\\~-]+$/u;

/**
 * What `spawn` takes to start `command args`: the program, its arguments and `windowsVerbatimArguments`.
 * @param {string} command a program, a path, or a path already wrapped in double quotes
 * @param {string[]} args
 * @param {boolean} viaCmd true for a Windows `.cmd` or `.bat` (ignored elsewhere)
 * @param {NodeJS.Platform} [platform]
 * @returns {{ file: string, args: string[], windowsVerbatimArguments: boolean }}
 * @throws {Error} when cmd.exe would interpret a character of the command or of an argument.
 */
export function launch(command, args, viaCmd, platform = process.platform) {
  if (!viaCmd || platform !== "win32") return { file: command, args, windowsVerbatimArguments: false };
  const bad = args.find((a) => !SAFE_ARG.test(a));
  if (bad !== undefined) throw new Error(`refusing to pass ${JSON.stringify(bad)} to ${command} through cmd.exe`);
  let program = command;
  if (!/^".*"$/su.test(program)) {
    if (/["%^&|<>!]/u.test(program)) throw new Error(`${command}: a path cmd.exe cannot be given safely`);
    if (/\s/u.test(program)) program = `"${program}"`;
  }
  const comspec = process.env.ComSpec || "cmd.exe";
  return { file: comspec, args: ["/d", "/s", "/c", `"${[program, ...args].join(" ")}"`], windowsVerbatimArguments: true };
}
