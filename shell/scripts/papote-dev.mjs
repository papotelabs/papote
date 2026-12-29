// `pnpm dev`: the shell in a plain browser, without the Tauri app.
//
// 1. Starts Vite on 127.0.0.1:1420 at once, so the page can show the boot screen while the
//    server starts (and compiles, the first time).
// 2. Builds papote-server and papote-plugin-runner (`cargo build`; dev-server-command.mjs says
//    why both), then makes a per-launch token (64 lowercase hex characters) and starts `cargo
//    run -p papote-server` with the demo provider (no API key), allowing the Vite page's origins,
//    writes the token to its stdin and keeps stdin open (the server exits when it closes).
// 3. Reads its start-up lines (crates/papote-core/src/boot.rs) up to `{"event":"ready",...}`
//    into a boot status (dev-boot.mjs), served at `GET /__papote/boot` in the app's
//    `BootStatus` shape. Once ready, PAPOTE_DEV_PORT and PAPOTE_DEV_TOKEN are set, the
//    dev-only launch module (vite.config.ts, src/api/launch.ts) is invalidated and the page
//    reloads with them.
// 4. If the server cannot be built or start, or stops, the status says why and nothing restarts by itself:
//    `POST /__papote/boot/retry` starts it again (new token, reload once ready);
//    `POST /__papote/boot/open-logs` opens the log file with the system's default program.
//    Both need the header `X-Papote-Dev: 1`.
//
// The server's stderr goes to this terminal and, with the start-up lines, to
// `<data dir>/papote.log` (written afresh each run). The token is never printed. Ctrl+C stops
// both. Options: --provider anthropic (needs ANTHROPIC_API_KEY), or --provider auto to pass none
// and let the server detect and choose as the app does (Settings › Providers & models can then
// change the default), --data-dir <dir>, --port <n> (Vite's). Before all this, stale build output
// in cargo's target folder (../papote-target, beside the repository) is removed and each Cargo target folder there capped at PAPOTE_TARGET_MAX_GB
// (default 30, 0 for no cap) (scripts/clean-target.mjs); PAPOTE_SKIP_CLEANUP=1 skips that.
// For a caller that built the server itself (tools/dev/worktree-preview.mjs): --server-exe <path>
// runs that executable instead of the cargo build and `cargo run -p papote-server`
// (papote-plugin-runner must sit beside it), --plugins-dir <dir> is passed to the server, and --exit-on-stdin-close stops all of
// it when this script's stdin closes (its caller died). None of them is used by default.

import { spawn } from "node:child_process";
import { randomBytes } from "node:crypto";
import { createWriteStream, mkdirSync } from "node:fs";
import { join } from "node:path";
import { fileURLToPath } from "node:url";
import { createServer } from "vite";
import { cargoTargetDir } from "../../tools/cargo-target-dir.mjs";
import { cleanTarget } from "./clean-target.mjs";
import { DevBoot, MAX_LINE } from "./dev-boot.mjs";
import { SERVER_PACKAGES, serverCommands } from "./dev-server-command.mjs";

/** @typedef {import("node:child_process").ChildProcessWithoutNullStreams} Child */
/** @typedef {import("../../bindings/BootFailure").BootFailure} BootFailure */

// This copy keeps HMR: the desktop dev loop's variable (inherited when an agent starts it from inside
// Papote) would switch the watcher off in vite.config.ts.
delete process.env.PAPOTE_DEV_LOOP_REQUEST;

/** @param {string} name @param {string} fallback */
function option(name, fallback) {
  const i = process.argv.indexOf(`--${name}`);
  const value = i >= 0 ? process.argv[i + 1] : undefined;
  return value ?? fallback;
}

/**
 * Vite's port: 1420, or `--port <n>` / `PAPOTE_VITE_PORT` to run beside another copy (the
 * desktop app's dev server). The option is for callers that cannot set a variable (an agent).
 */
const VITE_PORT = Number(option("port", "")) || Number(process.env.PAPOTE_VITE_PORT) || 1420;
const LAUNCH_MODULE = "\0virtual:papote-dev-launch";
const shellDir = fileURLToPath(new URL("..", import.meta.url));
const repoDir = fileURLToPath(new URL("../..", import.meta.url));

// Stale build output first (clean-target.mjs), before our own cargo run starts building;
// PAPOTE_SKIP_CLEANUP=1 skips it. A failure never stops Papote from starting.
if (process.env.PAPOTE_SKIP_CLEANUP !== "1") {
  await cleanTarget({ repoDir }).catch((/** @type {unknown} */ error) => {
    console.error(`papote dev: cleanup failed, starting anyway (${error instanceof Error ? error.message : String(error)})`);
  });
}

