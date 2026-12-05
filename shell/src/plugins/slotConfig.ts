// The `config` write-back of a hosted view (wiki: Dashboard plugin, decision 6): the shell relays a
// panel's settings to the view hosting it, as the `ui-slot`'s `config` event, and waits for the
// host's `config-result` command. One relay per hosted slot; pure of the DOM, so it is tested with
// a fake clock.

import { ConfigRefusal } from "./runtime";

/** How long a host has to answer before the panel is told `timeout`. */
export const CONFIG_TIMEOUT_MS = 15_000;
/** Requests of one slot waiting at once; more are refused (a panel writing in a loop). */
export const MAX_WAITING_CONFIGS = 8;

/** What the panel is told, by code. */
export const CONFIG_TEXT = {
  noHost: "The view hosting this one keeps no settings.",
  timeout: `The view hosting this one did not answer in ${CONFIG_TIMEOUT_MS / 1000} s.`,
  busy: "Too many settings writes are waiting for an answer.",
  gone: "The view hosting this one went away.",
  /** The host refused without saying why. */
  refused: "The settings were not saved.",
} as const;

/** The longest reason from the host that is passed on. */
export const MAX_REASON = 300;

export interface ConfigRelayOptions {
  /** Whether the host listens to the slot's `config` event now. */
  listens: () => boolean;
  /** Sends the host the `config` event. */
  send: (payload: { request: string; config: Record<string, unknown> }) => void;
  setTimer?: (fn: () => void, ms: number) => unknown;
  clearTimer?: (handle: unknown) => void;
}

interface Waiting {
  resolve: () => void;
  reject: (error: ConfigRefusal) => void;
  timer: unknown;
}

export class ConfigRelay {
  private readonly waiting = new Map<string, Waiting>();
  private count = 0;
  private readonly setTimer: (fn: () => void, ms: number) => unknown;
  private readonly clearTimer: (handle: unknown) => void;

  constructor(private readonly opts: ConfigRelayOptions) {
    this.setTimer = opts.setTimer ?? ((fn, ms) => setTimeout(fn, ms));
    this.clearTimer = opts.clearTimer ?? ((h) => { clearTimeout(h as ReturnType<typeof setTimeout>); });
  }

  /** The panel asked to save `config`: resolves when the host answers without an error. */
  request(config: Record<string, unknown>): Promise<void> {
    if (!this.opts.listens()) return Promise.reject(new ConfigRefusal("no-host", CONFIG_TEXT.noHost));
    if (this.waiting.size >= MAX_WAITING_CONFIGS) return Promise.reject(new ConfigRefusal("refused", CONFIG_TEXT.busy));
    this.count += 1;
    const request = `c${this.count}`;
    return new Promise<void>((resolve, reject) => {
      const timer = this.setTimer(() => {
        if (!this.waiting.delete(request)) return;
        reject(new ConfigRefusal("timeout", CONFIG_TEXT.timeout));
      }, CONFIG_TIMEOUT_MS);
      this.waiting.set(request, { resolve, reject, timer });
      this.opts.send({ request, config });
    });
  }

  /**
   * The host's `config-result` command: `{ request, error? }`. Answers true when the arguments
   * have that shape (an unknown or already answered request is then ignored), false otherwise.
   */
  answer(args: Record<string, unknown>): boolean {
    const { request, error } = args;
    if (typeof request !== "string" || (error !== undefined && typeof error !== "string")) return false;
    const w = this.waiting.get(request);
    if (!w) return true;
    this.waiting.delete(request);
    this.clearTimer(w.timer);
    if (error === undefined) w.resolve();
    else w.reject(new ConfigRefusal("refused", error.trim().slice(0, MAX_REASON) || CONFIG_TEXT.refused));
    return true;
  }

  /** The slot goes: every request still waiting fails. */
  dispose(): void {
    const all = [...this.waiting.values()];
    this.waiting.clear();
    for (const w of all) {
      this.clearTimer(w.timer);
      w.reject(new ConfigRefusal("no-host", CONFIG_TEXT.gone));
    }
  }
}
