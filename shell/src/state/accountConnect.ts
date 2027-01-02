// A provider's browser sign-in, Connect or Reconnect (design: Connected accounts › 4.2; mockup
// accounts/Waiting for browser sign-in), shared by every place that offers it.
//
// `accounts.connect` answers the sign-in address at once; the shell opens it in the system
// browser (https only, `openInSystemBrowser`: never the Browser tab) and keeps the address for "Open the page again". The
// server says a sign-in waits (`ProviderView.connecting`) and how it ended (`lastConnect`); the
// shell keeps only what it alone knows: that it is asking, the address, and a failure to start.
// The wait ends when the topic shows the provider no longer connecting after it had been, or a
// `lastConnect` other than the one there when it started (an answer and the topic's change may
// arrive in either order). One sign-in per provider: Cancel takes the provider.

import type { ConnectEnd } from "@bindings/ConnectEnd";
import type { ProviderView } from "@bindings/ProviderView";
import { createStore, produce } from "solid-js/store";
import type { OpenResult } from "./external";

/** One provider's sign-in, as this shell started it. */
export interface ConnectEntry {
  /** `starting` while `accounts.connect` is asked; `waiting` once the browser was opened. */
  phase: "idle" | "starting" | "waiting";
  /** The sign-in address, for Open the page again; null until it came. */
  address: string | null;
  /** The account a Reconnect is for; null for a new one. */
  account: string | null;
  /** The provider's `lastConnect` when it started, as text: another one ends the wait. */
  from: string;
  /** Whether the topic showed the provider connecting since it started. */
  seen: boolean;
  /** Why the last attempt could not start or open, in words; null when none. */
  error: string | null;
  /** Cancelled by the person: how it ended goes unsaid until the next start. */
  quiet: boolean;
}

export interface ConnectDeps {
  connect: (provider: string, account: string | null) => Promise<{ address: string }>;
  cancel: (provider: string) => Promise<void>;
  open: (url: string) => Promise<OpenResult>;
  /** A failed `accounts.connect` in words; the caller also opens the unlock prompt for a locked store. */
  failed: (error: unknown, provider: ProviderView) => string;
  words: { refused: string; openFailed: string };
}

const IDLE: ConnectEntry = { phase: "idle", address: null, account: null, from: "", seen: false, error: null, quiet: false };

/** A `lastConnect` as text, to tell one from the next. */
export function endKey(end: ConnectEnd | null): string {
  return end === null ? "" : JSON.stringify(end);
}

export function createConnectFlow(deps: ConnectDeps) {
  const [state, setState] = createStore<Record<string, ConnectEntry>>({});

  const entry = (provider: string): ConnectEntry => state[provider] ?? IDLE;
  /** Whether this shell asks or waits for a sign-in of `provider`. */
  const running = (provider: string): boolean => entry(provider).phase !== "idle";
  /** Whether any does: the topic is watched only then. */
  const anyRunning = (): boolean => Object.values(state).some((e) => e.phase !== "idle");
  /** Whether the page shows the wait: this shell's own sign-in, or one the server says runs (another window's). */
  const waiting = (provider: ProviderView): boolean => running(provider.id) || provider.connecting;

  function end(provider: string, error: string | null, quiet = false): void {
    setState(provider, { ...IDLE, error, quiet });
  }

  async function open(provider: string, address: string): Promise<boolean> {
    const opened = await deps.open(address);
    if (opened !== "refused" && opened !== "failed") return true;
    end(provider, opened === "refused" ? deps.words.refused : deps.words.openFailed);
    await deps.cancel(provider).catch(() => undefined);
    return false;
  }

  /** Starts a sign-in at `view` (a Reconnect of `account`); a second one replaces the first on the server. */
  async function start(view: ProviderView, account: string | null = null): Promise<void> {
    const provider = view.id;
    if (entry(provider).phase === "starting") return;
    // A copy: the view is a live proxy of the topic, and this is where the wait starts from.
    setState(provider, { ...IDLE, phase: "starting", account, from: endKey(view.lastConnect) });
    let address: string;
    try {
      address = (await deps.connect(provider, account)).address;
    } catch (error) {
      end(provider, deps.failed(error, view));
      return;
    }
    // Cancelled while the server answered: nothing opens.
    if (entry(provider).phase !== "starting") return;
    setState(provider, "address", address);
    if (!(await open(provider, address))) return;
    if (entry(provider).phase === "starting") setState(provider, "phase", "waiting");
  }

  /** Open the page again: the address this shell was given. */
  async function reopen(provider: string): Promise<void> {
    const address = entry(provider).address;
    if (address === null) return;
    setState(provider, "error", null);
    await open(provider, address);
  }

  /** Cancel: the server ends the wait, whichever window started it; none waiting is no error. */
  async function cancel(provider: string): Promise<void> {
    end(provider, null, true);
    await deps.cancel(provider).catch(() => undefined);
  }

  /** The topic's providers: a wait whose provider stopped connecting, or ended another way, or is gone, ends. */
  function observe(providers: readonly ProviderView[]): void {
    setState(produce((s) => {
      for (const [id, e] of Object.entries(s)) {
        if (e.phase === "idle") continue;
        const view = providers.find((p) => p.id === id);
        if (view === undefined) {
          s[id] = { ...IDLE };
        } else if (view.connecting) {
          e.seen = true;
        } else if (e.phase === "waiting" && (e.seen || endKey(view.lastConnect) !== e.from)) {
          s[id] = { ...IDLE };
        }
      }
    }));
  }

  /** Forgets the last error of `provider` (the person moved on). */
  function clearError(provider: string): void {
    if (state[provider]?.error) setState(provider, "error", null);
  }

  return { state, entry, running, anyRunning, waiting, start, reopen, cancel, observe, clearError };
}

export type ConnectFlow = ReturnType<typeof createConnectFlow>;