const provider = option("provider", "demo");
// The default is asked of cargo only when no folder is given.
const dataDir = option("data-dir", "") || join(cargoTargetDir(repoDir), "papote-dev-data");
const serverExe = option("server-exe", "");
const pluginsDir = option("plugins-dir", "");
mkdirSync(dataDir, { recursive: true });
const logPath = join(dataDir, "papote.log");
const logFile = createWriteStream(logPath, { flags: "w" });

/** @param {number} atMs @param {string} source @param {string} text */
function writeLog(atMs, source, text) {
  // eslint-disable-next-line no-control-regex
  const clean = text.replace(/[\u0000-\u0008\u000a-\u001f\u007f]/g, " ").slice(0, 4000);
  logFile.write(`${new Date(atMs).toISOString()}  ${source.padEnd(9)}  ${clean}\n`);
}

const boot = new DevBoot(logPath, (line) => { writeLog(line.atMs, line.source, line.text); });

const serverArgs = [
  "--data-dir", dataDir,
  "--exit-on-stdin-close",
  // `auto`: no force, so the server chooses (and the person can, on Providers & models).
  ...(provider === "auto" ? [] : ["--provider", provider]),
  "--allow-origin", `http://127.0.0.1:${VITE_PORT}`,
  "--allow-origin", `http://localhost:${VITE_PORT}`,
  ...(pluginsDir ? ["--plugins-dir", pluginsDir] : []),
];
const plan = serverCommands(serverExe, serverArgs);

/** @type {Child | null} */
let server = null;
/** The cargo build before the server, while it runs. */
/** @type {import("node:child_process").ChildProcess | null} */
let building = null;
let stopping = false;

/** A child's stderr: to this terminal and to the log file. */
function passStderr(/** @type {Buffer} */ chunk) {
  process.stderr.write(chunk);
  for (const line of chunk.toString("utf8").split(/\r?\n/)) if (line) writeLog(Date.now(), "stderr", line);
}

/** @param {BootFailure} failure */
function fail(failure) {
  if (boot.phase.kind === "failed") return;
  boot.gaveUp(failure);
  console.error(`papote dev: Papote couldn't start: ${failure.reason} Retry from the page, or Ctrl+C.`);
}

/**
 * A new attempt: builds what the server needs (unless the caller gave its executable), then
 * starts it. The boot status says "starting" all along, with a log line for the build.
 */
function startServer() {
  boot.attemptBegins();
  delete process.env.PAPOTE_DEV_PORT;
  delete process.env.PAPOTE_DEV_TOKEN;
  if (plan.build === null) return void runServer();
  const [command, args] = plan.build;
  const shown = [command, ...args].join(" ");
  const what = SERVER_PACKAGES.join(" and ");
  console.log(`papote dev: building ${what} (${shown})…`);
  boot.add("app", "info", `building ${what}`);
  const child = spawn(command, args, { cwd: repoDir, stdio: ["ignore", "inherit", "pipe"] });
  building = child;
  child.stderr.on("data", passStderr);
  child.on("error", (error) => {
    if (building === child) building = null;
    fail({ kind: "could-not-start", reason: `the system could not build its server (${shown}: ${error.message}).` });
  });
  child.on("exit", (code, signal) => {
    if (building !== child) return; // it never started: said above
    building = null;
    if (stopping) return;
    if (code === 0) return void runServer();
    const how = code !== null ? `exit code: ${code}` : `signal ${signal ?? "?"}`;
    fail({ kind: "could-not-start", reason: `its server did not build (${shown}: ${how}).` });
  });
}

/** Starts the server, reading its start-up lines into `boot`. */
function runServer() {
  const [command, args] = plan.run;
  const token = randomBytes(32).toString("hex");
  console.log(`papote dev: starting papote-server (provider ${provider}, data ${dataDir})…`);
  const child = spawn(command, args, { cwd: repoDir, stdio: ["pipe", "pipe", "pipe"] });
  server = child;
  child.stdin.write(`${token}\n`);
  child.stderr.on("data", passStderr);

  let pending = Buffer.alloc(0);
  let reading = true;
  child.stdout.on("data", (/** @type {Buffer} */ chunk) => {
    if (!reading) return; // after ready, stdout is drained unread
    pending = Buffer.concat([pending, chunk]);
    for (;;) {
      const end = pending.indexOf(0x0a);
      if (end < 0) {
        if (pending.length > MAX_LINE) {
          reading = false;
          fail({ kind: "bad-output", reason: "its server printed something other than its start-up lines (a line is too long)." });
          child.kill();
        }
        return;
      }
      const line = pending.subarray(0, end + 1).toString("utf8");
      pending = pending.subarray(end + 1);
      const outcome = boot.feed(line);
      if (outcome === null) continue;
      reading = false;
      if ("ready" in outcome) void ready(outcome.ready, token);
      else {
        fail(outcome.failed);
        if (outcome.failed.kind !== "bad-output" && outcome.failed.kind !== "api-mismatch") return; // it exits by itself
        child.kill();
      }
      return;
    }
  });

  child.on("error", (error) => {
    fail({ kind: "could-not-start", reason: `the system could not start its server (${error.message}).` });
  });
  child.on("exit", (code, signal) => {
    if (server === child) server = null;
    if (stopping) return;
    const how = code !== null ? `exit code: ${code}` : `signal ${signal ?? "?"}`;
    const wasReady = boot.phase.kind === "ready";
    fail({ kind: "crashed", reason: wasReady ? `its server stopped (${how}).` : `its server stopped while starting (${how}).` });
  });
}

