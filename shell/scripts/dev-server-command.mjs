// What `pnpm dev` (papote-dev.mjs) runs to get a papote-server, apart from the script so a test
// can read it.

/**
 * What a server needs built. papote-server starts the wasm plugins through papote-plugin-runner,
 * which it looks for beside its own executable, and `cargo run -p papote-server` builds the
 * server alone: in a fresh target folder every plugin tab would show "failed".
 */
export const SERVER_PACKAGES = ["papote-server", "papote-plugin-runner"];

/**
 * @typedef {[command: string, args: string[]]} Command
 */

/**
 * The commands that start the server: `build` first (null when the caller built it and gave
 * `serverExe`), then `run` with the server's own arguments.
 * @param {string} serverExe the caller's executable, "" for cargo's
 * @param {readonly string[]} serverArgs
 * @returns {{ build: Command | null, run: Command }}
 */
export function serverCommands(serverExe, serverArgs) {
  if (serverExe) return { build: null, run: [serverExe, [...serverArgs]] };
  return {
    build: ["cargo", ["build", "-q", ...SERVER_PACKAGES.flatMap((name) => ["-p", name])]],
    run: ["cargo", ["run", "-q", "-p", "papote-server", "--", ...serverArgs]],
  };
}
