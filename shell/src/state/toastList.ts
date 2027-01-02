// The toasts the shell shows, as a store: the bell's entries (row 190: a `notify`, a conversation
// that needs the person, a finished turn, a plugin's notice; state/notifications.ts decides which)
// and a plugin view's own `toast`s (wiki: Remote rendering, "Messages that are new"; decision 31
// of Files plugin). A bell toast stays until closed or for its time (a finished turn's 6 s), which
// stops while the pointer or focus is on it and while Papote is not in front; a view's toast goes
// after its time, which stops while the pointer or focus is on it. Past `limit` the oldest goes.
// Pure (no connection, timers given), so the rules are tested without a page; state/toasts.ts
// wires it.

import type { NotificationParams } from "@bindings/NotificationParams";
import type { Tone } from "@papote/plugin";
import { createStore, produce } from "solid-js/store";

/** A view's toast as the shell shows it. */
export interface ViewToast {
  text: string;
  tone: Tone;
  /** The action's label (**Undo**); null: none. */
  action: string | null;
  /** The `https:` address the action opens, shown by its host and on hover; absent: it opens none. */
  href?: string;
  /** The plugin's name, said to a screen reader and on hover. */
  from: string;
  /** What caused the failure it tells (a danger toast's only): with it the toast offers Investigate. */
  cause?: string;
}

/** A bell entry's toast. */
export interface BellToast {
  entry: NotificationParams;
  /** Its time in ms, for the draining bar; null: it stays until closed. */
  ms: number | null;
  /** Its time is stopped (pointer, focus, Papote not in front): the bar stops too. */
  paused: boolean;
}

/** The shell's own news (the dev loop's failed rebuild): a title, a detail, one action; it stays until closed. */
export interface AppToast {
  title: string;
  /** A line under the title, shown as code; null: none. */
  detail: string | null;
  tone: Tone;
  /** The action's label; null: none. */
  action: string | null;
}

export type Toast =
  /** `id`: unique for the shell's life, the key a close button names. */
  | { id: number; kind: "bell"; bell: BellToast }
  | { id: number; kind: "view"; view: ViewToast }
  | { id: number; kind: "app"; app: AppToast };

/** What a view asks for, before the defaults. */
export interface ViewToastRequest {
  text: string;
  tone?: Tone;
  /** `open`: the address the action opens (the caller opens it in `run`; kept to show it). */
  action?: { label: string; open?: string };
  timeoutMs?: number;
  /** A failure's cause (the caught error's message); kept for a danger toast only. */
  cause?: string;
}

/** At most this many toasts at once. */
export const TOAST_LIMIT = 3;
/** A view's toast stays this long, or `TOAST_ACTION_MS` with a button (an action, Investigate); longer when its text takes longer to read. */
export const TOAST_MS = 6_000;
export const TOAST_ACTION_MS = 10_000;
/** The time to read one character, for a text longer than its toast's usual time allows. */
export const TOAST_CHAR_MS = 50;
/** A view's own `timeoutMs` is kept between these. */
export const TOAST_MIN_MS = 2_000;
export const TOAST_MAX_MS = 30_000;

export interface ToastTimers {
  set: (fn: () => void, ms: number) => unknown;
  clear: (handle: unknown) => void;
  now: () => number;
}

const browserTimers: ToastTimers = {
  set: (fn, ms) => setTimeout(fn, ms),
  clear: (handle) => { clearTimeout(handle as ReturnType<typeof setTimeout>); },
  now: () => Date.now(),
};

/** Why a toast's time stops: the pointer or focus on it, or Papote not in front (bell toasts). */
type HoldReason = "pointer" | "away";

/** What the list keeps of a timed toast beside the store: its owner, scope, key, action and timer. */
interface Live {
  owner: object;
  /** What its key is told apart in: the owner itself, or the text several owners share (`ToastOptions.scope`). */
  scope: object | string;
  key: string | null;
  run: (() => void) | null;
  left: number;
  since: number;
  timer: unknown;
  /** Its time does not stop under the pointer or focus: the action's own window closes regardless. */
  fixed: boolean;
  holds: Set<HoldReason>;
}

/** The owner of the bell's toasts; their key is the entry's id. */
const BELL_OWNER = {};

/** The shell's own options for a view toast, beyond what a view may ask. */
export interface ToastOptions {
  /**
   * The action expires with the toast at a time set elsewhere (Undo of a delete, `undoMs`), so
   * holding it would offer an action that fails: its time goes on.
   */
  fixed?: boolean;
  /**
   * What the toast's key is told apart in, shared by several owners (the views of one plugin in
   * one workspace): a toast still shown with this scope and the same key is replaced whichever
   * of them raised it. Absent: the owner alone.
   */
  scope?: string;
}

