// The update tests' fakes, shared by the updateClient and updates tests: statuses numbered as the app numbers them, and a bridge whose every
// command waits until the test answers it.

import type { UpdateSettings } from "@bindings/UpdateSettings";
import type { UpdateState } from "@bindings/UpdateState";
import type { UpdateStatus } from "@bindings/UpdateStatus";
import { UpdatesController, type UpdateBridge } from "../src/state/updateClient";

export const SETTINGS: UpdateSettings = { channel: "stable", check: "start-and-daily", install: "ask" };

/** A status numbered `seq`, as the app numbers them (1 unless the test orders several). */
export function status(state: UpdateState, seq = 1): UpdateStatus {
  return { seq, version: "0.2.0", channel: "stable", lastChecked: null, state };
}

export const ready = (seq = 1) => status({ kind: "ready", version: "0.3.0", notes: null }, seq);
export const available = (seq = 1) => status({ kind: "available", version: "0.3.0", notes: null, date: null }, seq);
export const downloading = (done: number, seq = 1) => status({ kind: "downloading", version: "0.3.0", done, total: 100 }, seq);
export const READY = ready();

/** The pure part's clock: a fixed "now" the relative times are counted from. */
export const NOW = Date.UTC(2026, 10, 12, 12, 0, 0);

/** A status whose last check ended at `lastChecked` (ms since the epoch), or never. */
export function checkedStatus(state: UpdateState, lastChecked: number | null = null): UpdateStatus {
  return { ...status(state), lastChecked };
}
export const AVAILABLE = available();

interface Deferred {
  resolve: (value: unknown) => void;
  reject: (reason: unknown) => void;
}

/**
 * A bridge whose every command waits until the test answers it, so the order of answers and
 * events is the test's. `listeners` counts the handlers still attached.
 */
export function manualBridge() {
  const calls: { command: string; args?: Record<string, unknown>; answer: Deferred }[] = [];
  const handlers = new Set<(payload: unknown) => void>();
  let listens = 0;
  const bridge: UpdateBridge = {
    invoke: <T,>(command: string, args?: Record<string, unknown>) =>
      new Promise<T>((resolve, reject) => {
        calls.push({ command, args, answer: { resolve: (v) => { resolve(v as T); }, reject } });
      }),
    listen: (_event, handler) => {
      listens += 1;
      handlers.add(handler);
      return Promise.resolve(() => { handlers.delete(handler); });
    },
  };
  const of = (command: string) => calls.filter((c) => c.command === command);
  return {
    bridge,
    calls,
    of,
    listens: () => listens,
    listeners: () => handlers.size,
    // Cloned: the store merges into what it is given, and the constants are shared by the tests.
    emit: (payload: unknown) => { for (const h of handlers) h(structuredClone(payload)); },
    /** Answers the oldest unanswered call of `command`. */
    answer(command: string, value: unknown) {
      const call = of(command).shift();
      if (!call) throw new Error(`no ${command} call`);
      calls.splice(calls.indexOf(call), 1);
      call.answer.resolve(structuredClone(value));
    },
    refuse(command: string, reason: unknown) {
      const call = of(command).shift();
      if (!call) throw new Error(`no ${command} call`);
      calls.splice(calls.indexOf(call), 1);
      call.answer.reject(reason);
    },
  };
}

export const settle = () => new Promise<void>((r) => setTimeout(r, 0));

/** A controller over a manual bridge, not started yet. */
export function unstarted() {
  const fake = manualBridge();
  return { c: new UpdatesController(() => Promise.resolve(fake.bridge)), fake };
}

/** A controller started against a manual bridge, its first status and settings answered. */
export async function startedWith(first: UpdateStatus) {
  const { c, fake } = unstarted();
  const done = c.start();
  await settle();
  fake.answer("update_status", first);
  fake.answer("update_settings_get", SETTINGS);
  await done;
  return { c, fake };
}
