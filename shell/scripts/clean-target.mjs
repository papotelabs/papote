// Cleans stale Rust build output in cargo's target folder before `pnpm dev` starts Papote: the
// one `cargo metadata` reports, `<repo>/../papote-target` (build.target-dir of .cargo/config.toml),
// whose `plugins` folder (the plugin backends' builds) counts as one more tagged folder.
//
// 1. Removes each Cargo target dir under target/ (a subfolder holding CACHEDIR.TAG, such as the
//    `target/agent` a conversation builds into) other than debug, release and rust-analyzer, when
//    nothing in it changed for a day. Freshness is read from a few folders' mtimes (a folder's
//    mtime changes when a file is added, removed or renamed in it), not from a walk of its files.
//    Folders without CACHEDIR.TAG (the dev databases, papote-dev-data*) and loose files are kept.
// 2. Runs `cargo sweep --time 7` on the workspace's target/debug when cargo-sweep is installed.
// 3. Caps each remaining Cargo target dir at PAPOTE_TARGET_MAX_GB (default 30; 0 or not a number:
//    no cap) with `cargo sweep --maxsize`, which removes the oldest build files until it fits:
//    the workspace's own profiles (target/debug, target/release) and each kept tagged folder
//    (target/agent, ...), never rust-analyzer. A profile counts as a folder of its own.
// cargo-sweep is aimed by CARGO_TARGET_DIR (its path argument must be a Cargo project), and at a
// profile folder for the workspace: aimed at target/ itself it also walks into every
// target/<x>/debug, rust-analyzer's included. Every step is skipped while a cargo or rustc
// process builds, tests, checks or runs clippy, so a build of another conversation is never cut.
// Nothing here kills a process or throws: a file it cannot remove (locked) is left for next time.
//
// Standalone: `node scripts/clean-target.mjs [--dry-run]` lists what it would remove, and runs
// the sweeps with `--dry-run`, deleting nothing.

