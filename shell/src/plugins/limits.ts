// The limits a view's worker must keep (row 115; wiki: Remote rendering, "As built in the MVP" and
// "Watchdog"). Every message a worker posts is checked here before it is read; a message that
// breaks a limit is never applied, and the view is stopped with the limit's code.
//
// Not built: the 128 MB memory cap (`memory-limit`). The shell has no reliable way to measure one
// worker's memory: `performance.measureUserAgentSpecificMemory` exists only in Chromium, needs
// cross-origin isolation, answers late (after a garbage collection) and for the whole page, and
// WebKit (Tauri on macOS and Linux) has nothing like it.

/** One message a worker posts, as JSON text in UTF-8 bytes: over it, `batch-too-large`. */
export const MAX_MESSAGE_BYTES = 1_000_000;
/** Records in one `mutations` message (one batch, sent once per frame): over it, the batch is hot. */
export const MAX_RECORDS_PER_BATCH = 1_000;
/** Messages a worker posts in any one second, all kinds: over it, the message is hot. */
export const MAX_MESSAGES_PER_SECOND = 120;
/** How long a limit may be passed before the view is stopped, `rate-limited`. */
export const SUSTAINED_MS = 5_000;
/** Two hot moments further apart than this are two bursts, not one sustained run. */
const STREAK_GAP_MS = 1_000;

export type LimitCode = "batch-too-large" | "rate-limited";

export interface LimitBreach {
  code: LimitCode;
  message: string;
}

/** A run of hot moments with no gap over STREAK_GAP_MS between them. */
class Streak {
  private since: number | null = null;
  private last = 0;

  /** Notes a hot moment; true once the run has lasted SUSTAINED_MS. */
  hot(now: number): boolean {
    if (this.since === null || now - this.last > STREAK_GAP_MS) this.since = now;
    this.last = now;
    return now - this.since >= SUSTAINED_MS;
  }
}

/** The limits of one worker; `check` each message it posts, in order. */
export class ViewLimits {
  /** When the last MAX_MESSAGES_PER_SECOND messages came (a ring; `next` is the oldest). */
  private readonly times: number[] = [];
  private next = 0;
  private readonly messageStreak = new Streak();
  private readonly recordStreak = new Streak();

  /** The limit `data` breaks, or null. */
  check(data: unknown, now: number): LimitBreach | null {
    const bytes = jsonByteLength(data, MAX_MESSAGE_BYTES);
    if (bytes > MAX_MESSAGE_BYTES) {
      return { code: "batch-too-large", message: `A message was over ${MAX_MESSAGE_BYTES / 1_000_000} MB.` };
    }
    if (this.overRate(now) && this.messageStreak.hot(now)) {
      return {
        code: "rate-limited",
        message: `The view sent over ${MAX_MESSAGES_PER_SECOND} messages a second for ${SUSTAINED_MS / 1000} s.`,
      };
    }
    if (recordCount(data) > MAX_RECORDS_PER_BATCH && this.recordStreak.hot(now)) {
      return {
        code: "rate-limited",
        message: `The view sent over ${MAX_RECORDS_PER_BATCH} records a frame for ${SUSTAINED_MS / 1000} s.`,
      };
    }
    return null;
  }

  /** True when this message and the MAX_MESSAGES_PER_SECOND before it came within one second. */
  private overRate(now: number): boolean {
    if (this.times.length < MAX_MESSAGES_PER_SECOND) {
      this.times.push(now);
      return false;
    }
    const oldest = this.times[this.next] ?? now; // the message MAX_MESSAGES_PER_SECOND back
    this.times[this.next] = now;
    this.next = (this.next + 1) % MAX_MESSAGES_PER_SECOND;
    return now - oldest < 1_000;
  }
}

function recordCount(data: unknown): number {
  if (typeof data !== "object" || data === null || Array.isArray(data)) return 0;
  const { t, records } = data as { t?: unknown; records?: unknown };
  return t === "mutations" && Array.isArray(records) ? records.length : 0;
}

/** Objects nested deeper than this count as over the limit: the walk is recursive, and a hostile value could be as deep as the stack. */
const MAX_NESTING = 1000;

/** What a count of a value's JSON bytes carries: the bytes so far, where to stop, the objects being walked. */
interface Count {
  total: number;
  limit: number;
  ancestors: Set<object>;
}

const over = (c: Count): boolean => c.total > c.limit;

/**
 * The UTF-8 length of `JSON.stringify(value)`, counted without building it, and given up once it
 * passes `limit` (the answer is then some number over `limit`). A worker posts a structured clone,
 * not text: a cycle, which has no JSON text, counts as over; binary data counts its bytes.
 */
