// A view's toasts (protocol.ts: `ToastMessage`): `toast`, and the two built on it that tell the
// person what happened rather than drawing it in the view's layout. `fail`: something failed, in
// the danger tone, and with `lasting` a bell entry too (`notify`). `started`: what the person
// launched runs on. The shell signs each with the plugin's name. A failure told without a `cause`
// (`fail`, a `danger` toast) carries the backend call that just failed in the view, when one plainly
// goes with it (recentFailures.ts), else `fail` carries its own text, so the shell offers
// Investigate; an explicit `cause` wins, and `null` offers none.

import { httpsHref } from "../hostActs.js";
import { TOAST_CAUSE_MAX, freshToastId, type ToastMessage, type WorkerMessage } from "../protocol.js";
import { ASK_TITLE_MAX, NOTIFY_BODY_MAX, type NotifyOptions } from "../viewAsks.js";
import type { FailOptions, StartedOptions, ToastOptions } from "./viewTypes.js";

/** Action callbacks kept at most: an older toast's action is long gone from the screen. */
const MAX_TOAST_ACTIONS = 20;
/** Lasting failures remembered at most, so a repeat raises no second bell entry. */
const MAX_LASTING = 50;

export interface ToastsDeps {
  post: (message: WorkerMessage) => void;
  /** Runs author code; a throw or a rejection fails the view. */
  guard: (fn: () => unknown) => void;
  /** The view's `notify`: the bell entry of a lasting failure. */
  notify: (options: NotifyOptions) => Promise<void>;
  /** The cause of a failure toast told without one: the backend call it tells of (recentFailures.ts); none when left out. */
  recentCause?: (text: string) => string | undefined;
}

export interface Toasts {
  toast(text: string, options?: ToastOptions): string;
  fail(text: string, options?: FailOptions): string;
  started(text: string, options?: StartedOptions): string;
  /** The shell's `toast-action`: runs the action of the toast `id` once, when it is still kept. */
  pressed(id: unknown): void;
}

export function createToasts(deps: ToastsDeps): Toasts {
  let lastToast = 0;
  /** Toast actions by toast id, oldest first. */
  const actions = new Map<string, () => unknown>();
  /** The text of each lasting failure already in the bell, by its key ({@link lastingKey}), oldest first. */
  const raised = new Map<string, string>();

  function show(text: string, options: ToastOptions, cause?: string): string {
    const id = options.id ?? freshToastId(++lastToast);
    const message: ToastMessage = { t: "toast", id, text };
    if (cause !== undefined) message.cause = cause;
    if (options.tone !== undefined) message.tone = options.tone;
    if (options.timeoutMs !== undefined) message.timeoutMs = options.timeoutMs;
    actions.delete(id);
    const action = toastAction(options.action);
    if (action) {
      message.action = action.open === undefined ? { label: action.label } : { label: action.label, open: action.open };
      if (action.run) actions.set(id, action.run);
      const oldest = actions.keys().next();
      if (actions.size > MAX_TOAST_ACTIONS && !oldest.done) actions.delete(oldest.value);
    }
    deps.post(message);
    return id;
  }

  /** The bell entry of a lasting failure, once for a key and its text. */
  function raise(key: string, text: string): void {
    if (raised.get(key) === text) return;
    const note = notification(text);
    if (note === null) return;
    raised.delete(key);
    raised.set(key, text);
    const oldest = raised.keys().next();
    if (raised.size > MAX_LASTING && !oldest.done) raised.delete(oldest.value);
    // The toast was shown: a bell that refuses (five a minute, no workspace, the view gone) is not the view's failure.
    deps.notify(note).catch(() => undefined);
  }

  /** The cause given (cut; none for `null`), else the call that just failed, else the failure's own text, whole where the toast cuts it. */
  function causeOf(options: FailOptions, text: string): string | undefined {
    if (options.cause === null) return undefined;
    return givenCause(options.cause, text) ?? recent(text) ?? text.slice(0, TOAST_CAUSE_MAX);
  }

  function recent(text: string): string | undefined {
    return deps.recentCause?.(text)?.slice(0, TOAST_CAUSE_MAX);
  }

  return {
    toast(text, options = {}) {
      // Another toast took the id: the failure it told is over, and its next one is raised again.
      if (options.id !== undefined) raised.delete(lastingKey(options.id, text));
      // A danger toast is a failure told: it carries the call that just failed, as `fail` does.
      return show(text, options, options.tone === "danger" ? recent(text) : undefined);
    },

    fail(text, options = {}) {
      const id = show(text, {
        tone: "danger",
        ...(options.id === undefined ? {} : { id: options.id }),
        ...(options.action === undefined ? {} : { action: options.action }),
      }, causeOf(options, text));
      if (options.lasting === true) raise(lastingKey(options.id, text), text);
      return id;
    },

    started(text, options = {}) {
      if (options.id === undefined) return show(text, { tone: "neutral" });
      raised.delete(lastingKey(options.id, text));
      return show(text, { tone: "neutral", id: options.id });
    },

    pressed(id) {
      if (typeof id !== "string") return;
      const run = actions.get(id);
      actions.delete(id);
      if (run) deps.guard(run);
    },
  };
}

/** A cause given, as sent: the caught error's message or the string given, cut (the failure's text for another value or an empty one); undefined when none was given. */
function givenCause(cause: unknown, text: string): string | undefined {
  if (cause === undefined) return undefined;
  const said = cause instanceof Error ? cause.message : cause;
  return ((typeof said === "string" && said.trim()) || text).slice(0, TOAST_CAUSE_MAX);
}

/** What a lasting failure is remembered by: its toast's id, else its text. */
const lastingKey = (id: string | undefined, text: string) => (id === undefined ? `text:${text}` : `id:${id}`);

/** A failure's bell entry: its text on one line as the title, whole in the body when the title had to be cut; null for an empty text. */
function notification(text: string): NotifyOptions | null {
  const line = text.replace(/\s+/g, " ").trim();
  if (line === "") return null;
  if (line.length <= ASK_TITLE_MAX) return { title: line };
  return { title: cut(line, ASK_TITLE_MAX), body: cut(text.trim(), NOTIFY_BODY_MAX) };
}

/** `text` in at most `max` characters, ending with `…` when cut; never half of a surrogate pair. */
function cut(text: string, max: number): string {
  if (text.length <= max) return text;
  let head = text.slice(0, max - 1);
  const last = head.charCodeAt(head.length - 1);
  if (last >= 0xd800 && last <= 0xdbff) head = head.slice(0, -1);
  return `${head.trimEnd()}…`;
}

/** A toast's action as sent: an `open` that is not `https:` is dropped with a warning; with neither `run` nor `open`, none. */
function toastAction(action: ToastOptions["action"]): { label: string; run?: () => unknown; open?: string } | null {
  if (!action) return null;
  const open = action.open === undefined ? null : httpsHref(action.open);
  if (action.open !== undefined && open === null) console.warn(`Papote: a toast action's open must be an https: address; dropped: ${action.open}`);
  if (!action.run && open === null) return null;
  return { label: action.label, ...(action.run ? { run: action.run } : {}), ...(open !== null ? { open } : {}) };
}
