// The desktop app's dev loop: runs Papote with `tauri dev --no-watch` and, when Papote asks
// (its "Rebuild and restart", crates/papote-app/src/dev_loop.rs), rebuilds and relaunches it.
//
// Papote is developed by agents running inside Papote, so nothing here rebuilds on a file
// change: a half-done edit never kills the app an agent works in. Instead:
//
// 1. Deletes a stale `<target>/papote-dev-loop/restart-request`, then starts
//    `tauri dev --no-watch` from crates/papote-app with `PAPOTE_DEV_LOOP_REQUEST` set to that
//    file's absolute path. The app writes the file, then exits, to ask for a rebuild.
// 2. When tauri dev exits: without the file, the person closed Papote, and the script ends
//    with tauri's exit code. With it, the file is deleted and `pnpm install --frozen-lockfile
//    --prefer-offline` (a pull may bring a new plugin), `pnpm build:plugins`, then
//    `cargo build -p papote-server -p papote-plugin-runner -p papote-app` and
//    `node tools/rtk/fetch.mjs debug --optional` (the pinned rtk beside the server) run, their output
//    shown with a `[build]` prefix; on success tauri dev starts again.
// 3. If the rebuild fails, its output goes to `<target>/papote-dev-loop/build-failed.log`
//    and the last binaries that built run instead (only when they are one set: if the server or
//    plugin runner was rebuilt but papote-app was not, the old app could not be trusted to speak
//    the new server's protocol, so the loop reports that and ends; `built-ok` marks the last
//    build that finished), so the person is never left without Papote:
//    Vite (tauri.conf.json's beforeDevCommand, without its cargo build) and
//    `<target>/debug/papote-app.exe` itself (tauri dev would recompile, and fail), with
//    `PAPOTE_DEV_LOOP_BUILD_FAILED` set to the log's path. The debug exe loads the devUrl (no
//    `custom-protocol` feature) and starts the papote-server beside it. The next rebuild that
//    succeeds goes back to tauri dev without that variable.
//
// Vite does not watch either: with that variable set, vite.config.ts turns off its file watcher
// and HMR (scripts/dev-server-options.mjs), so a half-done edit never reloads the open window, and
// serves every shell source from the copy it read at its start (scripts/dev-source-snapshot.mjs),
// so a module first asked for late (a lazy page) is of the same version as the rest. Shell changes
// arrive when the loop restarts, Vite with it; a manual reload serves the start's files again.
//
// Ctrl+C, or the Runner stopping the script, stops the children it started by their PIDs
// (`taskkill /PID <pid> /T /F` on Windows), never by name. Lines of its own start `[dev-loop]`.
// `<target>` is cargo's target folder, as `cargo metadata` reports it (`<repo>/../papote-target`,
// build.target-dir of .cargo/config.toml, unless CARGO_TARGET_DIR says otherwise).
// Run it from anywhere: paths come from the script's location. `runDevLoop` takes its process
// starter as an argument, so test/scripts/papote-app-dev.test.ts drives it with stubs.

