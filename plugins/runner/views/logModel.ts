// What the Run and History tabs read from the backend about a run's log (wiki: Runner plugin, Logs
// and history), checked before drawing: the `run.log` events, the `log` handler's pages, the `tail`
// answer, and the small choices made from them (the log's id, the divider that ends a run, the text
// Find looks for, where a path link goes). Pure, so it is tested without a shell.
//
// A stored log is a list of records, each what the log widget's `append` takes, or `{ end }`, the
// run's end (backend/src/stored.rs). A place in it is a byte offset the backend gives.

import { fileLink, toneOfState, type LogLine, type LogLinkEvent, type LogStream, type Tone } from "@papote/plugin/view";
import { asRun, asStoppedBy, type Run, type RunState, type StoppedBy } from "./model.ts";

/** The view event carrying a run's new records (`backend/src/pump.rs`'s `FEED`). */
export const FEED = "run.log";
/** The view event saying a run's log is stored to its end. */
export const RUN_ENDED = "run.ended";
/** The view event saying the history changed. */
export const HISTORY_CHANGED = "history.changed";
/** How long the view waits after a read failed before it tries again. */
export const RETRY_MS = 2000;
/** The longest text Find is given from an error line. */
const FIND_CHARS = 120;

/** A run's log id in the shell's store (wiki: `log` id `run:<id>`). */
export function logId(run: string): string {
  return `run:${run}`;
}

/** How a run ended, as its end record says. */
export interface RunEnd {
  state: RunState;
  exitCode: number | null;
  endedAt: number | null;
  /** The run was lost when Papote restarted. */
  onRestart: boolean;
  /** Papote stopped it itself (`worktree-end`: its folder's conversation ended). */
  stoppedBy: StoppedBy | null;
}

/** One record of a stored log. */
export type LogRecord =
  | { kind: "chunk"; text: string; stream: LogStream; ts: number | undefined }
  | { kind: "close"; stream: LogStream | undefined }
  | { kind: "lines"; lines: LogLine[] }
  | { kind: "end"; end: RunEnd };

/** New records of a run, at `[at, next)` in its stored log. */
export interface Feed {
  run: string;
  at: number;
  next: number;
  records: LogRecord[];
}

/** A page of a stored log. */
export interface Page {
  /** `kept`; `removed` (its file went); `none` (nothing printed yet). */
  state: "kept" | "removed" | "none";
  from: number;
  next: number;
  size: number;
  /** Bytes before `from` left out of a long log. */
  skipped: number;
  records: LogRecord[];
}

type Obj = Record<string, unknown>;

function obj(v: unknown): Obj | null {
  return typeof v === "object" && v !== null && !Array.isArray(v) ? (v as Obj) : null;
}

function num(v: unknown): number | null {
  return typeof v === "number" && Number.isFinite(v) ? v : null;
}

const STREAMS: ReadonlySet<string> = new Set(["stdout", "stderr", "system"]);
const END_STATES: ReadonlySet<string> = new Set(["succeeded", "failed", "stopped"]);

function stream(v: unknown): LogStream | undefined {
  return typeof v === "string" && STREAMS.has(v) ? (v as LogStream) : undefined;
}

function asLine(v: unknown): LogLine | null {
  const o = obj(v);
  if (!o || typeof o.text !== "string") return null;
  const line: LogLine = { text: o.text };
  const s = stream(o.stream);
  if (s) line.stream = s;
  const ts = num(o.ts);
  if (ts !== null) line.ts = ts;
  return line;
}

/** A record, or null when it is none this version knows (skipped). */
export function asRecord(v: unknown): LogRecord | null {
  const o = obj(v);
  if (!o) return null;
  if (typeof o.text === "string") return { kind: "chunk", text: o.text, stream: stream(o.stream) ?? "stdout", ts: num(o.ts) ?? undefined };
  if (o.close === true) return { kind: "close", stream: stream(o.stream) };
  if (Array.isArray(o.lines)) return { kind: "lines", lines: o.lines.map(asLine).filter((l): l is LogLine => l !== null) };
  const end = obj(o.end);
  if (end) {
    const state = typeof end.state === "string" && END_STATES.has(end.state) ? (end.state as RunState) : "stopped";
    return { kind: "end", end: { state, exitCode: num(end.exitCode), endedAt: num(end.endedAt), onRestart: end.endedOnRestart === true, stoppedBy: asStoppedBy(end.stoppedBy) } };
  }
  return null;
}

function records(v: unknown): LogRecord[] {
  return Array.isArray(v) ? v.map(asRecord).filter((r): r is LogRecord => r !== null) : [];
}

/** A `run.log` event's data, or null when it is not shaped as one. */
export function asFeed(v: unknown): Feed | null {
  const o = obj(v);
  const at = num(o?.at);
  const next = num(o?.next);
  if (!o || typeof o.run !== "string" || at === null || next === null || next < at) return null;
  return { run: o.run, at, next, records: records(o.records) };
}

/** The `log` handler's answer, or null when it is not shaped as one. */
export function asPage(v: unknown): Page | null {
  const o = obj(v);
  const from = num(o?.from);
  const next = num(o?.next);
  const size = num(o?.size);
  const state = o?.state;
  if (!o || from === null || next === null || size === null || (state !== "kept" && state !== "removed" && state !== "none")) return null;
  return { state, from, next, size, skipped: num(o.skipped) ?? 0, records: records(o.records) };
}

/** A `run.ended` event's data: the run and the size of its stored log. */
export function asEnded(v: unknown): { run: Run; size: number } | null {
  const o = obj(v);
  const run = asRun(o?.run);
  const size = num(o?.size);
  return run && size !== null ? { run, size } : null;
}

/** One of the last error lines of a failed run: the program's text, shown as text. */
export interface TailLine {
  text: string;
  stream: "stdout" | "stderr";
}

/** The backend's `tail` answer's lines, or null when it is not shaped as one. */
export function asTail(v: unknown): TailLine[] | null {
  const lines = obj(v)?.lines;
  if (!Array.isArray(lines)) return null;
  return lines.flatMap((l): TailLine[] => {
    const o = obj(l);
    const text = typeof o?.text === "string" ? o.text : "";
    if (text === "") return [];
    return [{ text, stream: o?.stream === "stdout" ? "stdout" : "stderr" }];
  });
}

/** What Find looks for to show an error line in the log: its start, without the cut's ellipsis. */
export function findQuery(text: string): string {
  const whole = text.endsWith("…") ? text.slice(0, -1) : text;
  return [...whole].slice(0, FIND_CHARS).join("");
}

/** The tone of the divider that ends a run. */
export function endTone(state: RunState): "success" | "danger" | "neutral" {
  const tone: Tone = toneOfState(state);
  return tone === "success" || tone === "danger" ? tone : "neutral";
}

/** Where a link in the log goes in Papote: a workspace file opens in Files at its line; anything else is not the view's (a URL the shell opens itself). */
export function linkHref(link: LogLinkEvent): string | null {
  if (link.kind !== "path" || link.resolved === undefined || link.resolved === "") return null;
  return fileLink(link.resolved, link.line);
}
