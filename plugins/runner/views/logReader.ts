// How a stored log's records become the log widget's commands (wiki: Runner plugin, Logs and
// history; Log widget, "How lines arrive"), and where a view is in it. Pure, so it is tested
// without a shell.
//
// Two ways, by what the widget already holds:
// - **From the start** (an empty log): the pages are split into whole lines here, each with the
//   time its first chunk was written, and sent a few `append { lines }` at a time, never one
//   command per record (the worker's watchdog stops a view past 120 messages a second). Lines still
//   open at the end go as chunks, so what follows completes them.
// - **Going on** (live records, or what a window missed): each record as it is, the chunks of one
//   stream that follow each other joined, so the widget completes its open lines itself.

import type { LogLine, LogStream } from "@papote/plugin/view";
import type { LogRecord, RunEnd } from "./logModel.ts";

/** What a view sends the widget for some records. */
export type LogOp =
  | { kind: "lines"; lines: LogLine[] }
  | { kind: "chunk"; text: string; stream: LogStream; ts: number | undefined }
  | { kind: "close"; stream: LogStream | undefined }
  | { kind: "end"; end: RunEnd };

/** Lines in one `append` at most (wiki: pages of 2,000 lines). */
export const LINES_PER_APPEND = 2000;
/** Text in one `append` at most, a margin under the widget's 256 KiB of JSON. */
const APPEND_CHARS = 96 * 1024;

/** Splits records into whole lines; see the file's head. */
export class Splitter {
  private open = new Map<LogStream, { text: string; ts: number | undefined }>();
  private lines: LogLine[] = [];
  private chars = 0;
  private ops: LogOp[] = [];

  /** Takes `records`; their ops wait for {@link Splitter.take}. */
  add(records: readonly LogRecord[]): void {
    for (const r of records) {
      if (r.kind === "chunk") this.chunk(r.text, r.stream, r.ts);
      else if (r.kind === "close") this.close(r.stream);
      else if (r.kind === "lines") for (const l of r.lines) this.push(l);
      else {
        this.close(undefined);
        this.flush();
        this.ops.push({ kind: "end", end: r.end });
      }
    }
  }

  /** The ops so far; with `last`, the lines still open too, as chunks the widget keeps open. */
  take(last: boolean): LogOp[] {
    this.flush();
    if (last) {
      for (const [stream, o] of this.open) this.ops.push({ kind: "chunk", text: o.text, stream, ts: o.ts });
      this.open.clear();
    }
    const out = this.ops;
    this.ops = [];
    return out;
  }

  private chunk(text: string, stream: LogStream, ts: number | undefined): void {
    const parts = text.split("\n");
    parts.forEach((part, i) => {
      const o = this.open.get(stream);
      const whole = (o?.text ?? "") + part;
      if (i < parts.length - 1) {
        this.open.delete(stream);
        this.push({ text: whole.endsWith("\r") ? whole.slice(0, -1) : whole, stream, ...time(o?.ts ?? ts) });
      } else if (whole !== "") {
        this.open.set(stream, { text: whole, ts: o?.ts ?? ts });
      }
    });
  }

  private close(stream: LogStream | undefined): void {
    for (const [s, o] of [...this.open]) {
      if (stream !== undefined && s !== stream) continue;
      this.open.delete(s);
      this.push({ text: o.text, stream: s, ...time(o.ts) });
    }
  }

  private push(line: LogLine): void {
    if (this.lines.length >= LINES_PER_APPEND || this.chars + line.text.length > APPEND_CHARS) this.flush();
    this.lines.push(line);
    this.chars += line.text.length;
  }

  private flush(): void {
    if (this.lines.length > 0) this.ops.push({ kind: "lines", lines: this.lines });
    this.lines = [];
    this.chars = 0;
  }
}

function time(ts: number | undefined): { ts?: number } {
  return ts === undefined ? {} : { ts };
}

/** Records as they are, the chunks of one stream that follow each other joined (the first one's time). */
export function asIs(records: readonly LogRecord[]): LogOp[] {
  const out: LogOp[] = [];
  for (const r of records) {
    const last = out[out.length - 1];
    if (r.kind === "chunk" && last?.kind === "chunk" && last.stream === r.stream && last.text.length + r.text.length <= APPEND_CHARS) {
      last.text += r.text;
    } else if (r.kind === "chunk") {
      out.push({ kind: "chunk", text: r.text, stream: r.stream, ts: r.ts });
    } else if (r.kind === "lines") {
      out.push({ kind: "lines", lines: r.lines });
    } else {
      out.push(r.kind === "close" ? { kind: "close", stream: r.stream } : { kind: "end", end: r.end });
    }
  }
  return out;
}

/** What a view does with new records at `[at, next)`, holding the log up to `have`. */
export type FeedAction = "take" | "skip" | "read";

/** `take` them (they start where the view is), `skip` them (it has them), or `read` what it missed first. */
export function feedAction(have: number, at: number, next: number): FeedAction {
  if (at === have) return "take";
  if (next <= have) return "skip";
  return at > have ? "read" : "skip";
}
