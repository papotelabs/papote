// A running copy of Papote built from this checkout (a conversation's Git worktree, or the main
// checkout), on a free port, for an agent to open with the browser tools:
//
//   node tools/dev/worktree-preview.mjs [--provider demo|auto|anthropic]
//
// Node built-ins only: it runs before node_modules exists. Each step is skipped when done:
// 1. `pnpm install --frozen-lockfile --offline` (online only if offline fails, and says so).
// 2. packages/plugin built when its dist is missing or older than its sources.
// 3. plugins/*/dist: kept when made from these sources; copied from the main checkout (found with
//    `git rev-parse --git-common-dir`) when its sources there are the same (worktree-preview-lib's
//    COMMON_INPUTS and the plugin's folder, compared by content) and it has a dist; else built
//    here with the plugin's own `pnpm run build`.
// 4. papote-server and papote-plugin-runner built into one cargo target folder shared by every
//    preview, `<main>/../papote-target/agent-preview` (not dev-agent-test's), then copied to this
//    checkout's preview folder, so previews never run (and Windows never locks) the same exe.
//    Builds into the shared folder take turns (a lock file beside it), the copy included. Cargo is
//    not run at all when the copy was built from the checkout's current Rust sources (RUST_INPUTS).
//    Checkouts share third-party crates there, never their own: cargo names a workspace's crates
//    alike in every checkout, so those another checkout built last are cleaned first, plugin
//    backends too (worktree-preview-target.mjs).
// 5. The data folder, `<main>/../papote-target/previews/<checkout>-<hash>/data`, seeded on its
//    first start from dev-agent-test's (a snapshot by SQLite's VACUUM INTO: safe while that copy
//    runs), else empty.
// 6. shell/scripts/papote-dev.mjs on a free port, with that server (--server-exe), this checkout's
//    plugins (--plugins-dir), no target cleanup (PAPOTE_SKIP_CLEANUP=1), its log in the data
//    folder; once the page answers it prints `papote preview: ready on http://127.0.0.1:<port>/`.
// Build output goes to <preview folder>/prepare.log; on a failure its end is shown, then
// `papote preview: failed: <why>`, exit 1. Ctrl+C or a kill stops papote-dev and the server with it.
// A preview folder whose checkout is gone is removed at the next start of any preview.

