// The boot status under `pnpm dev`, where no desktop app reads papote-server's start-up lines.
// It mirrors the app's (crates/papote-app/src/boot_status.rs and boot_read.rs; the line
// protocol is crates/papote-core/src/boot.rs) closely enough for the boot screen: the same
// `BootStatus` shape, the same bounds on what is read. What differs: no automatic restarts
// (Retry only), and no 90 s limit (the first `cargo run` compiles for minutes).

import { Buffer } from "node:buffer";
import { performance } from "node:perf_hooks";

/** @typedef {import("../../bindings/BootStatus").BootStatus} BootStatus */
/** @typedef {import("../../bindings/BootFailure").BootFailure} BootFailure */
/** @typedef {import("../../bindings/BootStep").BootStep} BootStep */
/** @typedef {import("../../bindings/BootLogLine").BootLogLine} BootLogLine */
/** @typedef {import("../../bindings/FailureKind").FailureKind} FailureKind */
/** @typedef {import("../../bindings/LogSource").LogSource} LogSource */
/** @typedef {import("../../bindings/LogLevel").LogLevel} LogLevel */

/** The API version this shell speaks (papote_core::API_VERSION). */
const API = 1;
/** The longest line, in bytes; the most lines before ready; the longest text; log lines kept. */
export const MAX_LINE = 4096;
const MAX_LINES = 4096;
const MAX_TEXT = 400;
const MAX_LOG = 100;
const MAX_TOTAL = 100_000;

/** @type {readonly BootStep[]} */
const STEPS = ["server", "plugins", "workspace"];
/** @type {readonly FailureKind[]} */
const KINDS = [
  "port-in-use", "data-folder", "database", "missing-server", "could-not-start",
  "api-mismatch", "bad-output", "timed-out", "crashed", "other",
];
/** The fields of each line, `event` included. */
const FIELDS = /** @type {Record<string, string[]>} */ ({
  boot: ["event", "api"],
  step: ["event", "step"],
  progress: ["event", "done", "total"],
  log: ["event", "text"],
  waiting: ["event", "text"],
  failed: ["event", "kind", "reason"],
  ready: ["event", "port", "api"],
});

/** @param {unknown} v */
const isCount = (v) => typeof v === "number" && Number.isInteger(v) && v >= 0;

/** @param {unknown} v @returns {v is string} */
function isText(v) {
  return (
    typeof v === "string" &&
    v.trim() !== "" &&
    [...v].length <= MAX_TEXT &&
    // eslint-disable-next-line no-control-regex
    !/[\u{0}-\u{1f}\u{7f}-\u{9f}\u{202a}-\u{202e}\u{2066}-\u{2069}]/u.test(v)
  );
}

/**
 * One start-up line, checked as strictly as the app does, or why not.
 * @param {string} raw
 * @returns {{ line: Record<string, unknown> } | { refused: string }}
 */
export function parseLine(raw) {
  if (Buffer.byteLength(raw) > MAX_LINE) return { refused: "a line is too long" };
  /** @type {unknown} */
  let value;
  try {
    value = JSON.parse(raw);
  } catch {
    return { refused: "a line is not a start-up line" };
  }
  if (typeof value !== "object" || value === null || Array.isArray(value)) {
    return { refused: "a line is not a start-up line" };
  }
  const line = /** @type {Record<string, unknown>} */ (value);
  const fields = typeof line.event === "string" ? FIELDS[line.event] : undefined;
  const keys = Object.keys(line);
  if (!fields || keys.length !== fields.length || !keys.every((k) => fields.includes(k))) {
    return { refused: "a line is not a start-up line" };
  }
  const ok =
    (line.event === "boot" && isCount(line.api)) ||
    (line.event === "step" && STEPS.includes(/** @type {BootStep} */ (line.step))) ||
    (line.event === "progress" && isCount(line.done) && isCount(line.total) &&
      /** @type {number} */ (line.done) <= /** @type {number} */ (line.total) &&
      /** @type {number} */ (line.total) <= MAX_TOTAL) ||
    ((line.event === "log" || line.event === "waiting") && isText(line.text)) ||
    (line.event === "failed" && KINDS.includes(/** @type {FailureKind} */ (line.kind)) && isText(line.reason)) ||
    (line.event === "ready" && isCount(line.port) && isCount(line.api));
  return ok ? { line } : { refused: "a line is not a start-up line" };
}

