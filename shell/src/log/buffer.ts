// One log's lines in the shell (wiki: Log widget, "How lines arrive" and "The cap and what is
// dropped"): a ring of whole lines numbered from 1 since the last `clear`, the open (unfinished)
// line of each stream, the SGR state each line starts in, and the cap. New text is split at line
// breaks only, which is cheap; escapes are parsed when a row is drawn (ansi.ts). No DOM, no Solid:
// the widget hears a change through `listen` and draws once per frame.

import type { LogLevel, LogLine, LogStream } from "@papote/plugin";
import { LOG_LINE_MAX_CHARS } from "@papote/plugin";
import { endState, plainOf, PLAIN, sgrOf, type Sgr } from "./ansi";

/** A divider's tone: a rule with words between lines ("Exited with code 101"). */
export type DividerTone = "neutral" | "success" | "danger";

/** A held line. Never changed in place: a change (an open line growing) puts a new record. */
export interface HeldLine {
  readonly text: string;
  readonly stream: LogStream;
  readonly level?: LogLevel;
  readonly ts?: number;
  /** The SGR state the line starts in. */
  readonly entry: Sgr;
  /** Characters cut off the end (the line was over {@link LOG_LINE_MAX_CHARS}). */
  readonly cut: number;
  /** Set on a divider: the text is its label. */
  readonly divider?: DividerTone;
}

export interface BufferCaps {
  lines: number;
  /** Text held, in UTF-16 code units (about a byte per character of ASCII output). */
  bytes: number;
}

/** What one line costs against the byte cap besides its text: the record around it. */
const LINE_COST = 48;

/** What a dropped line's slot holds until the ring is compacted. */
const GONE: HeldLine = Object.freeze({ text: "", stream: "system", entry: PLAIN, cut: 0 });

const STREAMS: readonly LogStream[] = ["stdout", "stderr", "system"];

function levelOfWord(word: string): LogLevel {
  if (word.startsWith("ERR")) return "error";
  if (word.startsWith("WARN")) return "warn";
  return word.toLowerCase() as LogLevel;
}

/** A level guessed from a line's start (`detectLevel`): `ERROR`, `WARN`, `INFO`, `DEBUG`, `TRACE`, `error:`, `warning:`. */
export function detectLevelOf(text: string): LogLevel | undefined {
  const plain = plainOf(text).trimStart();
  const word = /^(ERROR|ERR|WARN(?:ING)?|INFO|DEBUG|TRACE)\b/.exec(plain)?.[1];
  if (word) return levelOfWord(word);
  const rust = /^(error|warning)(?:\[[^\]]*\])?:/.exec(plain)?.[1];
  if (rust) return rust === "error" ? "error" : "warn";
  return undefined;
}

/**
 * A line's text after its carriage returns: what follows the last `\r` rewrites the line, in the
 * colours in force at that point. A `\r` at the very end is kept: it may be the first half of a
 * `\r\n` cut by a read, and the line is rewritten only when more text comes.
 */
export function afterReturns(text: string, entry: Sgr): string {
  const end = text.endsWith("\r") ? text.length - 1 : text.length;
  const at = text.lastIndexOf("\r", end - 1);
  if (at < 0) return text;
  return sgrOf(endState(text.slice(0, at), entry)) + text.slice(at + 1);
}

export class LogBuffer {
  private lines: HeldLine[] = [];
  private head = 0;
  /** The number of the line at `head`. */
  private firstNo = 1;
  private bytesHeld = 0;
  /** The open line of each stream, by its number. */
  private readonly open = new Map<LogStream, number>();
  /** The SGR state the next line of each stream starts in. */
  private readonly state = new Map<LogStream, Sgr>();
  /** Lines dropped by the cap since the last `clear` (the marker row), and since the last `takeDropped`. */
  private droppedTotal = 0;
  private droppedPending = 0;
  private readonly listeners = new Set<() => void>();
  /** Held lines by level (`none` for a line without one), for the filter's chips. */
  private readonly levelsHeld: Record<LogLevel | "none", number> = { error: 0, warn: 0, info: 0, debug: 0, trace: 0, none: 0 };
  /** Lines added since the last `clear`, and those of them that were errors (announce: "summary"). */
  private addedTotal = 0;
  private addedErrors = 0;
  private epochNo = 0;
  /** When it last took text (the 64 MiB ceiling empties the longest-idle log first). */
  lastActive = 0;
  detectLevel = false;

