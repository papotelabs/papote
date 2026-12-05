// What a view (`append`, `find.open`, `filter.set`) or a backend (`feed`) sends a log, read from the untrusted message:
// shapes checked, unknown values left out, never trusted. Pure.

import type { LogLevel, LogLine, LogMatchOptions, LogStream } from "@papote/plugin";
import { LOG_APPEND_MAX_BYTES } from "@papote/plugin";
import type { DividerTone } from "./buffer";

export type AppendOp =
  | { kind: "chunk"; text: string; stream?: LogStream; ts?: number; level?: LogLevel }
  | { kind: "lines"; lines: LogLine[] }
  | { kind: "close"; stream?: LogStream };

/** Why an `append` or a `feed` was refused, as the `error` event's `code`. */
export type AppendRefusal = { code: "too-large" | "bad-args"; message: string };

const LEVELS: ReadonlySet<string> = new Set(["error", "warn", "info", "debug", "trace"]);
const STREAMS: ReadonlySet<string> = new Set(["stdout", "stderr", "system"]);

export function levelOf(v: unknown): LogLevel | undefined {
  return typeof v === "string" && LEVELS.has(v) ? (v as LogLevel) : undefined;
}

export function streamOf(v: unknown): LogStream | undefined {
  return typeof v === "string" && STREAMS.has(v) ? (v as LogStream) : undefined;
}

function tsOf(v: unknown): number | undefined {
  return typeof v === "number" && Number.isFinite(v) ? v : undefined;
}

function isRecord(v: unknown): v is Record<string, unknown> {
  return typeof v === "object" && v !== null && !Array.isArray(v);
}

/** Bytes of `value`'s JSON text, UTF-8. */
export function jsonBytes(value: unknown): number {
  try {
    return new TextEncoder().encode(JSON.stringify(value)).length;
  } catch {
    return Infinity;
  }
}

/** `append`'s arguments (or a `feed` notice's `data`) as an operation, or why not. */
export function appendOpOf(args: unknown, maxBytes = LOG_APPEND_MAX_BYTES): AppendOp | AppendRefusal {
  if (!isRecord(args)) return { code: "bad-args", message: "append: the arguments are not an object." };
  const size = jsonBytes(args);
  if (size > maxBytes) return { code: "too-large", message: `append: ${size} bytes, over the ${maxBytes} an append may carry.` };
  if (args.close === true) {
    const stream = streamOf(args.stream);
    return stream ? { kind: "close", stream } : { kind: "close" };
  }
  if (Array.isArray(args.lines)) return { kind: "lines", lines: linesOf(args.lines) };
  if (typeof args.text !== "string") return { code: "bad-args", message: "append: give text, lines or close." };
  return { kind: "chunk", text: args.text, ...metaOf(args) };
}

type LineMeta = { level?: LogLevel; stream?: LogStream; ts?: number };

/** The level, stream and timestamp of a message, those that are valid. */
function metaOf(src: Record<string, unknown>): LineMeta {
  const meta: LineMeta = {};
  const level = levelOf(src.level);
  const stream = streamOf(src.stream);
  const ts = tsOf(src.ts);
  if (level) meta.level = level;
  if (stream) meta.stream = stream;
  if (ts !== undefined) meta.ts = ts;
  return meta;
}

/** The lines that are objects with a text; the others are left out. */
function linesOf(raw: readonly unknown[]): LogLine[] {
  const lines: LogLine[] = [];
  for (const l of raw) {
    if (isRecord(l) && typeof l.text === "string") lines.push({ text: l.text, ...metaOf(l) });
  }
  return lines;
}

/** `divider`'s arguments: a label (at most 500 characters), and a tone. */
export function dividerOf(args: Record<string, unknown>): { label: string; tone: DividerTone } | null {
  if (typeof args.label !== "string") return null;
  const tone = args.tone === "success" || args.tone === "danger" ? args.tone : "neutral";
  return { label: args.label.replace(/[\r\n]+/g, " ").slice(0, 500), tone };
}

/**
 * Find's or the filter's options as a view sends them: booleans only, the rest left out. A view
 * never runs a regular expression: it would run on the UI thread, where a pattern that backtracks
 * (`(a+)+$`) hangs the window, and the watchdog watches only the view's worker. So `regexp` is
 * left out, and a view that sets the text sets it as literal text (`regexp: false`), even when the
 * person had turned regular expressions on. Only the person's own toolbar turns them on.
 */
export function viewMatchOptionsOf(value: unknown, setsText: boolean): Partial<LogMatchOptions> | undefined {
  const out: Partial<LogMatchOptions> = {};
  if (isRecord(value)) {
    for (const k of ["caseSensitive", "wholeWord"] as const) if (typeof value[k] === "boolean") out[k] = value[k];
  }
  if (setsText) out.regexp = false;
  return Object.keys(out).length > 0 ? out : undefined;
}

/** What a view's `find.open` asks for: the query, and its options (viewMatchOptionsOf). */
export function viewFindOf(args: Record<string, unknown>): { query?: string; options?: Partial<LogMatchOptions> } {
  const query = typeof args.query === "string" ? args.query : undefined;
  const options = viewMatchOptionsOf(args.options, query !== undefined);
  return { ...(query !== undefined ? { query } : {}), ...(options ? { options } : {}) };
}

/** The filter a view's `filter.set` asks for: the fields that are valid (options: viewMatchOptionsOf). */
export function viewFilterOf(args: Record<string, unknown>): { text?: string; options?: Partial<LogMatchOptions>; levels?: LogLevel[] } {
  const next: { text?: string; options?: Partial<LogMatchOptions>; levels?: LogLevel[] } = {};
  if (typeof args.text === "string") next.text = args.text;
  const options = viewMatchOptionsOf(args.options, next.text !== undefined);
  if (options) next.options = options;
  if (Array.isArray(args.levels)) next.levels = args.levels.flatMap((l) => { const v = levelOf(l); return v ? [v] : []; });
  return next;
}