/** Once ready: the launch module gets the port and token, and the page reloads with them. */
async function ready(/** @type {number} */ port, /** @type {string} */ token) {
  process.env.PAPOTE_DEV_PORT = String(port);
  process.env.PAPOTE_DEV_TOKEN = token;
  boot.ready();
  const vite = await viteReady;
  const graph = vite.environments.client.moduleGraph;
  const mod = graph.getModuleById(LAUNCH_MODULE);
  if (mod) graph.invalidateModule(mod);
  vite.environments.client.hot.send({ type: "full-reload" });
  console.log(`papote dev: papote-server on 127.0.0.1:${port}; open http://127.0.0.1:${VITE_PORT}/`);
}

/** Opens the log file with the system's default program, as the app's Open logs does. */
function openLogs() {
  const [cmd, cmdArgs] =
    process.platform === "win32" ? ["explorer.exe", [logPath]]
    : process.platform === "darwin" ? ["open", [logPath]]
    : ["xdg-open", [logPath]];
  spawn(cmd, cmdArgs, { detached: true, stdio: "ignore" }).on("error", () => {}).unref();
}

/** `/__papote/boot`: the status, Retry and Open logs, for the boot screen under `pnpm dev`. */
/** @returns {import("vite").Plugin} */
function bootEndpoints() {
  return {
    name: "papote-dev-boot",
    configureServer(vite) {
      vite.middlewares.use("/__papote/boot", (req, res) => {
        const send = (/** @type {number} */ status, /** @type {unknown} */ body) => {
          res.statusCode = status;
          res.setHeader("Content-Type", "application/json");
          res.setHeader("Cache-Control", "no-store");
          res.end(JSON.stringify(body));
        };
        const path = (req.url ?? "/").split("?")[0];
        if (req.method === "GET" && path === "/") return void send(200, boot.status());
        if (req.method !== "POST") return void send(405, { error: "Method not allowed." });
        if (req.headers["x-papote-dev"] !== "1") return void send(403, { error: "Missing X-Papote-Dev." });
        if (path === "/retry") {
          if (boot.phase.kind === "failed" && server === null && building === null) startServer();
          return void send(200, boot.status());
        }
        if (path === "/open-logs") {
          openLogs();
          return void send(200, { path: logPath });
        }
        send(404, { error: "Not found." });
      });
    },
  };
}

const viteReady = createServer({
  root: shellDir,
  configFile: `${shellDir}vite.config.ts`,
  server: { port: VITE_PORT },
  plugins: [bootEndpoints()],
}).then(async (vite) => {
  await vite.listen();
  console.log(`papote dev: the page is on http://127.0.0.1:${VITE_PORT}/ (boot status at /__papote/boot)`);
  return vite;
});

async function stop(code = 0) {
  if (stopping) return;
  stopping = true;
  server?.stdin.end(); // the server exits when its stdin closes
  building?.kill();
  await (await viteReady.catch(() => null))?.close();
  setTimeout(() => {
    if (server && server.exitCode === null) server.kill();
    logFile.end();
    process.exit(code);
  }, 1500).unref();
}
process.on("SIGINT", () => void stop());
process.on("SIGTERM", () => void stop());
if (process.argv.includes("--exit-on-stdin-close")) {
  // The caller holds our stdin open while it lives; its end (or a broken pipe) means it is gone.
  process.stdin.on("end", () => void stop());
  process.stdin.on("error", () => void stop());
  process.stdin.resume();
}

viteReady.catch((/** @type {unknown} */ error) => {
  console.error(`papote dev: ${error instanceof Error ? error.message : String(error)}`);
  void stop(1);
});
startServer();