export function jsonByteLength(value: unknown, limit: number): number {
  const count: Count = { total: 0, limit, ancestors: new Set<object>() };
  walk(count, value, false);
  return count.total;
}

function walk(c: Count, v: unknown, inArray: boolean): void {
  if (over(c)) return;
  if (addPrimitive(c, v, inArray)) return;
  if (v === null) {
    c.total += 4;
    return;
  }
  walkObject(c, v as object);
}

/** Counts a value that is not an object; answers whether it was one of those. */
function addPrimitive(c: Count, v: unknown, inArray: boolean): boolean {
  switch (typeof v) {
    case "string":
      c.total += stringBytes(v, c.limit - c.total);
      return true;
    case "number":
      c.total += Number.isFinite(v) ? String(v).length : 4;
      return true;
    case "boolean":
      c.total += v ? 4 : 5;
      return true;
    case "bigint":
      c.total += String(v).length;
      return true;
    case "undefined":
    case "function":
    case "symbol":
      if (inArray) c.total += 4; // null
      return true;
    default:
      return false;
  }
}

function walkObject(c: Count, object: object): void {
  if (object instanceof ArrayBuffer || ArrayBuffer.isView(object)) {
    c.total += object.byteLength;
    return;
  }
  if (c.ancestors.has(object) || c.ancestors.size >= MAX_NESTING) {
    c.total = Number.POSITIVE_INFINITY;
    return;
  }
  c.ancestors.add(object);
  if (Array.isArray(object)) {
    c.total += 2 + Math.max(0, object.length - 1);
    walkEach(c, object);
  } else if (object instanceof Map || object instanceof Set) {
    // JSON.stringify writes `{}`, but the clone holds every entry in memory.
    c.total += 2;
    walkEach(c, object);
  } else if (typeof Blob !== "undefined" && object instanceof Blob) {
    // A Blob or File has no keys, but the clone holds its bytes.
    c.total += object.size;
  } else if (!plainRecord(object)) {
    // Another clone-only object (an ImageData, an ImageBitmap…): its size cannot be read, so it is refused.
    c.total = Number.POSITIVE_INFINITY;
  } else {
    c.total += 2;
    walkRecord(c, object as Record<string, unknown>);
  }
  c.ancestors.delete(object);
}

/** The `Object.prototype.toString` tags of the small clonable kinds: a Date, a RegExp, an Error, a boxed primitive. */
const CLONABLE_TAGS: ReadonlySet<string> = new Set(["[object Date]", "[object RegExp]", "[object Error]", "[object Boolean]", "[object Number]", "[object String]"]);

/**
 * An object whose keys are all a clone holds: a plain object, or one of the small clonable kinds
 * (a Date, a RegExp, an Error, a boxed primitive) whose own keys JSON would write.
 */
function plainRecord(object: object): boolean {
  const proto: unknown = Object.getPrototypeOf(object);
  return proto === Object.prototype || proto === null || CLONABLE_TAGS.has(Object.prototype.toString.call(object));
}

function walkEach(c: Count, items: Iterable<unknown>): void {
  for (const item of items) {
    walk(c, item, true);
    if (over(c)) break;
  }
}

/** The own enumerable keys of a plain object, as JSON writes them: those holding undefined, a function or a symbol are left out. */
function walkRecord(c: Count, record: Record<string, unknown>): void {
  let first = true;
  for (const key in record) {
    if (!Object.hasOwn(record, key)) continue;
    const item = record[key];
    const t = typeof item;
    if (t === "undefined" || t === "function" || t === "symbol") continue;
    if (!first) c.total += 1;
    first = false;
    c.total += stringBytes(key, c.limit - c.total) + 1;
    walk(c, item, false);
    if (over(c)) break;
  }
}

/** A string's bytes as JSON text, quotes and escapes included; stops counting past `room`. */
function stringBytes(s: string, room: number): number {
  let n = 2;
  let i = 0;
  while (i < s.length && n <= room) {
    const c = s.codePointAt(i) ?? 0;
    n += codePointBytes(c);
    i += c > 0xffff ? 2 : 1;
  }
  return n;
}

/** The bytes one code point takes in JSON text: an escape, or its UTF-8 (a lone surrogate is written \udXXX). */
function codePointBytes(c: number): number {
  if (c === 0x22 || c === 0x5c || c === 0x08 || c === 0x0c || c === 0x0a || c === 0x0d || c === 0x09) return 2;
  if (c < 0x20) return 6;
  if (c < 0x80) return 1;
  if (c < 0x800) return 2;
  if (c > 0xffff) return 4;
  return c >= 0xd800 && c <= 0xdfff ? 6 : 3;
}
