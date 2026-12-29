// The boot screen's state: the newest status from the transport, when its step began, a clock
// that ticks while the start is under way (for "taking longer than usual" and the waiting line's
// live seconds), and Try again and Open logs. It calls `onReady` once, when the start is over or
// when nothing reports one; the caller then hands over to the shell. Call it inside a root: its
// timers and the transport's watch stop on cleanup.

import type { BootStatus } from "@bindings/BootStatus";
import { createMemo, createSignal, onCleanup } from "solid-js";
import type { BootTransport } from "../api/boot";
import { isSlow, keepNewest, stepStart } from "./boot";

/** How often the clock ticks while starting. */
export const TICK_MS = 1000;

export interface BootClocks {
  /** Monotonic milliseconds (`performance.now()`). */
  now(): number;
  /** Wall-clock epoch milliseconds (`Date.now()`), for the waiting line's timestamp. */
  wall(): number;
}

const realClocks: BootClocks = { now: () => performance.now(), wall: () => Date.now() };

/** A rejection as one sentence for the screen, from a Tauri `Err(String)` or an `Error`. */
export function errorSentence(error: unknown, fallback: string): string {
  let raw = "";
  if (error instanceof Error) raw = error.message;
  else if (typeof error === "string") raw = error;
  // eslint-disable-next-line no-control-regex
  const text = raw.replace(/[\s\u0000-\u0008\u000e-\u001f\u007f]+/g, " ").trim().slice(0, 300);
  if (text === "") return fallback;
  return /[.!?…]$/.test(text) ? text : `${text}.`;
}

export function createBoot(transport: BootTransport, onReady: () => void, clocks: BootClocks = realClocks) {
  const [status, setStatus] = createSignal<BootStatus | null>(null);
  const [start, setStart] = createSignal(clocks.now());
  /** The waiting line's start, on both clocks. */
  const [waitingSince, setWaitingSince] = createSignal<{ now: number; wall: number } | null>(null);
  const [now, setNow] = createSignal(clocks.now());
  const [retrying, setRetrying] = createSignal(false);
  const [actionError, setActionError] = createSignal<string | null>(null);
  let handedOver = false;
  const tick = setInterval(() => { setNow(clocks.now()); }, TICK_MS);

  const handOver = () => {
    if (handedOver) return;
    handedOver = true;
    clearInterval(tick);
    onReady();
  };

  const take = (next: BootStatus) => {
    const prev = status();
    const kept = keepNewest(prev, next);
    if (kept === prev) return;
    const t = clocks.now();
    setStart(stepStart(prev ? { status: prev, start: start() } : null, kept, t));
    setWaitingSince(kept.waiting ? { now: t - kept.waiting.elapsedMs, wall: clocks.wall() - kept.waiting.elapsedMs } : null);
    setNow(t);
    setStatus(kept);
    if (kept.phase.kind !== "failed") setActionError(null);
    if (kept.phase.kind === "ready") handOver();
  };

  let stopWatch: (() => void) | null = null;
  let disposed = false;
  // The transport calls back outside any tracking scope; `take` only reads to compare and write.
  // eslint-disable-next-line solid/reactivity
  transport.watch(take, handOver).then(
    (stop) => { if (disposed) stop(); else stopWatch = stop; },
    (error: unknown) => {
      // The app could not say how its start goes: the shell takes over, and its banner explains.
      console.warn("papote boot: no start-up status", error);
      handOver();
    },
  );

  onCleanup(() => {
    disposed = true;
    clearInterval(tick);
    stopWatch?.();
  });

  const slow = createMemo(() => isSlow(status(), start(), now()));
  const waitingElapsed = () => {
    const since = waitingSince();
    return since ? now() - since.now : 0;
  };

  return {
    status,
    slow,
    /** When the current wait began (epoch ms) and how long it has lasted, live; null without one. */
    waiting: () => {
      const s = status();
      const since = waitingSince();
      return s?.waiting && since ? { text: s.waiting.text, sinceMs: since.wall, elapsedMs: waitingElapsed() } : null;
    },
    retrying,
    actionError,
    async retry() {
      if (retrying()) return;
      setRetrying(true);
      setActionError(null);
      try {
        take(await transport.retry());
      } catch (error) {
        setActionError(errorSentence(error, "Papote could not start again."));
      } finally {
        setRetrying(false);
      }
    },
    async openLogs() {
      setActionError(null);
      try {
        await transport.openLogs();
      } catch (error) {
        setActionError(errorSentence(error, "The log file could not be opened."));
      }
    },
  };
}

export type Boot = ReturnType<typeof createBoot>;