export function createToastList(limit: number = TOAST_LIMIT, timers: ToastTimers = browserTimers) {
  const [list, setList] = createStore<Toast[]>([]);
  const live = new Map<number, Live>();
  let next = 1;
  let away = false;

  const forget = (id: number) => {
    const l = live.get(id);
    if (l) timers.clear(l.timer);
    live.delete(id);
  };
  const add = (toast: Toast) => {
    setList(
      produce((l) => {
        l.push(toast);
        for (const gone of l.splice(0, Math.max(0, l.length - limit))) forget(gone.id);
      }),
    );
  };
  const dismiss = (id: number): void => {
    forget(id);
    setList((l) => l.filter((t) => t.id !== id));
  };
  const arm = (id: number, l: Live) => {
    l.since = timers.now();
    l.timer = timers.set(() => { dismiss(id); }, l.left);
  };
  const showPaused = (id: number, paused: boolean) => {
    setList(
      produce((l) => {
        const t = l.find((x) => x.id === id);
        if (t?.kind === "bell") t.bell.paused = paused;
      }),
    );
  };
  /** Adds or removes a reason to stop a toast's time; it runs again once none is left. */
  const setHold = (id: number, reason: HoldReason, held: boolean): void => {
    const l = live.get(id);
    if (!l || (l.fixed && reason === "pointer")) return;
    if (held) l.holds.add(reason);
    else l.holds.delete(reason);
    if (l.holds.size > 0 && l.timer !== null) {
      timers.clear(l.timer);
      l.timer = null;
      l.left = Math.max(0, l.left - (timers.now() - l.since));
    } else if (l.holds.size === 0 && l.timer === null) {
      arm(id, l);
    }
    if (l.owner === BELL_OWNER) showPaused(id, l.holds.size > 0);
  };

  /**
   * A bell entry's toast; one already shown for the entry is left as it is. `ms` null: it stays
   * until closed; else its time runs only while Papote is in front.
   */
  const pushBell = (entry: NotificationParams, ms: number | null): number => {
    const shown = list.find((t) => t.kind === "bell" && t.bell.entry.id === entry.id);
    if (shown) return shown.id;
    const id = next++;
    add({ id, kind: "bell", bell: { entry, ms, paused: ms !== null && away } });
    if (ms !== null && list.some((t) => t.id === id)) {
      const l: Live = { owner: BELL_OWNER, scope: BELL_OWNER, key: entry.id, run: null, left: ms, since: 0, timer: null, fixed: false, holds: new Set() };
      live.set(id, l);
      if (away) l.holds.add("away");
      else arm(id, l);
    }
    return id;
  };

  /** The toast of a bell entry goes (its card was answered, it was opened). */
  const dismissEntry = (entryId: string): void => {
    for (const t of list) if (t.kind === "bell" && t.bell.entry.id === entryId) dismiss(t.id);
  };

  /** Papote went behind other windows (`true`) or came back: bell toasts' time stops, then goes on. */
  const setAway = (next: boolean): void => {
    if (away === next) return;
    away = next;
    for (const [id, l] of live) if (l.owner === BELL_OWNER) setHold(id, "away", next);
  };

  /**
   * A view's toast. `owner` is the view; `key` its own id: a toast still shown with the same key
   * is replaced when the same owner raised it, or with `options.scope` any owner of that scope
   * (another view of the plugin telling the same failure). The toast is then its last raiser's:
   * `run`, the action's, called once when pressed, is that owner's, and the toast goes with it
   * (`endOwner`), not with the owner it replaced. A null key never replaces.
   */
  const pushView = (
    owner: object,
    key: string | null,
    from: string,
    request: ViewToastRequest,
    run: (() => void) | null,
    options: ToastOptions = {},
  ): number => {
    const scope = options.scope ?? owner;
    if (key !== null) {
      for (const [old, l] of live) if (l.scope === scope && l.key === key) dismiss(old);
    }
    const action = request.action && run ? request.action.label : null;
    const cause = request.tone === "danger" ? request.cause : undefined;
    const usual = action !== null || cause !== undefined ? TOAST_ACTION_MS : TOAST_MS;
    const wanted = request.timeoutMs ?? Math.max(usual, request.text.length * TOAST_CHAR_MS);
    const left = Math.min(TOAST_MAX_MS, Math.max(TOAST_MIN_MS, Number.isFinite(wanted) ? wanted : TOAST_MS));
    const id = next++;
    const l: Live = { owner, scope, key, run: action ? run : null, left, since: 0, timer: null, fixed: options.fixed === true, holds: new Set() };
    live.set(id, l);
    const href = action !== null ? request.action?.open : undefined;
    add({ id, kind: "view", view: { text: request.text, tone: request.tone ?? "neutral", action, from, ...(href !== undefined ? { href } : {}), ...(cause !== undefined ? { cause } : {}) } });
    if (live.has(id)) arm(id, l);
    return id;
  };

  /**
   * The shell's own toast, staying until closed or its action pressed; one of the same owner and
   * key still shown is replaced. `run` is the action's, called once when pressed.
   */
  const pushApp = (
    owner: object,
    key: string,
    toast: { title: string; detail?: string; tone?: Tone; action?: string },
    run: (() => void) | null,
  ): number => {
    for (const [old, l] of live) if (l.scope === owner && l.key === key) dismiss(old);
    const action = toast.action !== undefined && run ? toast.action : null;
    const id = next++;
    // Kept beside the store for its owner, key and action; no timer is ever armed.
    live.set(id, { owner, scope: owner, key, run: action ? run : null, left: 0, since: 0, timer: null, fixed: true, holds: new Set() });
    add({ id, kind: "app", app: { title: toast.title, detail: toast.detail ?? null, tone: toast.tone ?? "neutral", action } });
    return id;
  };

  /** The person pressed a view or app toast's action: it runs once and the toast goes. */
  const act = (id: number): void => {
    const run = live.get(id)?.run;
    dismiss(id);
    run?.();
  };

  /** The pointer or focus is on the toast (`true`) or left it: its time stops, then goes on. */
  const hold = (id: number, held: boolean): void => {
    setHold(id, "pointer", held);
  };

  /** A view went away: its toasts with an action go too (nothing could hear the action). */
  const endOwner = (owner: object): void => {
    for (const [id, l] of live) if (l.owner === owner && l.run) dismiss(id);
  };

  return { list, pushBell, dismissEntry, setAway, pushView, pushApp, act, hold, endOwner, dismiss };
}
