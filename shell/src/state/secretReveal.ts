// The `secret` card's 30-second rules (wiki: Secrets, Core tools and cards › secret): Show hides
// the value after 30 s at most; Copy clears the clipboard after 30 s if it still holds the value.
// To know "still holds it" without keeping the value, the guard keeps only its SHA-256 digest and
// compares the clipboard's digest with it. The clipboard guard outlives the card (leaving the
// conversation does not cancel the clear). Pure: the clock, the clipboard and the digest are
// given, so the rules are tested without a page.

import { createSignal } from "solid-js";

/** Show lasts this long at most; Copy's clipboard is cleared after this long. */
export const REVEAL_MS = 30_000;

export interface Timers {
  set: (fn: () => void, ms: number) => unknown;
  clear: (handle: unknown) => void;
  now: () => number;
}

export const browserTimers: Timers = {
  set: (fn, ms) => setTimeout(fn, ms),
  clear: (handle) => { clearTimeout(handle as ReturnType<typeof setTimeout>); },
  now: () => Date.now(),
};

/** Whole seconds left of `ms` since `since`, at `now`; never below 0. */
export function secondsLeft(since: number, now: number, ms: number = REVEAL_MS): number {
  return Math.max(0, Math.ceil((since + ms - now) / 1000));
}

/**
 * A countdown of `ms`: `start` (again) restarts it, `stop` ends it early; `onEnd` runs once when
 * it runs out or is stopped. `left` is the seconds left, 0 when not running.
 */
export function createCountdown(onEnd: () => void, timers: Timers = browserTimers, ms: number = REVEAL_MS) {
  const [left, setLeft] = createSignal(0);
  let since = 0;
  let tick: unknown = null;
  let end: unknown = null;
  const clear = () => {
    if (tick !== null) timers.clear(tick);
    if (end !== null) timers.clear(end);
    tick = null;
    end = null;
  };
  const step = () => {
    setLeft(secondsLeft(since, timers.now(), ms));
    tick = timers.set(step, 1000);
  };
  const stop = () => {
    const running = end !== null;
    clear();
    setLeft(0);
    if (running) onEnd();
  };
  const start = () => {
    clear();
    since = timers.now();
    setLeft(secondsLeft(since, since, ms));
    tick = timers.set(step, 1000);
    end = timers.set(stop, ms);
  };
  return { left, start, stop, running: () => end !== null };
}

export interface ClipboardLike {
  write: (text: string) => Promise<void>;
  read: () => Promise<string>;
}

/** What became of a copied value once its time ran out. */
export type CopyEnd = "cleared" | "kept" | "failed";

export interface ClipboardGuard {
  /** Puts `value` on the clipboard for `card`, and clears it after 30 s if unchanged. */
  copy: (card: string, value: string) => Promise<void>;
  /** Seconds left before `card`'s clear; 0 when none is pending. */
  left: (card: string) => number;
  /** How `card`'s last copy ended, once it did; null while pending or never copied. */
  ended: (card: string) => CopyEnd | null;
}

export function createClipboardGuard(
  clipboard: ClipboardLike,
  digest: (text: string) => Promise<string>,
  timers: Timers = browserTimers,
  ms: number = REVEAL_MS,
): ClipboardGuard {
  const [state, setState] = createSignal<ReadonlyMap<string, { left: number; ended: CopyEnd | null }>>(new Map());
  const pending = new Map<string, { digest: string; since: number; tick: unknown; end: unknown }>();
  const put = (card: string, left: number, ended: CopyEnd | null) => {
    setState((m) => new Map(m).set(card, { left, ended }));
  };
  const finish = async (card: string) => {
    const p = pending.get(card);
    if (!p) return;
    timers.clear(p.tick);
    pending.delete(card);
    let ended: CopyEnd = "cleared";
    try {
      // Cleared only if it still holds the value; one that cannot be read is cleared too.
      const now = await clipboard.read();
      if ((await digest(now)) !== p.digest) ended = "kept";
    } catch {
      ended = "cleared";
    }
    if (ended === "cleared") {
      // The write needs the page focused: when it fails the value may still be there, so say so.
      try {
        await clipboard.write("");
      } catch {
        ended = "failed";
      }
    }
    put(card, 0, ended);
  };
  const copy = async (card: string, value: string) => {
    const old = pending.get(card);
    if (old) {
      timers.clear(old.tick);
      timers.clear(old.end);
      pending.delete(card);
    }
    const kept = await digest(value);
    await clipboard.write(value);
    const since = timers.now();
    const step = () => {
      const p = pending.get(card);
      if (!p) return;
      put(card, secondsLeft(since, timers.now(), ms), null);
      p.tick = timers.set(step, 1000);
    };
    const entry = { digest: kept, since, tick: null as unknown, end: null as unknown };
    pending.set(card, entry);
    put(card, secondsLeft(since, since, ms), null);
    entry.tick = timers.set(step, 1000);
    entry.end = timers.set(() => void finish(card), ms);
  };
  return {
    copy,
    left: (card) => state().get(card)?.left ?? 0,
    ended: (card) => state().get(card)?.ended ?? null,
  };
}

/** SHA-256 of a text, hex: what the guard keeps instead of a value. */
export async function sha256(text: string): Promise<string> {
  const bytes = new Uint8Array(await crypto.subtle.digest("SHA-256", new TextEncoder().encode(text)));
  return Array.from(bytes, (b) => b.toString(16).padStart(2, "0")).join("");
}
