// What the URL check panel (urlcheck.ts) reads, decides and schedules, apart from the worker so
// tests run it plainly: its settings from the Dashboard's `config` (a file that may come from git:
// untrusted, every field checked), the backend's `url.check` answer and refusals, the health they
// mean, and when the next check runs (only while the panel is shown).

import { workspaceLink } from "@papote/plugin/view";

/** The interval's default, bounds and unit: minutes. */
export const DEFAULT_MINUTES = 5;
export const MIN_MINUTES = 1;
export const MAX_MINUTES = 1440;
/** The longest address kept, as the core counts it. */
export const MAX_URL = 2048;
/** After "another check runs now": try again this soon, quietly (a check takes 10 s at most). */
export const BUSY_RETRY_MS = 5000;

/** The panel's settings, as saved with `saveConfig` and read back from `context.config`. */
export interface UrlConfig {
  /** The address checked; empty: none set. */
  url: string;
  minutes: number;
}

const isObject = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null && !Array.isArray(v);

/** The interval from what the person typed or the file holds: a whole number of minutes, bounded; the default otherwise. */
export function minutesOf(value: unknown): number {
  if (typeof value !== "number" || !Number.isFinite(value)) return DEFAULT_MINUTES;
  return Math.min(MAX_MINUTES, Math.max(MIN_MINUTES, Math.round(value)));
}

/** The local hosts, which take `http://` when typed without a scheme. */
const LOCAL = ["localhost", "127.0.0.1", "[::1]"];

/**
 * What the person typed as the address to check: kept with an `http`/`https` scheme; without a
 * scheme, `http://` before a local host and `https://` before any other (as the Browser tab's
 * bar). `null` for anything else: another scheme, a space, too long, no host, a user or password
 * (the address is saved in the dashboard's file, which may go to git).
 */
