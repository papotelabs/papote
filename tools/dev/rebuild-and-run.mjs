// Rebuilds everything the dev loop runs, then starts the dev loop (shell/scripts/papote-app-dev.mjs).
//
// Meant as the Runner script "rebuild-restart-all": the Runner's Restart on it stops the running
// Papote (the Runner kills the whole process tree), installs the workspace's packages, rebuilds
// the plugins, the Rust binaries and the pinned rtk, the same steps as the loop's own "Rebuild and
// restart", and starts Papote again.
// If a step fails, the script ends with its exit code and Papote is not started.
//
// Run it from anywhere: paths come from the script's location. Lines of its own start `[rebuild]`.

import { spawn } from "node:child_process";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { launch } from "../release-common/launch.mjs";

const repoDir = fileURLToPath(new URL("../..", import.meta.url)).replace(/[\\/]$/, "");

/** Runs a step with inherited output; resolves its exit code. */
function run(command, args, { viaCmd = false, cwd = repoDir } = {}) {
  console.log(`[rebuild] ${[command, ...args].join(" ")}`);
  return new Promise((resolve) => {
    const l = launch(command, args, viaCmd);
    const child = spawn(l.file, l.args, { cwd, stdio: "inherit", windowsHide: true, windowsVerbatimArguments: l.windowsVerbatimArguments });
    child.on("error", (error) => {
      console.error(`[rebuild] could not start ${command}: ${error.message}`);
      resolve(1);
    });
    child.on("close", (code) => resolve(code ?? 1));
  });
}

const steps = [
  // A pull can bring new workspace packages (a new plugin) whose node_modules do not exist yet;
  // a lockfile-exact install is a no-op of a second or two when nothing changed.
  ["pnpm", ["install", "--frozen-lockfile", "--prefer-offline"], { viaCmd: true }],
  ["pnpm", ["build:plugins"], { viaCmd: true }],
  ["cargo", ["build", "-p", "papote-server", "-p", "papote-plugin-runner", "-p", "papote-app"]],
  [process.execPath, [join(repoDir, "tools", "rtk", "fetch.mjs"), "debug", "--optional"]],
];

for (const [command, args, options] of steps) {
  const code = await run(command, args, options);
  if (code !== 0) {
    console.error(`[rebuild] failed (exit code ${code}); Papote not started.`);
    process.exit(code);
  }
}

console.log("[rebuild] rebuilt; starting the dev loop.");
process.exit(await run(process.execPath, [join(repoDir, "shell", "scripts", "papote-app-dev.mjs")]));