import { spawn, spawnSync } from "node:child_process";
import { existsSync, statfsSync } from "node:fs";
import { readdir, rm, stat } from "node:fs/promises";
import { basename, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { cargoTargetDir } from "../../tools/cargo-target-dir.mjs";

const DAY_MS = 24 * 60 * 60 * 1000;
const PROFILES = ["debug", "release"];
const KEPT = new Set([...PROFILES, "rust-analyzer"]);
const DEFAULT_MAX_GB = 30;
const TAG = "CACHEDIR.TAG";
/** The folders of a target dir whose mtime moves when Cargo builds into it. */
const PROBES = ["", "debug", "debug/deps", "debug/.fingerprint", "debug/build", "debug/incremental",
  "release", "release/deps", "release/.fingerprint"];
const BUILD_WORD = /\b(build|test|check|clippy)\b/i;

/**
 * @typedef {object} CleanOptions
 * @property {string} repoDir The workspace root, where cargo runs.
 * @property {string} [targetDir] The target folder cleaned; by default the one cargo reports.
 * @property {boolean} [dryRun] List and report, delete nothing.
 * @property {number} [now] The time to judge freshness against, in ms.
 * @property {() => Promise<boolean | null>} [buildRunning] Whether a build runs (null: unknown).
 * @property {number | null} [maxGb] The size cap per folder in GB, null for none; from PAPOTE_TARGET_MAX_GB.
 * @property {(job: SweepJob) => Promise<SweepStatus>} [sweep] Runs one cargo sweep.
 * @property {(line: string) => void} [log]
 */

/** @typedef {"ran" | "missing" | "failed"} SweepStatus */
/**
 * @typedef {object} SweepJob
 * @property {string} repoDir Where cargo runs (the workspace).
 * @property {string} targetDir The folder cargo-sweep acts on, given as CARGO_TARGET_DIR.
 * @property {string[]} args The arguments after `cargo sweep`, `--dry-run` included.
 */

/**
 * The cleanup; prints a line when it skips and one summary line.
 * @param {CleanOptions} options
 * @returns {Promise<{ skipped: string } | { removed: string[], failed: string[], sweep: SweepStatus, capped: string[], capFailed: string[], freedBytes: number }>}
 */
export async function cleanTarget(options) {
  const { repoDir, dryRun = false, now = Date.now(), log = console.log } = options;
  const maxGb = options.maxGb === undefined ? maxGbFromEnv(process.env.PAPOTE_TARGET_MAX_GB) : options.maxGb;
  const buildRunning = options.buildRunning ?? cargoBuildRunning;
  const sweep = options.sweep ?? cargoSweep;
  const targetDir = options.targetDir ?? cargoTargetDir(repoDir);
  const say = (/** @type {string} */ text) => log(`papote dev: cleanup${dryRun ? " (dry run)" : ""}: ${text}`);

  if (!existsSync(targetDir)) return { skipped: `no ${targetDir}` };
  const running = await buildRunning();
  if (running !== false) {
    const skipped = running ? "a cargo build is running" : "could not tell whether a cargo build is running";
    say(`skipped, ${skipped}.`);
    return { skipped };
  }

  const freeBefore = freeBytes(targetDir);
  const stale = await staleTargetDirs(targetDir, now - DAY_MS);
  /** @type {string[]} */ const removed = [];
  /** @type {string[]} */ const failed = [];
  for (const dir of stale) {
    if (dryRun || (await removeTargetDir(dir))) removed.push(basename(dir));
    else failed.push(basename(dir));
  }
  const dryArg = dryRun ? ["--dry-run"] : [];
  const debugDir = join(targetDir, "debug");
  /** @type {SweepStatus} */
  const swept = existsSync(debugDir)
    ? await sweep({ repoDir, targetDir: debugDir, args: ["--time", "7", ...dryArg] })
    : "ran";

  /** @type {string[]} */ const capped = [];
  /** @type {string[]} */ const capFailed = [];
  if (maxGb !== null && swept !== "missing") {
    const gone = new Set(stale.map((dir) => basename(dir)));
    for (const dir of await cappedDirs(targetDir, gone)) {
      const status = await sweep({ repoDir, targetDir: dir, args: ["--maxsize", `${maxGb}GB`, ...dryArg] });
      (status === "ran" ? capped : capFailed).push(basename(dir));
    }
  }
  const freedBytes = Math.max(0, freeBytes(targetDir) - freeBefore);

  const list = (/** @type {string[]} */ names) => `${basename(targetDir)}/{${names.join(",")}}`;
  const capParts = maxGb === null
    ? [`no size cap (PAPOTE_TARGET_MAX_GB=${process.env.PAPOTE_TARGET_MAX_GB ?? ""})`]
    : [
      ...(capped.length ? [`${dryRun ? "would cap" : "capped"} ${list(capped)} at ${maxGb} GB each`] : []),
      ...(capFailed.length ? [`size cap failed on ${list(capFailed)}`] : []),
    ];
  const parts = [
    removed.length ? `${dryRun ? "would remove" : "removed"} ${list(removed)}` : "no stale target dir",
    ...(failed.length ? [`partly removed (files in use) ${list(failed)}`] : []),
    swept === "ran" ? "cargo sweep --time 7 ran" : swept === "missing" ? "cargo-sweep not installed (cargo install cargo-sweep)" : "cargo sweep failed",
    ...(swept === "missing" ? [] : capParts),
    ...(dryRun ? [] : [`${formatBytes(freedBytes)} freed`]),
  ];
  say(`${parts.join("; ")}.`);
  return { removed, failed, sweep: swept, capped, capFailed, freedBytes };
}

/**
 * The size cap in GB from PAPOTE_TARGET_MAX_GB: 30 when unset or empty, null (no cap) for 0 or
 * a value that is not a positive number.
 * @param {string | undefined} value
 * @returns {number | null}
 */
export function maxGbFromEnv(value) {
  if (value === undefined || value.trim() === "") return DEFAULT_MAX_GB;
  const gb = Number(value);
  return Number.isFinite(gb) && gb > 0 ? gb : null;
}

/**
 * The folders the size cap applies to: the workspace's profiles present, then each Cargo target
 * dir under target/ that is neither kept (rust-analyzer) nor in `gone` (removed as stale).
 * @param {string} targetDir @param {Set<string>} gone
 */
export async function cappedDirs(targetDir, gone) {
  const profiles = PROFILES.map((name) => join(targetDir, name)).filter((dir) => existsSync(dir));
  const entries = await readdir(targetDir, { withFileTypes: true });
  const extras = entries
    .filter((entry) => entry.isDirectory() && !KEPT.has(entry.name) && !gone.has(entry.name))
    .map((entry) => join(targetDir, entry.name))
    .filter((dir) => existsSync(join(dir, TAG)));
  return [...profiles, ...extras];
}

/**
 * The subfolders of `targetDir` that are Cargo target dirs, not kept, and unchanged since `cutoffMs`.
 * @param {string} targetDir @param {number} cutoffMs
 */
export async function staleTargetDirs(targetDir, cutoffMs) {
  const entries = await readdir(targetDir, { withFileTypes: true });
  /** @type {string[]} */ const stale = [];
  for (const entry of entries) {
    if (!entry.isDirectory() || KEPT.has(entry.name)) continue;
    const dir = join(targetDir, entry.name);
    if (!existsSync(join(dir, TAG))) continue;
    if ((await lastChangeMs(dir)) < cutoffMs) stale.push(dir);
  }
  return stale;
}

/** The newest mtime among a target dir's probe folders. @param {string} dir */
async function lastChangeMs(dir) {
  let newest = 0;
  for (const probe of PROBES) {
    const info = await stat(join(dir, probe)).catch(() => null);
    if (info) newest = Math.max(newest, info.mtimeMs);
  }
  return newest;
}

/**
 * Removes a target dir, its CACHEDIR.TAG last, so a dir left half removed (a file in use) is
 * still recognised and finished next time. True when it is gone.
 * @param {string} dir
 */
async function removeTargetDir(dir) {
  let ok = true;
  for (const name of await readdir(dir).catch(() => [])) {
    if (name === TAG) continue;
    await rm(join(dir, name), { recursive: true, force: true, maxRetries: 2 }).catch(() => { ok = false; });
  }
  if (!ok) return false;
  return rm(dir, { recursive: true, force: true }).then(() => true, () => false);
}

/** Whether a cargo or rustc process builds, tests, checks or runs clippy; null if unknown. */
export async function cargoBuildRunning() {
  const lines = await commandLines();
  if (lines === null) return null;
  return lines.some((line) => BUILD_WORD.test(line));
}

/**
 * The command lines of the running cargo and rustc processes, or null if they can't be read.
 * @returns {Promise<string[] | null>}
 */
function commandLines() {
  const [cmd, args] = process.platform === "win32"
    ? ["powershell.exe", ["-NoProfile", "-NonInteractive", "-Command",
      "Get-CimInstance Win32_Process -Filter \"Name='cargo.exe' OR Name='rustc.exe'\" | ForEach-Object { $_.CommandLine }"]]
    : ["ps", ["-A", "-o", "args="]];
  return new Promise((resolve) => {
    const child = spawn(cmd, args, { stdio: ["ignore", "pipe", "ignore"], windowsHide: true });
    let out = "";
    child.stdout.on("data", (/** @type {Buffer} */ chunk) => { out += chunk.toString("utf8"); });
    child.on("error", () => resolve(null));
    child.on("close", (code) => {
      if (code !== 0) return resolve(null);
      const lines = out.split(/\r?\n/).filter(Boolean);
      // ps lists every process: keep cargo and rustc, as the Windows query does.
      resolve(process.platform === "win32" ? lines
        : lines.filter((line) => /^(cargo|rustc)$/.test(basename(line.split(" ")[0] ?? ""))));
    });
  });
}

/** Whether cargo-sweep is installed, asked once per process. @type {boolean | undefined} */
let sweepInstalled;

/**
 * One `cargo sweep` on `job.targetDir`, if cargo-sweep is installed.
 * @param {SweepJob} job
 * @returns {Promise<SweepStatus>}
 */
export function cargoSweep(job) {
  sweepInstalled ??= spawnSync("cargo", ["sweep", "--version"],
    { cwd: job.repoDir, stdio: "ignore", windowsHide: true }).status === 0;
  if (!sweepInstalled) return Promise.resolve("missing");
  return new Promise((resolve) => {
    const child = spawn("cargo", ["sweep", ...job.args], {
      cwd: job.repoDir, env: { ...process.env, CARGO_TARGET_DIR: job.targetDir },
      stdio: ["ignore", "ignore", "pipe"], windowsHide: true,
    });
    let err = "";
    child.stderr.on("data", (/** @type {Buffer} */ chunk) => { err += chunk.toString("utf8"); });
    child.on("error", () => resolve("failed"));
    child.on("close", (code) => {
      if (code !== 0) process.stderr.write(err.slice(-2000));
      resolve(code === 0 ? "ran" : "failed");
    });
  });
}

/** Free bytes on the disk holding `path`, 0 if unknown. @param {string} path */
function freeBytes(path) {
  try {
    const fs = statfsSync(path);
    return fs.bavail * fs.bsize;
  } catch {
    return 0;
  }
}

/** @param {number} bytes */
export function formatBytes(bytes) {
  if (bytes >= 1e9) return `${(bytes / 1e9).toFixed(1)} GB`;
  if (bytes >= 1e6) return `${(bytes / 1e6).toFixed(0)} MB`;
  return `${Math.round(bytes / 1e3)} kB`;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const repoDir = fileURLToPath(new URL("../..", import.meta.url));
  await cleanTarget({ repoDir, dryRun: process.argv.includes("--dry-run") });
}