export function addressOf(typed: string): string | null {
  const text = typed.trim();
  if (text === "" || text.length > MAX_URL || [...text].some((c) => c.trim() === "" || (c.codePointAt(0) ?? 0) < 0x20 || c === "\u007f")) return null;
  const scheme = /^([a-z][a-z0-9+.-]*):/i.exec(text)?.[1]?.toLowerCase();
  let url = text;
  if (scheme === undefined || !text.slice(scheme.length + 1).startsWith("//")) {
    // `localhost:5173` reads as scheme "localhost": a host and port, not a scheme.
    const host = text.split(/[/?#]/)[0] ?? "";
    const name = host.startsWith("[") ? host.slice(0, host.indexOf("]") + 1) : (host.split(":")[0] ?? "");
    url = `${LOCAL.includes(name.toLowerCase()) ? "http" : "https"}://${text}`;
  } else if (scheme !== "http" && scheme !== "https") {
    return null;
  }
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    return null;
  }
  if (parsed.hostname === "" || parsed.username !== "" || parsed.password !== "" || url.length > MAX_URL) return null;
  return url;
}

/** The saved settings: an address that is not a web one is none; an interval out of bounds is bounded. */
export function readConfig(config: unknown): UrlConfig {
  const c = isObject(config) ? config : {};
  const url = typeof c.url === "string" ? addressOf(c.url) ?? "" : "";
  return { url, minutes: minutesOf(c.minutes) };
}

/** What the page logged while it loaded, counted. */
export interface Problems {
  consoleErrors: number;
  exceptions: number;
  failedRequests: number;
  blockedRequests: number;
}

/** `url.check`'s answer: the core's `BrowserChecked`, its picture kept by the backend. */
export interface Checked {
  url: string;
  status: number | null;
  elapsedMs: number;
  title: string;
  problems: Problems;
  thumbnail: { width: number; height: number; rev: number } | null;
}

const count = (v: unknown): number | null => (typeof v === "number" && Number.isInteger(v) && v >= 0 ? v : null);

/** The answer, checked; `null` when it is not one. */
export function asChecked(v: unknown): Checked | null {
  if (!isObject(v) || typeof v.url !== "string" || typeof v.title !== "string" || !isObject(v.problems)) return null;
  const status = v.status === null ? null : count(v.status);
  const elapsedMs = count(v.elapsedMs);
  if ((status === null && v.status !== null) || elapsedMs === null) return null;
  const p = v.problems;
  const [consoleErrors, exceptions, failedRequests, blockedRequests] = [p.consoleErrors, p.exceptions, p.failedRequests, p.blockedRequests].map(count);
  if (consoleErrors == null || exceptions == null || failedRequests == null || blockedRequests == null) return null;
  const t = isObject(v.thumbnail) ? v.thumbnail : null;
  const [width, height, rev] = t ? [t.width, t.height, t.rev].map(count) : [null, null, null];
  const thumbnail = width != null && height != null && rev != null && width > 0 && height > 0 ? { width, height, rev } : null;
  return { url: v.url, status, elapsedMs, title: v.title, problems: { consoleErrors, exceptions, failedRequests, blockedRequests }, thumbnail };
}

/**
 * Whether the check ended on the page it was set to: the same address once both are written as
 * the browser writes them (`http://localhost:60311` is `http://localhost:60311/`, a host's case and
 * a default port do not count). Another path, host, scheme, port or query is a page that leads elsewhere.
 */
export function samePage(set: string, ended: string): boolean {
  try {
    return new URL(set).href === new URL(ended).href;
  } catch {
    return set === ended;
  }
}

/** Up: answered below 400. Down: 400 or more. Unknown: loaded with no HTTP status (a cache, a file). */
export type Health = "up" | "down" | "unknown";

export function healthOf(c: Checked): Health {
  if (c.status === null) return "unknown";
  return c.status < 400 ? "up" : "down";
}

/** The problems counted, all kinds together. */
export function problemTotal(p: Problems): number {
  return p.consoleErrors + p.exceptions + p.failedRequests + p.blockedRequests;
}

/** Why a check failed: `host` not allowed, `busy` (another check runs), `timeout`, `failed`; `unreadable`: the answer was not one (the panel's own). */
export type FailureKind = "host" | "busy" | "timeout" | "failed" | "unreadable";
export interface Failure {
  kind: FailureKind;
  message: string;
}

/** The kinds the backend names in a refusal's `data`. */
const KINDS: readonly FailureKind[] = ["host", "busy", "timeout", "failed"];

/** The core method's name the core's refusals start with ("browser.check: "), never shown. */
const METHOD_PREFIX = /^browser\.[a-z_]+:\s*/;

/**
 * A failed `url.check` call: the kind and words the backend put in the error's `data`, else the
 * error's own words; without the core method's name they start with, an internal name the panel
 * never shows (the backend's error keeps it, for agents).
 */
export function failureOf(e: unknown): Failure {
  const data = isObject(e) && isObject(e.data) ? e.data : {};
  const kind = KINDS.find((k) => k === data.kind) ?? "failed";
  let message = "";
  if (typeof data.message === "string") message = data.message;
  else if (e instanceof Error) message = e.message;
  else if (typeof e === "string") message = e;
  return { kind, message: message.replace(METHOD_PREFIX, "") };
}

/** The Browser tab's address that puts `url` in its bar, as a `browser:` link does. */
export function openHref(url: string): string {
  return workspaceLink(["browser"], { open: url });
}

/** The timers a schedule uses; tests pass fakes. */
export interface Clock {
  set(fn: () => void, ms: number): unknown;
  clear(handle: unknown): void;
  now(): number;
}

export const realClock: Clock = {
  set: (fn, ms) => setTimeout(fn, ms),
  clear: (handle) => { clearTimeout(handle as ReturnType<typeof setTimeout>); },
  now: () => Date.now(),
};

/** How a check ended for the schedule: `busy` is tried again soon, the rest wait the interval. */
export type Outcome = "done" | "busy";

/**
 * When checks run: at once when started (or when the address changes), then every `everyMs` from
 * the end of the last; only while shown (a panel shown again checks when the last check is older
 * than the interval, else waits the rest of it); never two at once. "Another check runs now" is
 * tried again after {@link BUSY_RETRY_MS}, quietly.
 */
export class Schedule {
  private started = false;
  private shown = true;
  private running = false;
  private last: number | null = null;
  private timer: unknown = null;
  /** The address changed while a check ran: check again as soon as it ends. */
  private stale = false;

  private readonly check: () => Promise<Outcome>;
  private readonly everyMs: () => number;
  private readonly clock: Clock;

  constructor(check: () => Promise<Outcome>, everyMs: () => number, clock: Clock = realClock) {
    this.check = check;
    this.everyMs = everyMs;
    this.clock = clock;
  }

  /** Whether a check runs now. */
  get busy(): boolean {
    return this.running;
  }

  start(): void {
    this.started = true;
    this.plan();
  }

  stop(): void {
    this.started = false;
    this.unplan();
  }

  setVisible(visible: boolean): void {
    this.shown = visible;
    if (visible) this.plan();
    else this.unplan();
  }

  /** Check now (the person's Check now, a new address): at once unless one runs. */
  now(): Promise<void> {
    if (!this.started || this.running) return Promise.resolve();
    return this.run();
  }

  /**
   * The address or the interval changed: a new address is checked at once (once the check running,
   * of the old one, ends), a new interval counts from the last check.
   */
  reset(addressChanged: boolean): void {
    if (addressChanged) {
      this.last = null;
      this.stale = this.running;
    }
    this.plan();
  }

  private unplan(): void {
    if (this.timer !== null) this.clock.clear(this.timer);
    this.timer = null;
  }

  private plan(delay?: number): void {
    this.unplan();
    if (!this.started || !this.shown || this.running) return;
    const due = delay ?? (this.last === null ? 0 : Math.max(0, this.last + this.everyMs() - this.clock.now()));
    this.timer = this.clock.set(() => {
      this.timer = null;
      void this.run();
    }, due);
  }

  private async run(): Promise<void> {
    this.unplan();
    this.running = true;
    let outcome: Outcome = "done";
    try {
      outcome = await this.check();
    } catch {
      // The panel says why itself; the schedule goes on.
      outcome = "done";
    } finally {
      this.running = false;
    }
    if (this.stale) {
      this.stale = false;
      this.plan(0);
      return;
    }
    if (outcome === "busy") {
      this.plan(BUSY_RETRY_MS);
      return;
    }
    this.last = this.clock.now();
    this.plan();
  }
}
