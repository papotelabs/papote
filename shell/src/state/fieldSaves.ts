// The settings that save at once, one field at a time (Settings: the limits cards, a plugin's
// settings page). Without the DOM: the view says when a field's draft changes and when it is
// committed (a switch or a pick at once; typed text when the field is left or on Enter), and this
// sends it, through one queue (state/saveQueue.ts) so saves go one after another.
//
// - A draft is what the field shows while it differs from the value in use. Committed, it is
//   checked and sent; the value sent shows meanwhile (`values`), and once the server took it, until
//   the snapshot changes that value: no flash of the old one in between.
// - Only the newest commit of a field decides what it shows: an older answer never puts back an
//   older value nor drops newer typing. A Reset (`act`) is the newest commit of its field.
// - A value the form's check or the server refuses stays in the field, its error under it; any
//   other failure is the form's (`failed`).
// - The place (a workspace, a plugin in a workspace) changing, or the page closing, first sends
//   what was typed and not yet committed to the place it was typed for; what then goes wrong there
//   is said with `lost` (a toast), never on the next place's fields.

import { createEffect, createSignal, on, onCleanup, untrack, type Accessor } from "solid-js";
import { createStore, reconcile, unwrap } from "solid-js/store";
import { sameValue } from "./pluginSettings";
import { createSaveQueue } from "./saveQueue";

export type FieldOutcome =
  /** The form's own check refused it: nothing was sent. */
  | { kind: "invalid"; error: string }
  | { kind: "unchanged" }
  | { kind: "saved" }
  /** The server refused the value itself. */
  | { kind: "refused"; error: string }
  /** The save failed for another reason (the connection, the file). */
  | { kind: "failed"; error: string };

/** What one save is given: where it goes, the values in use there (saves under way laid over), and the way to send. */
export interface SaveAt<C, V> {
  place: C;
  values: V;
  /**
   * Sends after the saves before it; `set` holds what it sets, shown meanwhile, then what the
   * server holds once it answered (`held`, read then; `set` when absent). Rejects as `run` does.
   */
  send: (set: Record<string, unknown>, run: () => Promise<unknown>, held?: () => Record<string, unknown>) => Promise<void>;
}

export interface FieldSavesOptions<D extends Record<string, unknown>, C, V extends Record<string, unknown>> {
  /** Where saves go now, as a plain copy (its values read now, not later). */
  place: Accessor<C>;
  samePlace: (a: C, b: C) => boolean;
  /** The values in use at a place, by setting. */
  valuesOf: (place: C) => V;
  /** Checks one field's draft and, unless it is refused or unchanged, sends it with `at.send`. */
  save: <K extends keyof D & string>(key: K, draft: D[K], at: SaveAt<C, V>) => Promise<FieldOutcome>;
  /** A save for a place the page has left went wrong: said elsewhere. */
  lost: (key: keyof D & string, error: string, place: C) => void;
  /** After a save, the fields still refused are tried again: a rule across two fields may pass now. */
  retryRefused?: boolean;
  /** The page moved to another place, once what was typed was sent to the previous one. */
  onPlace?: () => void;
}

export type SaveStatus = "saving" | "saved" | null;

const sameDraft = (a: unknown, b: unknown) => JSON.stringify(a) === JSON.stringify(b);