  constructor(private caps: BufferCaps, private readonly now: () => number = Date.now) {}

  get first(): number { return this.firstNo; }
  get held(): number { return this.lines.length - this.head; }
  /** The newest line's number; `first - 1` when none is held. */
  get total(): number { return this.firstNo + this.held - 1; }
  get bytes(): number { return this.bytesHeld; }
  get dropped(): number { return this.droppedTotal; }
  /** Rises at each `clear`: an index of the lines (find, filter) starts again when it changed. */
  get epoch(): number { return this.epochNo; }
  /** Lines added since the last `clear`, and errors among them. */
  get added(): { lines: number; errors: number } { return { lines: this.addedTotal, errors: this.addedErrors }; }

  /** Held lines of `level` (`none`: without a level). */
  levelCount(level: LogLevel | "none"): number {
    return this.levelsHeld[level];
  }

  /** Line `n` (its number), or undefined when it is not held. */
  line(n: number): HeldLine | undefined {
    if (n < this.firstNo || n > this.total) return undefined;
    return this.lines[this.head + n - this.firstNo];
  }

  /** Whether line `n` is still open (its stream may add to it). */
  isOpen(n: number): boolean {
    for (const v of this.open.values()) if (v === n) return true;
    return false;
  }

  /** Calls `fn` after every change; answers the way to stop. */
  listen(fn: () => void): () => void {
    this.listeners.add(fn);
    return () => { this.listeners.delete(fn); };
  }

  /** Lines dropped since the last call (the `dropped` event), then zero. */
  takeDropped(): number {
    const n = this.droppedPending;
    this.droppedPending = 0;
    return n;
  }

  setCaps(caps: BufferCaps): void {
    this.caps = caps;
    if (this.enforce()) this.changed();
  }

  /** Output as read from a pipe: split at `\n`, the last part kept open for the stream's next chunk. */
  appendChunk(text: string, opts: { stream?: LogStream; ts?: number; level?: LogLevel } = {}): void {
    const stream = opts.stream ?? "stdout";
    const parts = text.split("\n");
    parts.forEach((part, i) => {
      const last = i === parts.length - 1;
      if (last && part === "") return;
      this.extend(stream, part, opts.ts, opts.level);
      if (!last) this.finish(stream);
    });
    this.after();
  }

  /** Lines the view built: each one whole, its stream's open line (if any) left open. */
  appendLines(lines: readonly LogLine[]): void {
    for (const l of lines) {
      for (const text of l.text.split("\n")) {
        const stream = l.stream ?? "stdout";
        const t = afterReturns(text, PLAIN).replace(/\r$/, "");
        this.push(this.record(t, stream, PLAIN, l.ts, l.level));
      }
    }
    this.after();
  }

  /** Finishes the open line of `stream`, or of every stream. */
  close(stream?: LogStream): void {
    for (const s of stream ? [stream] : STREAMS) this.finish(s);
    this.after();
  }

  /** A rule with words, counted as a line of stream `system`. */
  divider(label: string, tone: DividerTone = "neutral"): void {
    this.push({ text: label, stream: "system", entry: PLAIN, cut: 0, divider: tone });
    this.after();
  }

  /** Empties the log; numbering restarts at 1. */
  clear(): void {
    this.lines = [];
    this.head = 0;
    this.firstNo = 1;
    this.bytesHeld = 0;
    this.open.clear();
    this.state.clear();
    this.droppedTotal = 0;
    this.droppedPending = 0;
    for (const k of Object.keys(this.levelsHeld) as (LogLevel | "none")[]) this.levelsHeld[k] = 0;
    this.addedTotal = 0;
    this.addedErrors = 0;
    this.epochNo += 1;
    this.changed();
  }

  /** Drops the oldest lines until at most `bytes` are held (the ceiling over all logs). */
  shrinkTo(bytes: number): void {
    let dropped = 0;
    const limit = Number.isNaN(bytes) ? 0 : bytes;
    while (this.held > 0 && this.bytesHeld > limit) {
      this.dropOldest();
      dropped += 1;
    }
    if (dropped > 0) this.changed();
  }