export class DevBoot {
  seq = 0;
  attempt = 0;
  /** @type {BootStatus["phase"]} */
  phase = { kind: "starting" };
  /** @type {{ step: BootStep, since: number } | null} */
  step = null;
  /** @type {BootStatus["progress"]} */
  progress = null;
  /** @type {{ text: string, since: number } | null} */
  waiting = null;
  /** @type {BootLogLine[]} */
  log = [];
  lines = 0;
  started = false;

  /**
   * @param {string | null} logFile shown as the status's `logFile`
   * @param {(line: BootLogLine) => void} sink gets every log line (the log file)
   */
  constructor(logFile, sink) {
    this.logFile = logFile;
    this.sink = sink;
  }

  /** @param {LogSource} source @param {LogLevel} level @param {string} text */
  add(source, level, text) {
    const line = { atMs: Date.now(), source, level, text };
    this.log.push(line);
    if (this.log.length > MAX_LOG) this.log.shift();
    this.sink(line);
  }

  attemptBegins() {
    this.attempt += 1;
    this.phase = { kind: "starting" };
    this.step = null;
    this.progress = null;
    this.waiting = null;
    this.lines = 0;
    this.started = false;
    this.add("app", "info", this.attempt === 1 ? "starting papote-server" : `starting papote-server (attempt ${this.attempt})`);
  }

  /**
   * Reads one stdout line of the server before it is ready.
   * @param {string} raw
   * @returns {{ ready: number } | { failed: BootFailure } | null} null: read the next line
   */
  feed(raw) {
    this.lines += 1;
    if (this.lines > MAX_LINES) return { failed: badOutput("too many lines before the ready line") };
    const parsed = parseLine(raw);
    if ("refused" in parsed) return { failed: badOutput(parsed.refused) };
    const line = parsed.line;
    if ((line.event === "boot" || line.event === "ready") && line.api !== API) {
      return {
        failed: {
          kind: "api-mismatch",
          reason: `its server speaks API ${String(line.api)} and the app expects API ${API}; rebuild it.`,
        },
      };
    }
    if (line.event === "ready") {
      const port = /** @type {number} */ (line.port);
      return port > 0 && port <= 65535 ? { ready: port } : { failed: badOutput("papote-server announced an invalid port") };
    }
    if (line.event === "boot") {
      if (this.started) return { failed: badOutput("the first line came twice") };
      this.started = true;
      return null;
    }
    if (!this.started) return { failed: badOutput("a line came before the first one") };
    const now = performance.now();
    switch (line.event) {
      case "failed":
        return { failed: { kind: /** @type {FailureKind} */ (line.kind), reason: /** @type {string} */ (line.reason) } };
      case "step":
        this.step = { step: /** @type {BootStep} */ (line.step), since: now };
        this.progress = null;
        this.waiting = null;
        break;
      case "progress":
        this.progress = { done: /** @type {number} */ (line.done), total: /** @type {number} */ (line.total) };
        this.waiting = null;
        break;
      case "waiting":
        this.waiting = { text: /** @type {string} */ (line.text), since: now };
        break;
      case "log":
        this.waiting = null;
        this.add(this.step?.step ?? "server", "info", /** @type {string} */ (line.text));
        break;
    }
    return null;
  }

  ready() {
    this.phase = { kind: "ready" };
    this.step = null;
    this.progress = null;
    this.waiting = null;
    this.add("app", "info", "papote-server is ready");
  }

  /** @param {BootFailure} failure */
  gaveUp(failure) {
    this.phase = { kind: "failed", failure };
    this.step = null;
    this.progress = null;
    this.waiting = null;
    this.add("app", "warn", `Papote couldn't start: ${failure.reason}`);
  }

  /** @returns {BootStatus} the status now, with the next `seq` */
  status() {
    this.seq += 1;
    const now = performance.now();
    return {
      seq: this.seq,
      attempt: this.attempt,
      phase: this.phase,
      step: this.step?.step ?? null,
      stepElapsedMs: this.step ? Math.round(now - this.step.since) : null,
      progress: this.progress,
      waiting: this.waiting ? { text: this.waiting.text, elapsedMs: Math.round(now - this.waiting.since) } : null,
      log: [...this.log],
      logFile: this.logFile,
    };
  }
}

/** @param {string} why @returns {BootFailure} */
function badOutput(why) {
  return { kind: "bad-output", reason: `its server printed something other than its start-up lines (${why}).` };
}
