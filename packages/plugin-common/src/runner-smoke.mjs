// What the plugins' manual smoke scripts (`scripts/*-smoke.mjs`) share to run a built component
// in Papote's plugin runner as the host starts it: a lab folder in the temp folder, the printed
// checks, `--compile`, the start configuration on the first stdin line, then JSON-RPC messages,
// one per line, with the runner's own requests answered as a stand-in for the core.

import { spawn, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, rmSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { cargoTargetDir } from "../../../tools/cargo-target-dir.mjs";
import { which } from "../../../tools/release-common/which.mjs";

const repoRoot = fileURLToPath(new URL("../../..", import.meta.url));
const LAB_FOLDERS = ["ws", "app/data", "app/cache", "app/compiled"];
const STOP_GRACE_MS = 10000;

/** @typedef {string | string[]} RunnerCommand */

/**
 * @param {RunnerCommand} runner
 * @returns {[string, ...string[]]}
 */
function splitCommand(runner) {
  const [command, ...args] = Array.isArray(runner) ? runner : [runner];
  return [command, ...args];
}

/** The runner Cargo builds in the repository's target folder (`cargo build -p papote-plugin-runner`). */
export function defaultRunnerPath() {
  const exe = process.platform === "win32" ? ".exe" : "";
  return join(cargoTargetDir(repoRoot), "debug", `papote-plugin-runner${exe}`);
}

/** The absolute path of the program `name` in PATH's absolute folders (PATHEXT on Windows), or undefined. */
export function findProgram(name) {
  return which(name);
}

/** A temp folder with `ws`, `app/data`, `app/cache`, `app/compiled` and `extraFolders` (relative to it). */
export function createLab(prefix, extraFolders = []) {
  const dir = mkdtempSync(join(tmpdir(), prefix));
  const p = (...parts) => join(dir, ...parts);
  for (const folder of [...LAB_FOLDERS, ...extraFolders]) mkdirSync(p(folder), { recursive: true });
  return { dir, p, remove: () => rmSync(dir, { recursive: true, force: true }) };
}

/** A `check(name, ok, detail)` that prints `ok   name` or `FAIL name: detail`, and counts the failures. */
export function createChecker() {
  let failed = 0;
  return {
    check(name, ok, detail) {
      console.log(`${ok ? "ok  " : "FAIL"} ${name}${ok ? "" : `: ${detail}`}`);
      if (!ok) failed++;
    },
    get failed() {
      return failed;
    },
  };
}

/** Compiles `component` into the lab's cache for `plugin`, records the "compile" check and says whether it passed. */
export function compile({ runner, component, lab, plugin, check }) {
  const [command, ...args] = splitCommand(runner);
  const result = spawnSync(command, [...args, "--compile", component, lab.p("app/compiled", plugin)], { encoding: "utf8" });
  const passed = result.status === 0;
  check("compile", passed, result.stderr || result.error?.message);
  return passed;
}

/**
 * The start configuration: the workspace folder `grant` (lab-relative `folder`, `guest` path) and
 * `/data` read-write, no network, program or secret unless given, and the runner's usual limits.
 */
export function startConfig(lab, plugin, component, { grant = { folder: "ws", guest: "/workspace" }, network = [], programs = [], secrets = [], handlerCallMs = 15000, proxy } = {}) {
  return {
    plugin,
    workspace: "smoke",
    component,
    compiledRoot: lab.p("app/compiled"),
    compiledCache: lab.p("app/compiled", plugin),
    appData: lab.p("app"),
    ownData: lab.p("app/data"),
    ownCache: lab.p("app/cache"),
    preopens: [
      { host: lab.p(grant.folder), guest: grant.guest, access: "readWrite" },
      { host: lab.p("app/data"), guest: "/data", access: "readWrite" },
    ],
    network,
    programs,
    secrets,
    limits: { memoryBytes: 256 * 1024 * 1024, toolCallMs: 120000, handlerCallMs },
    ...(proxy ? { proxy } : {}),
  };
}

/**
 * Starts the runner with `config` and speaks JSON-RPC with it. `settings` answers its
 * `settings.get`; `onRequest(method, params)` answers its other requests with `{ result }` or
 * `{ error }` (none, or undefined, is the error -32601). `request` rejects when the runner is
 * silent for `timeoutMs` (or the limit given as its third argument) or ends; the runner's
 * notifications go to `notifications`.
 */
export function startSession({ runner, config, settings, timeoutMs, onRequest }) {
  const [command, ...args] = splitCommand(runner);
  const child = spawn(command, args, { stdio: ["pipe", "pipe", "pipe"] });
  let stderr = "";
  child.stderr.on("data", (chunk) => (stderr += chunk));
  const closed = new Promise((resolve) => child.once("close", resolve));
  const lines = createInterface({ input: child.stdout })[Symbol.asyncIterator]();
  const notifications = [];
  let settingsAsked = 0;
  let lastId = 0;

  const send = (message) => child.stdin.write(`${JSON.stringify(message)}\n`);
  const sendMessage = (message) => send({ jsonrpc: "2.0", ...message });
  send(config);

  /** The runner's next line, or null after `waitMs`; the timer is cleared either way. */
  async function nextLine(waitMs) {
    let timer;
    try {
      return await Promise.race([lines.next(), new Promise((resolve) => (timer = setTimeout(() => resolve(null), waitMs)))]);
    } finally {
      clearTimeout(timer);
    }
  }

  function answerRunner({ method, params }) {
    if (method === "settings.get") {
      settingsAsked++;
      return { result: settings };
    }
    return onRequest?.(method, params) ?? { error: { code: -32601, message: `the smoke's core has no ${method}` } };
  }

  async function request(method, params, waitMs = timeoutMs) {
    const mine = ++lastId;
    sendMessage({ id: mine, method, params });
    for (;;) {
      const next = await nextLine(waitMs);
      if (!next || next.done) throw new Error(`no answer to ${method}; stderr:\n${stderr}`);
      const message = JSON.parse(next.value);
      if (message.method === undefined) {
        if (message.id === mine) return message;
      } else if (message.id === undefined) notifications.push(message);
      else sendMessage({ id: message.id, ...answerRunner(message) });
    }
  }

  return {
    request,
    notifications,
    get stderr() {
      return stderr;
    },
    get settingsAsked() {
      return settingsAsked;
    },
    notify: (method, params) => sendMessage({ method, params }),
    initialize: () => request("initialize", { protocolVersion: "2025-06-18", capabilities: {}, clientInfo: { name: "smoke", version: "0" }, _meta: { "papote/settings": settings } }),
    async callTool(name, toolArguments, meta) {
      const answer = (await request("tools/call", { name, arguments: toolArguments, ...(meta ? { _meta: meta } : {}) })).result;
      return { text: answer?.content?.[0]?.text ?? "", isError: answer?.isError === true };
    },
    /** Ends the runner's stdin and waits for it to exit, killing it after `graceMs`. */
    async stop(graceMs = STOP_GRACE_MS) {
      child.stdin.end();
      let timer;
      const exited = await Promise.race([closed.then(() => true), new Promise((resolve) => (timer = setTimeout(() => resolve(false), graceMs)))]);
      clearTimeout(timer);
      if (!exited) {
        child.kill();
        await closed;
      }
    },
  };
}