import { spawn, spawnSync } from "node:child_process";
import fs from "node:fs";
import { dirname, join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { configuredTargetDir } from "../cargo-target-dir.mjs";
import { putCargoOnPath } from "../release-common/which.mjs";
import {
  COMMON_INPUTS, RUST_INPUTS, confirmedGone, contentHash, fingerprintOf, formatDuration, installNeeded, lockHeld, mainCheckoutOf,
  outputStale, pluginAction, pluginFingerprints, previewName, readDevLine, readyLine, sameFolder, tailLines,
} from "./worktree-preview-lib.mjs";
import { SYSTEM32, alive, freePort, killTree, pageAnswers } from "./worktree-preview-proc.mjs";
import { seedData } from "./worktree-preview-seed.mjs";
import { PLUGIN_LAYOUTS, SERVER_LAYOUTS, claimTarget, ownersFile } from "./worktree-preview-target.mjs";

const root = fileURLToPath(new URL("../..", import.meta.url)).replace(/[\\/]$/, "");
const WIN = process.platform === "win32";
const EXE = WIN ? ".exe" : "";
const say = (/** @type {string} */ text) => console.log(`papote preview: ${text}`);

// A trimmed environment (a sandboxed command; the Runner's has everything) may lack cmd.exe's
// ComSpec, which `pnpm` (a .cmd) is started through, or rustup's folder on PATH.
if (WIN && !process.env.ComSpec) process.env.ComSpec = join(SYSTEM32, "cmd.exe");
putCargoOnPath(process.env);

const sleep = (/** @type {number} */ ms) => new Promise((r) => setTimeout(r, ms));

class Failure extends Error {}

/** @type {import("node:child_process").ChildProcess | null} */ let busy = null;
/** @type {import("node:child_process").ChildProcessWithoutNullStreams | null} */ let dev = null;
/** @type {string | null} */ let heldLock = null;
let stopping = false;

// ---- folders -------------------------------------------------------------------------------

const git = (/** @type {string[]} */ args, cwd = root) => {
  const r = spawnSync("git", args, { cwd, encoding: "utf8", windowsHide: true, maxBuffer: 256 * 1024 * 1024 });
  if (r.error || r.status !== 0) throw new Failure(`git ${args[0]} failed in ${cwd}: ${r.error?.message ?? r.stderr.trim()}`);
  return r.stdout;
};
/** @type {string} */
let mainDir;
try {
  mainDir = mainCheckoutOf(git(["rev-parse", "--path-format=absolute", "--git-common-dir"])) ?? root;
} catch (e) {
  console.error(`papote preview: failed: ${e instanceof Error ? e.message : String(e)}`);
  process.exit(1);
}
const isMain = sameFolder(mainDir, root);
const papoteTarget = configuredTargetDir(mainDir);
const sharedTarget = join(papoteTarget, "agent-preview");
const previewsDir = join(papoteTarget, "previews");
const stateDir = join(previewsDir, previewName(root));
const dataDir = join(stateDir, "data");
const binDir = join(stateDir, "bin");
const prepareLog = join(stateDir, "prepare.log");
const infoFile = join(stateDir, "preview.json");
const stampFile = join(stateDir, "plugins.json");
const serverStampFile = join(stateDir, "server.json");

/** @param {string} file @returns {Record<string, unknown> | null} */
function readJson(file) {
  try {
    const v = JSON.parse(fs.readFileSync(file, "utf8"));
    return typeof v === "object" && v !== null ? v : null;
  } catch {
    return null;
  }
}

/** Removes the preview folders of checkouts that are gone; refuses a second preview of this one. */
function housekeeping() {
  for (const name of fs.existsSync(previewsDir) ? fs.readdirSync(previewsDir) : []) {
    const dir = join(previewsDir, name);
    const info = readJson(join(dir, "preview.json"));
    if (!info || typeof info.root !== "string") continue;
    const pid = typeof info.pid === "number" ? info.pid : null;
    if (dir === stateDir) {
      if (pid !== null && pid !== process.pid && alive(pid)) {
        throw new Failure(`a preview of this checkout already runs (pid ${pid}); stop it first (or delete ${infoFile} if that process is not one)`);
      }
    } else if (confirmedGone(info.root, (p) => fs.statSync(p)) && (pid === null || !alive(pid))) {
      fs.rmSync(dir, { recursive: true, force: true });
      say(`removed the preview folder of ${info.root}, which is gone`);
    }
  }
  fs.mkdirSync(stateDir, { recursive: true });
  fs.writeFileSync(infoFile, JSON.stringify({ root, pid: process.pid, startedAt: new Date().toISOString() }, null, 2));
  fs.writeFileSync(prepareLog, "");
}

// ---- steps ---------------------------------------------------------------------------------

/**
 * Runs a command, its output appended to prepare.log (stdout returned instead with `capture`).
 * @param {string} command @param {string[]} args
 * @param {{ cwd?: string, env?: NodeJS.ProcessEnv, capture?: boolean }} [options]
 * @returns {Promise<{ code: number, why: string, stdout: string }>}
 */
function run(command, args, { cwd = root, env = process.env, capture = false } = {}) {
  fs.appendFileSync(prepareLog, `\n$ ${[command, ...args].join(" ")}   (in ${cwd})\n`);
  const out = fs.openSync(prepareLog, "a");
  return new Promise((resolve) => {
    const child = spawn(command, args, { cwd, env, windowsHide: true, stdio: ["ignore", capture ? "pipe" : out, out] });
    fs.closeSync(out);
    busy = child;
    let stdout = "";
    child.stdout?.on("data", (/** @type {Buffer} */ c) => { stdout += c.toString("utf8"); });
    child.on("error", (e) => { busy = null; resolve({ code: -1, why: `could not run ${command}: ${e.message}`, stdout }); });
    child.on("close", (code, signal) => {
      busy = null;
      resolve({ code: code ?? -1, why: code === null ? `${command} stopped by ${signal}` : `exit code ${code}`, stdout });
    });
  });
}

/** Runs a step that must succeed. @param {string} what @param {Parameters<typeof run>} call */
async function must(what, ...call) {
  const r = await run(...call);
  if (stopping) throw new Failure("stopped");
  if (r.code !== 0) throw new Failure(`${what} failed (${r.why}); see ${prepareLog}`);
  return r.stdout;
}

const pnpm = (/** @type {string[]} */ args, cwd = root, env = process.env) =>
  // pnpm is a .cmd on Windows, which Node starts only through cmd.exe: named here, with no shell option.
  /** @type {const} */ (WIN ? ["cmd.exe", ["/d", "/s", "/c", "pnpm", ...args], { cwd, env }] : ["pnpm", args, { cwd, env }]);

/** The newest mtime under `path` (a file or a folder walked, node_modules skipped); 0 when none. @param {string} path */
function newest(path) {
  let st;
  try { st = fs.statSync(path); } catch { return 0; }
  if (!st.isDirectory()) return st.mtimeMs;
  let best = 0;
  for (const e of fs.readdirSync(path, { withFileTypes: true })) {
    if (e.name === "node_modules") continue;
    best = Math.max(best, newest(join(path, e.name)));
  }
  return best;
}

async function install() {
  const modules = join(root, "node_modules", ".modules.yaml");
  const manifests = [join(root, "pnpm-lock.yaml"), join(root, "pnpm-workspace.yaml"), join(root, "package.json"),
    join(root, "shell", "package.json"),
    ...["packages", "plugins"].flatMap((d) => fs.readdirSync(join(root, d)).map((n) => join(root, d, n, "package.json")))];
  const needed = installNeeded({
    modulesMtime: fs.existsSync(modules) ? fs.statSync(modules).mtimeMs : null,
    inputMtimes: manifests.filter((f) => fs.existsSync(f)).map((f) => fs.statSync(f).mtimeMs),
    shellInstalled: fs.existsSync(join(root, "shell", "node_modules")),
  });
  if (!needed) return;
  say("installing… (pnpm install --frozen-lockfile --offline)");
  const offline = await run(...pnpm(["install", "--frozen-lockfile", "--offline"]));
  if (stopping) throw new Failure("stopped");
  if (offline.code === 0) return;
  say(`the offline install failed (${offline.why}); installing online…`);
  await must("pnpm install", ...pnpm(["install", "--frozen-lockfile"]));
}

async function buildPluginPackage() {
  const pkg = join(root, "packages", "plugin");
  const inputs = Math.max(...["src", "scripts", "package.json", "tsconfig.json", "tsconfig.build.json"]
    .map((p) => newest(join(pkg, p))), newest(join(root, "bindings")));
  const dist = join(pkg, "dist");
  if (!outputStale(inputs, fs.existsSync(dist) ? newest(dist) : null)) return;
  say("building @papote/plugin…");
  await must("building @papote/plugin", ...pnpm(["run", "build"], pkg));
}

/** The plugins of a checkout: folders of plugins/ with a plugin.json and a build script. @param {string} dir */
function pluginIds(dir) {
  return fs.readdirSync(join(dir, "plugins"), { withFileTypes: true }).filter((e) => {
    if (!e.isDirectory() || !fs.existsSync(join(dir, "plugins", e.name, "plugin.json"))) return false;
    const pkg = readJson(join(dir, "plugins", e.name, "package.json"));
    const scripts = pkg?.scripts;
    return typeof scripts === "object" && scripts !== null && "build" in scripts;
  }).map((e) => e.name).sort();
}

/**
 * A checkout's source files under `paths` (tracked and untracked, not ignored) with their hashes.
 * @param {string} dir @param {string[]} paths @returns {[string, string][]}
 */
function hashedFiles(dir, paths) {
  const out = git(["ls-files", "-co", "--exclude-standard", "-z", "--", ...paths], dir);
  return out.split("\0").filter(Boolean).map((p) => {
    try {
      return [p, contentHash(fs.readFileSync(join(dir, p)))];
    } catch {
      return [p, "unreadable"];
    }
  });
}

/** The fingerprints of a checkout's plugin sources, by content. @param {string} dir @param {string[]} ids */
function fingerprints(dir, ids) {
  return pluginFingerprints(hashedFiles(dir, [...COMMON_INPUTS, ...ids.map((id) => `plugins/${id}`)]), ids);
}

/** Decides each plugin's dist; copies those it can. @returns {{ id: string, fingerprint: string }[]} those left to build. */
function preparePlugins() {
  const ids = pluginIds(root);
  const here = fingerprints(root, ids);
  const there = isMain ? null : fingerprints(mainDir, ids);
  const stamp = readJson(stampFile) ?? {};
  /** @type {{ id: string, fingerprint: string }[]} */ const toBuild = [];
  /** @type {string[]} */ const copied = [];
  for (const id of ids) {
    const dist = join(root, "plugins", id, "dist");
    const mainDist = join(mainDir, "plugins", id, "dist");
    const fingerprint = here.get(id) ?? "";
    const { action, why } = pluginAction({
      id, fingerprint, hasDist: fs.existsSync(dist), stamp: typeof stamp[id] === "string" ? stamp[id] : undefined,
      mainFingerprint: there?.get(id) ?? null, mainHasDist: !isMain && fs.existsSync(mainDist),
    });
    if (action === "build") {
      toBuild.push({ id, fingerprint });
      say(`plugin ${id} will be built here (${why})`);
    } else if (action === "copy") {
      fs.rmSync(dist, { recursive: true, force: true });
      fs.cpSync(mainDist, dist, { recursive: true, preserveTimestamps: true });
      stamp[id] = fingerprint;
      copied.push(id);
    }
  }
  if (copied.length) say(`copied the main checkout's dist of ${copied.join(", ")}`);
  fs.writeFileSync(stampFile, JSON.stringify(stamp, null, 2));
  return toBuild;
}

/** Takes the shared target folder's lock for `work`, waiting for another preview's build. @template T @param {() => Promise<T>} work */
async function withBuildLock(work) {
  const lock = join(previewsDir, "build.lock");
  let told = false;
  for (;;) {
    if (stopping) throw new Failure("stopped");
    try {
      fs.writeFileSync(lock, JSON.stringify({ pid: process.pid, at: Date.now(), root }), { flag: "wx" });
      heldLock = lock;
      break;
    } catch (e) {
      if (!(e instanceof Error && "code" in e && e.code === "EEXIST")) throw e;
    }
    const info = readJson(lock);
    const holder = info && typeof info.pid === "number" && typeof info.at === "number" ? { pid: info.pid, at: info.at } : null;
    let fileMtime = 0;
    try { fileMtime = fs.statSync(lock).mtimeMs; } catch { continue; }
    if (!lockHeld(holder, { alive: holder !== null && alive(holder.pid), now: Date.now(), fileMtime })) {
      fs.rmSync(lock, { force: true });
      continue;
    }
    if (!told) say(`waiting for another preview's build to finish (pid ${holder?.pid ?? "?"}, ${String(info?.root ?? "?")})…`);
    told = true;
    await sleep(2000);
  }
  try {
    return await work();
  } finally {
    fs.rmSync(lock, { force: true });
    heldLock = null;
  }
}

/** Before a build into the shared target folder: cleans there what another checkout built of `crateDirs`' workspaces. @param {string[]} crateDirs @param {readonly (readonly string[])[]} layouts */
const claim = (crateDirs, layouts) => claimTarget({
  root, crateDirs, layouts, say, stamp: ownersFile(sharedTarget),
  cargo: (args, cwd) => must(`cargo ${args[0]}`, "cargo", args, { cwd, env: { ...process.env, CARGO_TARGET_DIR: sharedTarget }, capture: args[0] === "metadata" }),
});

/** Builds the plugins `pending` names into the shared target folder. @param {{ id: string, fingerprint: string }[]} pending */
async function buildPlugins(pending) {
  const env = { ...process.env, CARGO_TARGET_DIR: sharedTarget };
  const backends = pending.map(({ id }) => join(root, "plugins", id, "backend")).filter((d) => fs.existsSync(join(d, "Cargo.toml")));
  await claim(backends, PLUGIN_LAYOUTS);
  for (const { id, fingerprint } of pending) {
    const started = Date.now();
    say(`building plugin ${id}…`);
    await must(`building plugin ${id}`, ...pnpm(["run", "build"], join(root, "plugins", id), env));
    const stamp = readJson(stampFile) ?? {};
    stamp[id] = fingerprint;
    fs.writeFileSync(stampFile, JSON.stringify(stamp, null, 2));
    say(`plugin ${id} built (${formatDuration(Date.now() - started)})`);
  }
}

/** Whether the copy in bin/ was built from these very Rust sources. @param {string} fingerprint */
function serverCurrent(fingerprint) {
  return readJson(serverStampFile)?.fingerprint === fingerprint
    && [`papote-server${EXE}`, `papote-plugin-runner${EXE}`].every((f) => fs.existsSync(join(binDir, f)));
}

/**
 * Builds papote-server and the plugin runner; copies them (and rtk when there) to the preview's
 * bin/, then notes the Rust sources' `fingerprint` (taken before the build) they were built from.
 * @param {string} fingerprint
 */
async function buildServer(fingerprint) {
  const started = Date.now();
  await claim([root], SERVER_LAYOUTS);
  say("building papote-server… (the first build of a checkout takes several minutes)");
  const stdout = await must("building papote-server", "cargo",
    ["build", "-p", "papote-server", "-p", "papote-plugin-runner", "--message-format=json-render-diagnostics"],
    { env: { ...process.env, CARGO_TARGET_DIR: sharedTarget }, capture: true });
  /** @type {Map<string, string>} */
  const built = new Map();
  for (const line of stdout.split("\n")) {
    if (!line.startsWith("{")) continue;
    try {
      const m = JSON.parse(line);
      if (m.reason === "compiler-artifact" && typeof m.executable === "string") built.set(m.target?.name, m.executable);
    } catch { /* not a message */ }
  }
  const server = built.get("papote-server");
  const runner = built.get("papote-plugin-runner");
  if (!server || !runner) throw new Failure(`cargo named no papote-server or papote-plugin-runner executable; see ${prepareLog}`);
  fs.mkdirSync(binDir, { recursive: true });
  const rtk = join(dirname(server), `rtk${EXE}`);
  for (const file of [server, runner, ...(fs.existsSync(rtk) ? [rtk] : [])]) {
    const to = join(binDir, file.split(/[\\/]/).pop() ?? "");
    const a = fs.statSync(file);
    const b = fs.existsSync(to) ? fs.statSync(to) : null;
    if (b && b.size === a.size && b.mtimeMs === a.mtimeMs) continue;
    fs.cpSync(file, to, { preserveTimestamps: true });
  }
  fs.writeFileSync(serverStampFile, JSON.stringify({ fingerprint }, null, 2));
  say(`papote-server ready (${formatDuration(Date.now() - started)})`);
}

/**
 * Starts papote-dev.mjs on `port`; resolves once ready ("ready"), or why it could not start.
 * @param {string} serverExe @param {number} port
 * @returns {Promise<{ kind: "ready" } | { kind: "port-in-use" } | { kind: "failed", reason: string }>}
 */
function startDev(serverExe, port) {
  const i = process.argv.indexOf("--provider");
  const provider = i >= 0 && process.argv[i + 1] ? ["--provider", process.argv[i + 1] ?? ""] : [];
  const child = spawn(process.execPath, [join(root, "shell", "scripts", "papote-dev.mjs"),
    "--port", String(port), "--data-dir", dataDir, "--server-exe", serverExe,
    "--plugins-dir", join(root, "plugins"), "--exit-on-stdin-close", ...provider], {
    cwd: join(root, "shell"), env: { ...process.env, PAPOTE_SKIP_CLEANUP: "1" }, stdio: ["pipe", "pipe", "pipe"], windowsHide: true,
  });
  dev = child;
  let portInUse = false;
  let settled = false;
  return new Promise((resolve) => {
    const settle = (/** @type {Parameters<typeof resolve>[0]} */ v) => { if (!settled) { settled = true; resolve(v); } };
    const watch = (/** @type {NodeJS.ReadableStream} */ stream, /** @type {NodeJS.WriteStream} */ to) => {
      createInterface({ input: stream, crlfDelay: Infinity }).on("line", (line) => {
        to.write(`${line}\n`);
        const event = readDevLine(line);
        if (!event) return;
        if (event.kind === "port-in-use") portInUse = true;
        else if (event.kind === "failed") {
          if (settled) fail(`Papote stopped: ${event.reason}`);
          else settle(event);
        } else if (event.kind === "ready") {
          void pageAnswers(port).then((ok) => settle(ok ? { kind: "ready" } : { kind: "failed", reason: `the page on port ${port} does not answer` }));
        }
      });
    };
    watch(child.stdout, process.stdout);
    watch(child.stderr, process.stderr);
    child.on("error", (e) => settle({ kind: "failed", reason: `could not start papote-dev.mjs (${e.message})` }));
    child.on("exit", (code, signal) => {
      if (dev === child) dev = null;
      if (stopping) return;
      const how = code !== null ? `exit code ${code}` : `signal ${signal}`;
      if (settled) fail(`papote-dev.mjs stopped (${how})`);
      else settle(portInUse ? { kind: "port-in-use" } : { kind: "failed", reason: `papote-dev.mjs stopped while starting (${how})` });
    });
  });
}

// ---- stopping ------------------------------------------------------------------------------

function forget() {
  if (heldLock) fs.rmSync(heldLock, { force: true });
  heldLock = null;
  const info = readJson(infoFile);
  if (info && info.pid === process.pid) fs.writeFileSync(infoFile, JSON.stringify({ ...info, pid: null }, null, 2));
}

/** Stops papote-dev (it stops the server) and any build, then exits with `code`. @param {number} code */
async function stop(code) {
  if (stopping) return;
  stopping = true;
  if (busy) killTree(busy);
  const child = dev;
  if (child && child.exitCode === null) {
    child.stdin.end(); // papote-dev stops when its stdin closes, and closes the server's
    const gone = new Promise((r) => child.once("exit", r));
    if (!(await Promise.race([gone.then(() => true), sleep(8000).then(() => false)]))) killTree(child);
  }
  forget();
  process.exit(code);
}

/** @param {string} why */
function fail(why) {
  if (stopping) return;
  console.error(`papote preview: failed: ${why}`);
  void stop(1);
}

for (const signal of /** @type {NodeJS.Signals[]} */ (["SIGINT", "SIGTERM", "SIGBREAK", "SIGHUP"])) {
  process.on(signal, () => {
    if (!stopping) say("stopping…");
    void stop(0);
  });
}
process.on("exit", forget);

// ---- main ----------------------------------------------------------------------------------

async function main() {
  const started = Date.now();
  say(`checkout ${root}${isMain ? " (the main checkout)" : `, main checkout ${mainDir}`}`);
  housekeeping();
  await install();
  await buildPluginPackage();
  const pending = preparePlugins();
  const rust = fingerprintOf(hashedFiles(root, RUST_INPUTS));
  const serverExe = join(binDir, `papote-server${EXE}`);
  if (serverCurrent(rust)) say("papote-server: this checkout's copy is up to date with its Rust sources");
  if (pending.length || !serverCurrent(rust)) {
    await withBuildLock(async () => {
      await buildPlugins(pending);
      if (!serverCurrent(rust)) await buildServer(rust);
    });
  }
  await seedData({ mainDir, dataDir, say });
  say(`prepared in ${formatDuration(Date.now() - started)}`);
  say(`data folder ${dataDir}`);
  say(`log ${join(dataDir, "papote.log")}`);
  for (let attempt = 1; ; attempt++) {
    const port = await freePort();
    say(`starting Papote on port ${port}…`);
    const outcome = await startDev(serverExe, port);
    if (stopping) return;
    if (outcome.kind === "ready") {
      say(`started in ${formatDuration(Date.now() - started)} in all`);
      console.log(readyLine(port));
      return;
    }
    if (outcome.kind === "port-in-use" && attempt < 3) continue;
    const reason = outcome.kind === "failed" ? outcome.reason : `port ${port} was taken`;
    if (dev) killTree(dev);
    throw new Failure(reason);
  }
}

main().catch((/** @type {unknown} */ e) => {
  if (stopping) return;
  if (!(e instanceof Failure)) console.error(e);
  else {
    const tail = tailLines(fs.existsSync(prepareLog) ? fs.readFileSync(prepareLog, "utf8") : "", 25);
    if (e.message.includes(prepareLog)) for (const line of tail) console.error(`  | ${line}`);
  }
  fail(e instanceof Error ? e.message : String(e));
});