import { spawn, spawnSync } from "node:child_process";
import { existsSync, mkdirSync, readFileSync, rmSync, statSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { cargoTargetDir } from "../../tools/cargo-target-dir.mjs";
import { launch } from "../../tools/release-common/launch.mjs";

/** The variable naming the request file (crates/papote-app/src/dev_loop.rs). */
export const REQUEST_VAR = "PAPOTE_DEV_LOOP_REQUEST";
/** The variable naming the failed build's log. */
export const BUILD_FAILED_VAR = "PAPOTE_DEV_LOOP_BUILD_FAILED";
/** How long the fallback waits for Vite to answer. */
const VITE_WAIT_MS = 120_000;
/** How long the fallback waits for the previous dev server to let go of its port. */
const PORT_FREE_WAIT_MS = 10_000;

/**
 * @typedef {"tauri" | "install" | "plugins" | "cargo" | "rtk" | "vite" | "app"} Role
 * @typedef {object} ProcSpec A process the loop starts.
 * @property {Role} role
 * @property {string} command
 * @property {string[]} args
 * @property {string} cwd
 * @property {NodeJS.ProcessEnv} env
 * @property {boolean} [viaCmd] A Windows .cmd shim (`pnpm`), started through cmd.exe /d /s /c.
 * @property {(text: string) => void} [onOutput] Its stdout and stderr, piped here; else inherited.
 * @typedef {object} Proc A started process.
 * @property {Promise<number>} exited Its exit code (1 when killed by a signal or not started).
 * @property {() => void} stop Stops it and its children.
 * @typedef {object} LoopOptions
 * @property {string} repoDir The repository's root.
 * @property {string} targetDir Cargo's target folder (`cargo metadata`'s target_directory).
 * @property {(spec: ProcSpec) => Proc} start Starts a process.
 * @property {(url: string, up: boolean, ms: number, gone?: Promise<unknown>) => Promise<boolean>} waitForUrl
 *   Resolves true once `url` answers (`up`) or stops answering (`!up`) within `ms`; false on
 *   timeout, or once `gone` settles.
 * @property {(line: string, tag?: string) => void} say Prints a line: the loop's own, or one of the
 *   rebuild's output (`tag` "build").
 * @property {NodeJS.ProcessEnv} env The environment the children inherit.
 * @property {string} devUrl tauri.conf.json's build.devUrl.
 * @property {string} [appExe] The debug app; `<targetDir>/debug/papote-app(.exe)` by default.
 * @property {string[]} [binaries] The debug binaries that must be one build (app, server, runner);
 *   `<targetDir>/debug/papote-{app,server,plugin-runner}(.exe)` by default.
 */

/** The loop's files under `<targetDir>/papote-dev-loop/`. @param {string} targetDir */
export function loopPaths(targetDir) {
  const dir = join(targetDir, "papote-dev-loop");
  return { dir, request: join(dir, "restart-request"), failedLog: join(dir, "build-failed.log"), built: join(dir, "built-ok") };
}

/** Removes a file, ignoring one already gone. @param {string} path */
function remove(path) {
  rmSync(path, { force: true });
}

/**
 * Runs the loop until Papote is closed without a request (its exit code), or `stop()` is called.
 * @param {LoopOptions} o
 */
export function runDevLoop(o) {
  const paths = loopPaths(o.targetDir);
  const appExe = o.appExe ?? join(o.targetDir, "debug", `papote-app${process.platform === "win32" ? ".exe" : ""}`);
  const exe = process.platform === "win32" ? ".exe" : "";
  const binaries = o.binaries ?? [appExe, ...["papote-server", "papote-plugin-runner"].map((n) => join(o.targetDir, "debug", n + exe))];
  /** @type {Set<Proc>} */
  const live = new Set();
  let stopping = false;

  /** @param {ProcSpec} spec */
  function start(spec) {
    const proc = o.start(spec);
    live.add(proc);
    if (stopping) proc.stop();
    void proc.exited.finally(() => live.delete(proc));
    return proc;
  }

  /** The children's environment, the loop's two variables set as asked. @param {string | null} failedLog */
  function childEnv(failedLog) {
    /** @type {NodeJS.ProcessEnv} */
    const env = Object.fromEntries(Object.entries(o.env).filter(([name]) => name !== BUILD_FAILED_VAR));
    env[REQUEST_VAR] = paths.request;
    if (failedLog !== null) env[BUILD_FAILED_VAR] = failedLog;
    return env;
  }

  /** `tauri dev --no-watch`, from crates/papote-app. @param {NodeJS.ProcessEnv} env */
  function runTauri(env) {
    o.say("starting Papote (tauri dev --no-watch)…");
    return start({
      role: "tauri",
      command: process.execPath,
      args: [join(o.repoDir, "shell", "node_modules", "@tauri-apps", "cli", "tauri.js"), "dev", "--no-watch"],
      cwd: join(o.repoDir, "crates", "papote-app"),
      env,
    }).exited;
  }

  /**
   * The binaries that exist and are older than the last finished build (or, with none, than the app):
   * a newer one came from a build that failed after it, so the set is mixed.
   */
  function mixedBinaries() {
    const mtime = (/** @type {string} */ p) => (existsSync(p) ? statSync(p).mtimeMs : null);
    const reference = mtime(paths.built) ?? mtime(appExe) ?? 0;
    return binaries.filter((b) => (mtime(b) ?? 0) > reference + 1000);
  }

  /** The last binaries that built: Vite, then the debug exe. @param {NodeJS.ProcessEnv} env */
  async function runFallback(env) {
    if (!existsSync(appExe)) {
      o.say(`no app has ever built (${appExe} is missing): fix the build, then start the loop again.`);
      return 1;
    }
    const mixed = mixedBinaries();
    if (mixed.length > 0) {
      o.say(`the build failed after ${mixed.join(", ")} was rebuilt, so the binaries are not one set and the old app may not match the new server: not starting it. Fix the build, then start the loop again.`);
      return 1;
    }
    // tauri dev stops its Vite on exit; give it time to let go of the port.
    const reuse = !(await o.waitForUrl(o.devUrl, false, PORT_FREE_WAIT_MS));
    if (stopping) return 1;
    if (reuse) o.say(`${o.devUrl} still answers; reusing that dev server (not starting another).`);
    else o.say("starting the shell's Vite…");
    const vite = reuse ? null : start({
      role: "vite",
      command: process.execPath,
      args: [join(o.repoDir, "shell", "node_modules", "vite", "bin", "vite.js")],
      cwd: join(o.repoDir, "shell"),
      env,
    });
    const up = vite === null || (await o.waitForUrl(o.devUrl, true, VITE_WAIT_MS, vite.exited));
    if (stopping) return 1;
    if (vite !== null && !up && !(await o.waitForUrl(o.devUrl, true, 0))) {
      o.say(`the shell's dev server never answered on ${o.devUrl}; cannot start Papote.`);
      vite.stop();
      await vite.exited;
      return 1;
    }
    o.say(`starting the last Papote that built (${appExe})…`);
    const app = start({ role: "app", command: appExe, args: [], cwd: join(o.repoDir, "crates", "papote-app"), env });
    const code = await app.exited;
    if (vite !== null) {
      vite.stop();
      await vite.exited;
    }
    return code;
  }

  /** `pnpm install`, `pnpm build:plugins`, then the cargo build; the output of both, prefixed, and kept. */
  async function rebuild() {
    let output = "";
    let pending = "";
    /** @param {string} text */
    const onOutput = (text) => {
      output += text;
      const lines = (pending + text).split(/\r?\n/);
      pending = lines.pop() ?? "";
      for (const line of lines) o.say(line, "build");
    };
    const flush = () => {
      if (pending) o.say(pending, "build");
      pending = "";
    };
    /** @type {ProcSpec[]} */
    const steps = [
      // A pull can bring a new workspace package (a plugin) with no node_modules yet; Papote and
      // Vite have exited by now, so nothing holds node_modules. A no-op when nothing changed.
      { role: "install", command: "pnpm", args: ["install", "--frozen-lockfile", "--prefer-offline"], cwd: o.repoDir, env: o.env, viaCmd: true, onOutput },
      { role: "plugins", command: "pnpm", args: ["build:plugins"], cwd: o.repoDir, env: o.env, viaCmd: true, onOutput },
      { role: "cargo", command: "cargo", args: ["build", "-p", "papote-server", "-p", "papote-plugin-runner", "-p", "papote-app"], cwd: o.repoDir, env: o.env, onOutput },
      // The pinned rtk beside papote-server; a failure only warns. CARGO_TARGET_DIR passes through o.env.
      { role: "rtk", command: process.execPath, args: [join(o.repoDir, "tools", "rtk", "fetch.mjs"), "debug", "--optional"], cwd: o.repoDir, env: o.env, onOutput },
    ];
    for (const step of steps) {
      const shown = [step.command, ...step.args].join(" ");
      o.say(`rebuilding: ${shown}`);
      output += `> ${shown}\n`;
      const code = await start(step).exited;
      flush();
      if (stopping) return { ok: false, output };
      if (code !== 0) {
        output += `\n${shown} failed (exit code ${code}).\n`;
        return { ok: false, output };
      }
    }
    return { ok: true, output };
  }

  async function loop() {
    mkdirSync(paths.dir, { recursive: true });
    remove(paths.request);
    /** @type {string | null} */
    let failedLog = null;
    for (;;) {
      const env = childEnv(failedLog);
      const code = failedLog === null ? await runTauri(env) : await runFallback(env);
      if (stopping) return code;
      if (!existsSync(paths.request)) {
        o.say(`Papote closed (exit code ${code}).`);
        return code;
      }
      remove(paths.request);
      o.say("Papote asked to be rebuilt and restarted.");
      // The app that just ran was built with the binaries beside it: they are one set as of now.
      if (failedLog === null) writeFileSync(paths.built, "");
      const built = await rebuild();
      if (stopping) return 1;
      if (built.ok) {
        o.say("rebuilt.");
        writeFileSync(paths.built, "");
        remove(paths.failedLog);
        failedLog = null;
      } else {
        writeFileSync(paths.failedLog, built.output);
        failedLog = paths.failedLog;
        o.say(`the rebuild failed; its output is in ${paths.failedLog}. Starting the last Papote that built.`);
      }
    }
  }

  return {
    done: loop(),
    /** Stops every child the loop started; `done` then resolves. */
    stop() {
      stopping = true;
      for (const proc of live) proc.stop();
    },
    /** How many children run now (for tests). */
    live: () => live.size,
  };
}

/** Kills a process tree by its PID. @param {number} pid */
export function killTree(pid) {
  if (process.platform === "win32") {
    spawnSync("taskkill", ["/PID", String(pid), "/T", "/F"], { stdio: "ignore", windowsHide: true });
  } else {
    try { process.kill(-pid, "SIGTERM"); } catch { try { process.kill(pid, "SIGTERM"); } catch { /* gone */ } }
  }
}

/** Starts a real process. @param {ProcSpec} spec @returns {Proc} */
export function startProcess(spec) {
  const { onOutput } = spec;
  // `viaCmd`: a Windows .cmd shim (pnpm), started through cmd.exe /d /s /c, with no shell option.
  const l = launch(spec.command, spec.args, spec.viaCmd ?? false);
  const child = spawn(l.file, l.args, {
    cwd: spec.cwd,
    env: spec.env,
    windowsVerbatimArguments: l.windowsVerbatimArguments,
    stdio: onOutput ? ["ignore", "pipe", "pipe"] : "inherit",
    // Its own group off Windows, so the whole tree can be signalled.
    detached: process.platform !== "win32",
    windowsHide: true,
  });
  if (onOutput) {
    child.stdout?.on("data", (/** @type {Buffer} */ chunk) => { onOutput(chunk.toString("utf8")); });
    child.stderr?.on("data", (/** @type {Buffer} */ chunk) => { onOutput(chunk.toString("utf8")); });
  }
  const exited = new Promise((resolve) => {
    child.on("error", (error) => {
      console.error(`[dev-loop] could not start ${spec.command}: ${error.message}`);
      resolve(1);
    });
    child.on("close", (code) => { resolve(code ?? 1); });
  });
  return {
    exited: /** @type {Promise<number>} */ (exited),
    stop() {
      if (child.pid !== undefined && child.exitCode === null && child.signalCode === null) killTree(child.pid);
    },
  };
}

/** Polls `url` until it answers (`up`) or stops answering. @type {LoopOptions["waitForUrl"]} */
export async function waitForUrl(url, up, ms, gone) {
  let settled = false;
  void gone?.finally(() => { settled = true; });
  const until = Date.now() + ms;
  for (;;) {
    const answers = await globalThis.fetch(url, { signal: globalThis.AbortSignal.timeout(2000) }).then((r) => { void r.body?.cancel(); return true; }, () => false);
    if (answers === up) return true;
    if (settled || Date.now() >= until) return false;
    await new Promise((resolve) => setTimeout(resolve, 250));
  }
}

/** The dev server's address, from tauri.conf.json. @param {string} repoDir */
function readDevUrl(repoDir) {
  /** @type {unknown} */
  const conf = JSON.parse(readFileSync(join(repoDir, "crates", "papote-app", "tauri.conf.json"), "utf8"));
  const build = typeof conf === "object" && conf !== null && "build" in conf ? conf.build : null;
  const url = typeof build === "object" && build !== null && "devUrl" in build ? build.devUrl : null;
  return typeof url === "string" ? url : "http://127.0.0.1:1420";
}

async function main() {
  const repoDir = fileURLToPath(new URL("../..", import.meta.url)).replace(/[\\/]$/, "");
  const loop = runDevLoop({
    repoDir,
    targetDir: cargoTargetDir(repoDir),
    start: startProcess,
    waitForUrl,
    say: (line, tag = "dev-loop") => { console.log(`[${tag}] ${line}`); },
    env: process.env,
    devUrl: readDevUrl(repoDir),
  });
  const stop = () => {
    console.log("[dev-loop] stopping.");
    loop.stop();
  };
  process.on("SIGINT", stop);
  process.on("SIGTERM", stop);
  process.on("SIGHUP", stop);
  // An exit by any other road still takes the children with it.
  process.on("exit", () => { loop.stop(); });
  process.exit(await loop.done);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) await main();
