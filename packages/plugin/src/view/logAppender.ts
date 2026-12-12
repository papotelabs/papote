// A view's side of `ui-log` (wiki: Log widget, "How lines arrive"): it collects the text a view
// has for a log and sends it as a few `append` commands, never one per line. A watchdog stops a
// view that posts more than 120 messages within a second for 5 s; flushing every 50 ms sends at
// most 20 a second for one stream.

import type { LogAppendArgs, LogChunk, LogLevel, LogLine, LogStream } from "../log.js";
import { LOG_APPEND_MAX_BYTES } from "../log.js";

/** How the appender sends: the view's `command` on the node. */
export type AppendSender = (args: LogAppendArgs) => void;

export interface LogAppenderOptions {
  /** How long text waits to be sent with what follows; 50 ms. */
  flushMs?: number;
  /** A timer; the worker's `setTimeout` by default (tests pass their own). */
  later?: (fn: () => void, ms: number) => unknown;
}

export interface LogAppender {
  /** Raw output, as read from a pipe: lines are split by the widget, the last one kept open. */
  write(text: string, options?: { stream?: LogStream; level?: LogLevel; ts?: number }): void;
  /** Lines the view built itself. */
  lines(lines: readonly LogLine[]): void;
  /** Finishes the open line of `stream` (or every stream): the program ended without a final newline. */
  close(stream?: LogStream): void;
  /** Sends what waits now. */
  flush(): void;
}

type Piece =
  | { kind: "text"; text: string; stream?: LogStream; level?: LogLevel; ts?: number }
  | { kind: "lines"; lines: LogLine[] }
  | { kind: "close"; stream?: LogStream };

/** Text of one append, kept under the widget's limit with room for the JSON around it. */
const MAX_TEXT = Math.floor(LOG_APPEND_MAX_BYTES / 2);

/**
 * An appender over `send`. Consecutive text of the same stream and level goes as one chunk (the
 * first piece's `ts` for all of it); a long one is cut in parts under the widget's limit.
 */
export function createLogAppender(send: AppendSender, options: LogAppenderOptions = {}): LogAppender {
  const flushMs = options.flushMs ?? 50;
  const later = options.later ?? ((fn: () => void, ms: number) => setTimeout(fn, ms));
  let pieces: Piece[] = [];
  let scheduled = false;

  const schedule = () => {
    if (scheduled) return;
    scheduled = true;
    later(() => {
      scheduled = false;
      flush();
    }, flushMs);
  };

  const flush = () => {
    const out = pieces;
    pieces = [];
    for (const piece of out) {
      if (piece.kind === "lines") sendLines(send, piece.lines);
      else if (piece.kind === "close") send(piece.stream === undefined ? { close: true } : { close: true, stream: piece.stream });
      else sendText(send, piece);
    }
  };

  return {
    write(text, opts = {}) {
      if (text === "") return;
      const last = pieces.at(-1);
      if (last?.kind === "text" && last.stream === opts.stream && last.level === opts.level) last.text += text;
      else pieces.push({ kind: "text", text, ...opts });
      schedule();
    },
    lines(lines) {
      if (lines.length === 0) return;
      const last = pieces.at(-1);
      if (last?.kind === "lines") last.lines.push(...lines);
      else pieces.push({ kind: "lines", lines: [...lines] });
      schedule();
    },
    close(stream) {
      pieces.push(stream === undefined ? { kind: "close" } : { kind: "close", stream });
      schedule();
    },
    flush,
  };
}

function sendText(send: AppendSender, piece: Extract<Piece, { kind: "text" }>): void {
  for (let at = 0; at < piece.text.length; at += MAX_TEXT) {
    const args: LogChunk = { text: piece.text.slice(at, at + MAX_TEXT) };
    if (piece.stream !== undefined) args.stream = piece.stream;
    if (piece.level !== undefined) args.level = piece.level;
    if (piece.ts !== undefined) args.ts = piece.ts;
    send(args);
  }
}

function sendLines(send: AppendSender, lines: readonly LogLine[]): void {
  let part: LogLine[] = [];
  let size = 0;
  for (const line of lines) {
    const n = line.text.length + 64;
    if (part.length > 0 && size + n > MAX_TEXT) {
      send({ lines: part });
      part = [];
      size = 0;
    }
    part.push(line);
    size += n;
  }
  if (part.length > 0) send({ lines: part });
}
