// The window reports its console errors and warnings, uncaught errors and unhandled rejections to
// papote-server (`windowConsole.report`), so an agent can read them (`papote.window_console`) when
// a bug shows only in the person's window. Read-only: it observes, never changes behaviour.
//
// It starts at boot, before the connection exists: entries wait in a small ring buffer and leave
// in batches once a sender is attached and open. Secrets are redacted before an entry is made.
// Plain objects only get own properties here: the main frame's Object.prototype is frozen.

import type { ConsoleSource } from "@bindings/ConsoleSource";
import type { WindowConsoleEntryParams } from "@bindings/WindowConsoleEntryParams";
import type { WindowConsoleReportParams } from "@bindings/WindowConsoleReportParams";
import { RpcFailure, codes } from "./rpc";

/** Unsent entries kept; the oldest go first. */
export const BUFFER_MAX = 200;
/** Entries per `windowConsole.report` call (the server's limit). */
export const BATCH_MAX = 50;
/** At most one call per this many milliseconds. */
export const SEND_INTERVAL_MS = 2000;
export const TEXT_MAX = 2000;
export const STACK_MAX_CHARS = 1000;
export const STACK_MAX_LINES = 6;
/** What is looked at of a very long text before it is redacted and cut. */
const RAW_MAX = 20000;
const DEPTH_MAX = 3;
const ITEMS_MAX = 20;
const REDACTED = "[redacted]";