export function createFieldSaves<D extends Record<string, unknown>, C, V extends Record<string, unknown>>(opts: FieldSavesOptions<D, C, V>) {
  type K = keyof D & string;
  const queue = createSaveQueue();
  const [drafts, setDrafts] = createStore<Record<string, unknown>>({});
  const [errors, setErrors] = createStore<Record<string, string | undefined>>({});
  /** By setting: the value a save under way sends, and the one the server last took. */
  const [pending, setPending] = createStore<Record<string, unknown>>({});
  const [taken, setTaken] = createStore<Record<string, unknown>>({});
  const [saved, setSaved] = createSignal(false);
  const [failed, setFailed] = createSignal<string | null>(null);
  /** Fields typed in since their last commit, with the text of a field that keeps its own (a path field). */
  const typing = new Map<K, unknown>();
  const refused = new Set<K>();
  const latest = new Map<K, number>();
  const pendingBy = new Map<string, number>();
  let sends = 0;
  let epoch = 0;
  let alive = true;
  let current = untrack(opts.place);
  /** The places of this epoch and the one before, for a commit that comes late (a path checked meanwhile). */
  let places = new Map<number, C>([[0, current]]);

  const valuesAt = (place: C): V => ({ ...opts.valuesOf(place), ...taken, ...pending });

  const send = (ep: number): SaveAt<C, V>["send"] => (set, run, held) => {
    const id = ++sends;
    const keys = Object.keys(set);
    const ours = () => ep === epoch;
    if (ours()) for (const k of keys) { pendingBy.set(k, id); setPending(k, set[k]); }
    return queue.run(run).then(() => {
      if (!ours()) return;
      const now = held?.() ?? set;
      for (const k of Object.keys(now)) setTaken(k, now[k]);
    }).finally(() => {
      if (ours()) for (const k of keys) if (pendingBy.get(k) === id) { pendingBy.delete(k); setPending(k, undefined); }
    });
  };

  const drop = (key: K) => {
    setDrafts(key, undefined);
    setErrors(key, undefined);
    refused.delete(key);
  };

  const settle = (key: K, draft: unknown, mine: number, ep: number, place: C, outcome: FieldOutcome) => {
    if (ep !== epoch || !alive) {
      if (outcome.kind === "invalid" || outcome.kind === "refused" || outcome.kind === "failed") opts.lost(key, outcome.error, place);
      return;
    }
    if (latest.get(key) !== mine) return;
    // The person may have typed again meanwhile: what they typed then is not this answer's.
    const same = sameDraft(unwrap(drafts)[key], draft);
    switch (outcome.kind) {
      case "invalid":
      case "refused":
        refused.add(key);
        if (same) setErrors(key, outcome.error);
        setSaved(false);
        return;
      case "failed":
        setFailed(outcome.error);
        setSaved(false);
        return;
      case "unchanged":
        if (same) drop(key);
        return;
      case "saved":
        refused.delete(key);
        if (same) drop(key);
        setSaved(true);
        if (opts.retryRefused) for (const k of [...refused]) commit(k);
    }
  };

  const run = (key: K, draft: unknown, ep: number, place: C, save: (at: SaveAt<C, V>) => Promise<FieldOutcome>) => {
    const mine = (latest.get(key) ?? 0) + 1;
    latest.set(key, mine);
    const ours = ep === epoch && place === current;
    if (ours) { setFailed(null); setErrors(key, undefined); }
    const at: SaveAt<C, V> = { place, values: ours ? valuesAt(place) : opts.valuesOf(place), send: send(ep) };
    void save(at).then((outcome) => { settle(key, draft, mine, ep, place, outcome); });
  };

  /** Sends a field's draft (or the text it typed in a field of its own); nothing when it has none. */
  const commit = (key: K, ep = epoch) => {
    const own = typing.get(key);
    typing.delete(key);
    const draft = own ?? unwrap(drafts)[key];
    const place = places.get(ep);
    if (draft === undefined || place === undefined) return;
    const copy = structuredClone(draft) as D[K];
    run(key, copy, ep, place, (at) => opts.save(key, copy, at));
  };

  /** Sends what was typed and not yet committed, to the place it was typed for. */
  const flush = () => { for (const key of [...typing.keys()]) commit(key); };

  createEffect(on(opts.place, (now) => {
    if (opts.samePlace(current, now)) {
      current = now;
      places.set(epoch, now);
      return;
    }
    flush();
    epoch += 1;
    places = new Map([[epoch - 1, current], [epoch, now]]);
    current = now;
    typing.clear();
    refused.clear();
    latest.clear();
    pendingBy.clear();
    setDrafts(reconcile({}));
    setErrors(reconcile({}));
    setPending(reconcile({}));
    setTaken(reconcile({}));
    setSaved(false);
    setFailed(null);
    opts.onPlace?.();
  }, { defer: true }));

  // A value the server took shows until the snapshot changes it: to it, or to another window's.
  let before: Record<string, unknown> = { ...opts.valuesOf(current) };
  createEffect(on(() => ({ ...opts.valuesOf(opts.place()) }), (now: Record<string, unknown>) => {
    for (const k of Object.keys(unwrap(taken))) if (!sameValue(now[k], before[k])) setTaken(k, undefined);
    before = now;
  }, { defer: true }));

  onCleanup(() => {
    flush();
    alive = false;
  });

  return {
    /** The field's draft, or undefined while it shows the value in use. */
    draft: <Q extends K>(key: Q): D[Q] | undefined => drafts[key] as D[Q] | undefined,
    error: (key: K): string | undefined => errors[key],
    /** The values in use, with what a save sends or the server took laid over. */
    values: (): V => valuesAt(opts.place()),
    /** Why the last save failed, for another reason than its value. */
    failed,
    status: (): SaveStatus => (queue.busy() ? "saving" : saved() ? "saved" : null),
    /** Which epoch of places a field was drawn in: given back to `set` by a commit that may come late. */
    epoch: () => epoch,
    /** The field's text changed: kept as its draft until committed. */
    edit: <Q extends K>(key: Q, draft: D[Q]) => {
      setDrafts(key, draft);
      setErrors(key, undefined);
      typing.set(key, undefined);
      setSaved(false);
      setFailed(null);
    },
    /** A field that keeps its own text (a path field) was typed in: what is sent should the page move on first. */
    note: <Q extends K>(key: Q, text: D[Q]) => {
      typing.set(key, text);
      setErrors(key, undefined);
      setSaved(false);
    },
    commit: (key: K) => { commit(key); },
    /**
     * A switch, a choice, a pick: the draft, sent at once. `born`: the epoch the field was drawn in;
     * one that comes after the page moved on goes to the place it was made for.
     */
    set: <Q extends K>(key: Q, draft: D[Q], born?: number) => {
      if (born !== undefined && born !== epoch) {
        typing.set(key, draft);
        commit(key, born);
        typing.delete(key);
        return;
      }
      typing.delete(key);
      setDrafts(key, draft);
      setSaved(false);
      commit(key);
    },
    /** Escape: the value in use is shown again. False when the field showed it already. */
    revert: (key: K): boolean => {
      typing.delete(key);
      if (unwrap(drafts)[key] === undefined && errors[key] === undefined) return false;
      drop(key);
      return true;
    },
    /** Reset to default, Approve: the field's draft dropped, and `save` sent as its newest commit. */
    act: (key: K, save: (at: SaveAt<C, V>) => Promise<FieldOutcome>) => {
      typing.delete(key);
      drop(key);
      setSaved(false);
      run(key, undefined, epoch, current, save);
    },
  };
}

export type FieldSaves<D extends Record<string, unknown>, C, V extends Record<string, unknown>> = ReturnType<typeof createFieldSaves<D, C, V>>;