  /** Adds `part` (no `\n` in it) to the stream's open line, opening one when there is none. */
  private extend(stream: LogStream, part: string, ts: number | undefined, level: LogLevel | undefined): void {
    const n = this.open.get(stream);
    const old = n === undefined ? undefined : this.line(n);
    if (n === undefined || !old) {
      const entry = this.state.get(stream) ?? PLAIN;
      this.push(this.record(afterReturns(part, entry), stream, entry, ts, level));
      this.open.set(stream, this.total);
      return;
    }
    if (part === "") return;
    const joined = afterReturns(old.text + part, old.entry);
    const rewritten = part.includes("\r") || old.text.endsWith("\r");
    const cut = rewritten ? 0 : old.cut;
    this.replace(n, this.record(joined, stream, old.entry, old.ts ?? ts, old.level ?? level, cut));
  }

  /** Closes the stream's open line: a final `\r` (half of `\r\n`) goes, and the next line starts in its end state. */
  private finish(stream: LogStream): void {
    const n = this.open.get(stream);
    if (n === undefined) return;
    this.open.delete(stream);
    const old = this.line(n);
    if (!old) return;
    if (old.text.endsWith("\r")) this.replace(n, { ...old, text: old.text.slice(0, -1) });
    this.state.set(stream, endState(old.text, old.entry));
  }

  private record(text: string, stream: LogStream, entry: Sgr, ts: number | undefined, level: LogLevel | undefined, cut = 0): HeldLine {
    let t = text;
    let c = cut;
    if (t.length > LOG_LINE_MAX_CHARS) {
      c += t.length - LOG_LINE_MAX_CHARS;
      t = t.slice(0, LOG_LINE_MAX_CHARS);
    }
    const lvl = level ?? (this.detectLevel ? detectLevelOf(t) : undefined);
    const line: { -readonly [K in keyof HeldLine]: HeldLine[K] } = { text: t, stream, entry, cut: c };
    if (lvl !== undefined) line.level = lvl;
    if (ts !== undefined) line.ts = ts;
    return line;
  }

  private push(line: HeldLine): void {
    this.lines.push(line);
    this.bytesHeld += line.text.length + LINE_COST;
    this.levelsHeld[line.level ?? "none"] += 1;
    this.addedTotal += 1;
    if (line.level === "error") this.addedErrors += 1;
  }

  private replace(n: number, line: HeldLine): void {
    const i = this.head + n - this.firstNo;
    const old = this.lines[i];
    if (!old) return;
    this.bytesHeld += line.text.length - old.text.length;
    this.levelsHeld[old.level ?? "none"] -= 1;
    this.levelsHeld[line.level ?? "none"] += 1;
    if (line.level === "error" && old.level !== "error") this.addedErrors += 1;
    this.lines[i] = line;
  }

  private dropOldest(): void {
    const old = this.lines[this.head];
    if (!old) return;
    this.bytesHeld -= old.text.length + LINE_COST;
    this.levelsHeld[old.level ?? "none"] -= 1;
    // The record goes at once, so its text is freed before the array is compacted.
    this.lines[this.head] = GONE;
    this.head += 1;
    this.firstNo += 1;
    this.droppedTotal += 1;
    this.droppedPending += 1;
    for (const [s, n] of this.open) if (n < this.firstNo) this.open.delete(s);
    if (this.head > 4096 && this.head * 2 > this.lines.length) {
      this.lines = this.lines.slice(this.head);
      this.head = 0;
    }
  }

  /** Drops oldest whole lines while over a cap; answers whether any went. */
  private enforce(): boolean {
    // A cap that is NaN holds nothing back: read as the strictest, not as none.
    const maxLines = Number.isNaN(this.caps.lines) ? 1 : Math.max(1, this.caps.lines);
    const maxBytes = Number.isNaN(this.caps.bytes) ? 0 : this.caps.bytes;
    let any = false;
    while (this.held > 1 && (this.held > maxLines || this.bytesHeld > maxBytes)) {
      this.dropOldest();
      any = true;
    }
    return any;
  }

  private after(): void {
    this.lastActive = this.now();
    this.enforce();
    this.changed();
  }

  private changed(): void {
    // A snapshot: a listener may subscribe or unsubscribe while it is notified.
    for (const fn of [...this.listeners]) fn();
  }
}