const SECRET_PATTERNS: readonly RegExp[] = [
  /eyJ[\w-]+\.eyJ[\w-]+\.[\w-]+/g, // JWT
  /\bBearer\s+[\w.~+/=-]+/gi,
  /github_pat_\w+/g,
  /\bgh[pousr]_[A-Za-z0-9]+/g, // ghp_, gho_, …
  /\bsk-[\w-]{8,}/g,
  /\bxox[abpr]-[\w-]+/g,
  /\bAKIA[0-9A-Z]{16}\b/g,
  /[0-9a-fA-F]{32,}/g, // the launch token, hashes, keys in hex
];
const AUTHORIZATION = /(\bauthorization\s*:\s*)(?:(?:Bearer|Basic)\s+)?[^\s,;"']+/gi;
const KEY_NAME = String.raw`\b(?:token|password|secret|api_?key)`;
const KEY_SEPARATOR = String.raw`(?:\s*=\s*|["']\s*:\s*)`;
const KEY_VALUE_TEXT = String.raw`("[^"]*"|'[^']*'|[^\s&,;"']+)`;
const KEY_VALUE = new RegExp(`(${KEY_NAME}${KEY_SEPARATOR})${KEY_VALUE_TEXT}`, "gi");

/** Replaces what looks like a secret by `[redacted]`: tokens, keys, JWTs, and the value of `token=`, `password=` and the like. */
export function redact(text: string): string {
  let out = text.replace(AUTHORIZATION, `$1${REDACTED}`).replace(KEY_VALUE, `$1${REDACTED}`);
  for (const pattern of SECRET_PATTERNS) out = out.replace(pattern, REDACTED);
  return out;
}

function nameAndMessage(error: Error): string {
  try {
    const name = error.name;
    const message = error.message;
    return message === "" ? name : `${name}: ${message}`;
  } catch {
    return "Error";
  }
}

function isNode(value: object): boolean {
  return typeof Node !== "undefined" && value instanceof Node;
}

/** A value that is not an object as text; `undefined` for an object (or null). */
function showPrimitive(value: unknown, depth: number): string | undefined {
  switch (typeof value) {
    case "string":
      if (depth === 0) return value;
      return JSON.stringify(value.length > 200 ? `${value.slice(0, 200)}…` : value);
    case "bigint":
      return `${value}n`;
    case "symbol":
      return String(value);
    case "function":
      return `[Function ${value.name}]`;
    case "undefined":
      return "undefined";
    case "number":
    case "boolean":
      return String(value);
    default:
      return undefined;
  }
}

/** The first items of an array or the first keys of an object, shown one level deeper. */
function showMembers(object: object, depth: number, seen: WeakSet<object>): string {
  const parts: string[] = [];
  if (Array.isArray(object)) {
    for (let i = 0; i < Math.min(object.length, ITEMS_MAX); i++) parts.push(safeShow(() => object[i], depth, seen));
    if (object.length > ITEMS_MAX) parts.push("…");
    return `[${parts.join(", ")}]`;
  }
  const keys = Object.keys(object);
  for (const key of keys.slice(0, ITEMS_MAX)) {
    parts.push(`${key}: ${safeShow(() => (object as Record<string, unknown>)[key], depth, seen)}`);
  }
  if (keys.length > ITEMS_MAX) parts.push("…");
  return `{${parts.join(", ")}}`;
}

function showObject(object: object, depth: number, seen: WeakSet<object>): string {
  if (object instanceof Error) return nameAndMessage(object);
  if (isNode(object)) return `<${(object as Node).nodeName.toLowerCase()}>`;
  if (seen.has(object)) return "[Circular]";
  if (depth >= DEPTH_MAX) return Array.isArray(object) ? "[Array]" : "[Object]";
  seen.add(object);
  try {
    return showMembers(object, depth, seen);
  } finally {
    seen.delete(object);
  }
}

function show(value: unknown, depth: number, seen: WeakSet<object>): string {
  const primitive = showPrimitive(value, depth);
  if (primitive !== undefined) return primitive;
  if (value === null) return "null";
  return showObject(value as object, depth, seen);
}

/** One nested value, read and shown without ever throwing (a getter can). */
function safeShow(read: () => unknown, depth: number, seen: WeakSet<object>): string {
  try {
    return show(read(), depth + 1, seen);
  } catch {
    return "[Throws]";
  }
}

/** One value as text, safe for circular structures, BigInt, throwing getters and DOM nodes; never throws. */
export function formatValue(value: unknown): string {
  try {
    return show(value, 0, new WeakSet());
  } catch {
    return "[Unserializable]";
  }
}

function cap(text: string, max: number): string {
  return text.length > max ? `${text.slice(0, max)}…` : text;
}

/** A stack cut to its first lines and characters; `undefined` for none. */
export function trimStack(stack: unknown): string | undefined {
  if (typeof stack !== "string" || stack === "") return undefined;
  return cap(stack.slice(0, RAW_MAX).split("\n").slice(0, STACK_MAX_LINES).join("\n"), STACK_MAX_CHARS);
}

/** `console` arguments as one redacted, capped text, and the stack of the first Error among them. */
export function formatArgs(args: readonly unknown[]): { text: string; stack?: string } {
  const text = cap(redact(args.map(formatValue).join(" ").slice(0, RAW_MAX)), TEXT_MAX);
  const error = args.find((arg): arg is Error => arg instanceof Error);
  let stack: string | undefined;
  try {
    stack = error ? trimStack(error.stack) : undefined;
  } catch {
    stack = undefined;
  }
  return stack === undefined ? { text } : { text, stack: redact(stack) };
}

/** What the reporter needs of the connection: tests pass a fake. */
export interface ReportSender {
  isOpen(): boolean;
  send(params: WindowConsoleReportParams): Promise<unknown>;
  /** Called each time the connection opens (first time or again). Returns what stops it. */
  onOpen(handler: () => void): () => void;
}

export interface WindowConsoleDeps {
  win?: Window & typeof globalThis;
  console?: Console;
  now?: () => number;
  setTimer?: (fn: () => void, ms: number) => unknown;
  clearTimer?: (handle: unknown) => void;
  intervalMs?: number;
}

export interface WindowConsole {
  /** Wraps `console.error` and `console.warn` and listens for errors; false (and nothing done) outside the main frame. */
  install(): boolean;
  /** Restores the console and removes the listeners. Entries not yet sent stay. */
  uninstall(): void;
  /** Where entries go once it is open; replaces a sender attached before. Returns what detaches it. */
  attach(sender: ReportSender): () => void;
  /** The window's id in the reports. */
  readonly windowId: string;
  /** Unsent entries, oldest first (for tests). */
  pending(): readonly WindowConsoleEntryParams[];
  /** Entries dropped because the server refused their batch for good (for tests). */
  dropped(): number;
}

/** True when the server answered with an error (retrying would fail again); false for a transport failure or anything else. */
function isServerRefusal(error: unknown): boolean {
  return error instanceof RpcFailure && error.code !== codes.disconnected;
}

function newWindowId(): string {
  const bytes = new Uint8Array(12);
  crypto.getRandomValues(bytes);
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}

/** The reporter. `installWindowConsole` makes the one the app uses. */
export function createWindowConsole(deps: WindowConsoleDeps = {}): WindowConsole {
  const win = deps.win ?? window;
  const con = deps.console ?? console;
  const now = deps.now ?? (() => Date.now());
  const setTimer = deps.setTimer ?? ((fn: () => void, ms: number) => setTimeout(fn, ms));
  const clearTimer = deps.clearTimer ?? ((h: unknown) => { clearTimeout(h as ReturnType<typeof setTimeout>); });
  const intervalMs = deps.intervalMs ?? SEND_INTERVAL_MS;
  const windowId = newWindowId();

  let buffer: WindowConsoleEntryParams[] = [];
  let sender: ReportSender | null = null;
  let stopOpen: (() => void) | null = null;
  let timer: unknown = null;
  let inflight = false;
  let droppedCount = 0;
  /** True while the reporter itself runs: whatever it logs is not captured again. */
  let busy = false;
  let installed: { error: Console["error"]; warn: Console["warn"]; remove: () => void } | null = null;

  /** Runs the reporter's own work with capture off, so nothing it logs comes back; never throws. */
  function internal(fn: () => void): void {
    const before = busy;
    busy = true;
    try {
      fn();
    } catch {
      // The reporter never throws into the page.
    } finally {
      busy = before;
    }
  }

  /** Captures only when the reporter is not itself running (a log of its own is not captured). */
  function guarded(fn: () => void): void {
    if (!busy) internal(fn);
  }

  function schedule(): void {
    if (timer !== null || inflight || buffer.length === 0 || !sender) return;
    timer = setTimer(() => {
      timer = null;
      tick();
    }, intervalMs);
  }

  function tick(): void {
    const current = sender;
    if (!current || inflight || buffer.length === 0) return;
    let open = false as boolean;
    internal(() => { open = current.isOpen(); });
    if (!open) return; // onOpen schedules again
    const batch = buffer.slice(0, BATCH_MAX);
    inflight = true;
    const done = (sent: boolean, rejected = false) => {
      internal(() => {
        inflight = false;
        if (sent || rejected) buffer = buffer.filter((entry) => !batch.includes(entry));
        if (rejected) droppedCount += batch.length;
        schedule();
      });
    };
    internal(() => {
      // `Promise.try` is not assumed; an async arrow runs `send` at once, and a synchronous throw becomes a rejection handled below.
      (async () => current.send({ window: windowId, entries: batch }))()
        .then(() => { done(true); }, (error: unknown) => { done(false, isServerRefusal(error)); });
    });
  }

  function add(source: ConsoleSource, level: "error" | "warn", text: string, stack?: string): void {
    const entry: WindowConsoleEntryParams = stack === undefined
      ? { time: now(), level, source, text }
      : { time: now(), level, source, text, stack };
    buffer.push(entry);
    if (buffer.length > BUFFER_MAX) buffer.splice(0, buffer.length - BUFFER_MAX);
    schedule();
  }

  function wrap(level: "error" | "warn"): Console["error"] {
    // eslint-disable-next-line @typescript-eslint/unbound-method -- called with `con` as this, below
    const original = con[level];
    return function wrapped(...args: unknown[]): void {
      try {
        Reflect.apply(original, con, args);
      } catch {
        // The page's own console call must not fail because of us.
      }
      guarded(() => {
        const { text, stack } = formatArgs(args);
        add("console", level, text, stack);
      });
    };
  }

  function onError(event: Event): void {
    guarded(() => {
      if (typeof ErrorEvent !== "undefined" && event instanceof ErrorEvent) {
        const where = event.filename ? ` (${event.filename}:${event.lineno}:${event.colno})` : "";
        const error: unknown = event.error;
        const message = event.message || (error instanceof Error ? nameAndMessage(error) : "Script error");
        const stack = error instanceof Error ? trimStack(error.stack) : undefined;
        add("error", "error", cap(redact(`${message}${where}`.slice(0, RAW_MAX)), TEXT_MAX), stack === undefined ? undefined : redact(stack));
        return;
      }
      // A resource that failed to load (error events of elements do not bubble: captured).
      const target = event.target;
      if (typeof Element !== "undefined" && target instanceof Element) {
        const url = target.getAttribute("src") ?? target.getAttribute("href") ?? "";
        const bare = url.split(/[?#]/)[0] ?? "";
        add("error", "error", cap(redact(`Failed to load <${target.localName}> ${bare}`), TEXT_MAX));
      }
    });
  }

  function onRejection(event: Event): void {
    guarded(() => {
      const reason: unknown = (event as PromiseRejectionEvent).reason;
      const { text, stack } = formatArgs([reason]);
      add("unhandledrejection", "error", text, stack);
    });
  }

  return {
    windowId,
    pending: () => buffer,
    dropped: () => droppedCount,
    install() {
      if (installed) return true;
      if (win.top !== win) return false;
      const originalError = con.error;
      const originalWarn = con.warn;
      try {
        con.error = wrap("error");
        con.warn = wrap("warn");
      } catch {
        // A console that cannot be written: events are still listened to, the wrap is skipped.
      }
      win.addEventListener("error", onError, true);
      win.addEventListener("unhandledrejection", onRejection);
      installed = {
        error: originalError,
        warn: originalWarn,
        remove: () => {
          win.removeEventListener("error", onError, true);
          win.removeEventListener("unhandledrejection", onRejection);
        },
      };
      return true;
    },
    uninstall() {
      if (!installed) return;
      const { error, warn, remove } = installed;
      installed = null;
      remove();
      try {
        con.error = error;
        con.warn = warn;
      } catch {
        // Nothing to restore if the wrap never took.
      }
    },
    attach(next) {
      stopOpen?.();
      sender = next;
      stopOpen = next.onOpen(() => { schedule(); });
      schedule();
      return () => {
        if (sender !== next) return;
        stopOpen?.();
        stopOpen = null;
        sender = null;
        if (timer !== null) clearTimer(timer);
        timer = null;
      };
    },
  };
}

let shared: WindowConsole | null = null;

/** Starts the app's reporter once, as early as possible in the main frame's boot; later calls return the same one. */
export function installWindowConsole(): WindowConsole {
  shared ??= createWindowConsole();
  shared.install();
  return shared;
}
