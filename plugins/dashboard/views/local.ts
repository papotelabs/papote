// What this computer alone knows of the page's automated notes (wiki: Automated notes › Where the
// output is kept, › On which computer it runs): the core's state of each (approved here, running,
// last run, next due) and the last output kept here. None of it is in `dashboards.json`.
//
// The states are asked once for the page (`automation.state`), when the first automated note is
// drawn, then follow the backend's `automation` events, merged by key. An answer to a request (a read,
// an act) may come after an event newer than it: a key heard of since the request was sent keeps the
// event's state. The outputs are asked for the
// notes drawn, several in one `outputs.read` (asked again for what it puts off in `later`), and
// again after an `output` event. A panel watches its own id and draws again when told.

import { approveAutomation, call, isObject, revokeAutomation, type AutomationState } from "@papote/plugin/view";
import { asState, type Known } from "./automation.ts";

/** A note's last output here; `unreadable`: its file cannot be read; `unread`: asking for it failed. */
export type Output = { text: string } | { unreadable: true } | { unread: true };

function reasonOf(e: unknown): string {
  return e instanceof Error ? e.message : String(e);
}

function asOutput(v: unknown): Output | null {
  if (v === undefined) return null;
  return isObject(v) && typeof v.text === "string" ? { text: v.text } : { unreadable: true };
}

export class Local {
  private readonly states = new Map<string, AutomationState>();
  private readonly refusals = new Map<string, { reason: string; message: string }>();
  private readonly outputs = new Map<string, Output | null>();
  /** The outputs not read because their request failed, not their file: asked again. */
  private readonly unsure = new Set<string>();
  /**
   * Told when asking the states or the outputs failed (the call, not what it answered): why. Only
   * when the failure is new or the person asked ({@link again}), so the reads made when the tab is
   * shown again do not tell the same failure twice.
   */
  onFailure: ((what: "states" | "outputs", reason: string) => void) | null = null;
  private readonly problems: { states: string | null; outputs: string | null } = { states: null, outputs: null };
  /** The keys this page saw approved here. */
  private readonly approved = new Set<string>();
  private readonly watchers = new Map<string, Set<() => void>>();
  private readonly queue = new Set<string>();
  private flushing = false;
  private asked = false;
  private ready = false;
  private unavailable: string | null = null;
  /** The page's ask of the states failed: asked again when the tab is shown again, until it answers. */
  private unread = false;
  /** The outputs whose read is on its way: an `output` event naming one reads it again after. */
  private readonly reading = new Set<string>();
  /** Counts the `automation` events; each key keeps the count of the last one that named it. */
  private tick = 0;
  private readonly heard = new Map<string, number>();

  /** Now, for a request about to be sent: its answer passed to {@link merge} or {@link put}. */
  mark(): number {
    return this.tick;
  }

  /** Whether an event named `key` after the request sent at `since` (none: an event itself). */
  private stale(key: string, since: number | undefined): boolean {
    return since !== undefined && (this.heard.get(key) ?? 0) > since;
  }

  /** Follows what is known of panel `id`: `changed` runs after each change. Answers how to stop. */
  watch(id: string, changed: () => void): () => void {
    const set = this.watchers.get(id) ?? new Set();
    this.watchers.set(id, set);
    set.add(changed);
    void this.ask();
    if (!this.outputs.has(id) || this.unsure.has(id)) this.enqueue(id);
    return () => {
      set.delete(changed);
      if (set.size === 0) this.watchers.delete(id);
    };
  }

  known(id: string): Known {
    return { ready: this.ready, state: this.states.get(id), refused: this.refusals.get(id), unavailable: this.unavailable, unread: this.unread, wasApproved: this.approved.has(id) };
  }

  /** A read's call failed: told when new. */
  private failed(what: "states" | "outputs", reason: string): void {
    if (this.problems[what] !== reason) this.onFailure?.(what, reason);
    this.problems[what] = reason;
  }

  /** The last output of `id` here: `undefined` while asked, `null` when there is none. */
  output(id: string): Output | null | undefined {
    return this.outputs.get(id);
  }

  private notify(ids: Iterable<string>): void {
    for (const id of ids) for (const changed of [...(this.watchers.get(id) ?? [])]) changed();
  }

  /** Asks the states, once for the page. */
  private async ask(): Promise<void> {
    if (this.asked) return;
    this.asked = true;
    const since = this.mark();
    try {
      this.merge(await call("automation.state"), true, since);
      this.unread = false;
      this.problems.states = null;
    } catch (e) {
      this.unread = true;
      this.failed("states", reasonOf(e));
    }
    this.ready = true;
    this.notify([...this.watchers.keys()]);
  }

  /**
   * The tab is shown again, or the person pressed Retry (`asked`: a failure is then told even when
   * it is the same): reads again the outputs whose request failed, and asks the states once
   * more when the core took nothing the last time (the grant may have come), or when that ask
   * itself failed, whatever events came since (one note's state says nothing of the others').
   */
  again(asked = false): void {
    if (asked) Object.assign(this.problems, { states: null, outputs: null });
    for (const id of this.unsure) if (this.watchers.has(id)) this.enqueue(id);
    if (!this.asked || !this.ready || (this.unavailable === null && !this.unread)) return;
    this.asked = false;
    void this.ask();
  }

  /**
   * Takes `{ states, refused?, unavailable? }`: an `automation` event (some keys' states) or
   * `automation.state`'s answer (`whole`: every key the core holds) to the request sent at `since`
   * ({@link mark}). Each state replaces the one kept for its key, but in an answer for a key an
   * event named since; the rest stay.
   */
  merge(data: unknown, whole = false, since?: number): void {
    if (!isObject(data)) return;
    const heardAt = since === undefined ? ++this.tick : undefined;
    /** Whether `key` takes what `data` says of it; an event's key is heard now. */
    const takes = (key: string): boolean => {
      if (this.stale(key, since)) return false;
      if (heardAt !== undefined) this.heard.set(key, heardAt);
      return true;
    };
    const was = this.unavailable;
    this.unavailable = typeof data.unavailable === "string" ? data.unavailable : null;
    const touched = new Set<string>();
    if (whole || Array.isArray(data.refused)) {
      for (const key of [...this.refusals.keys()]) {
        if (this.stale(key, since)) continue;
        this.refusals.delete(key);
        touched.add(key);
      }
    }
    for (const r of Array.isArray(data.refused) ? data.refused : []) {
      if (!isObject(r) || typeof r.key !== "string" || !takes(r.key)) continue;
      this.refusals.set(r.key, { reason: typeof r.reason === "string" ? r.reason : "", message: typeof r.message === "string" ? r.message : "" });
      // An entry the core refused is one it holds no state of.
      this.states.delete(r.key);
      touched.add(r.key);
    }
    for (const v of Array.isArray(data.states) ? data.states : []) {
      const state = asState(v);
      if (state && takes(state.key)) this.keep(state, touched);
    }
    this.notify(was === this.unavailable ? touched : this.watchers.keys());
  }

  /** Keeps one state, checked: an act's answer to the request sent at `since` ({@link mark}), unless an event named its key since. */
  put(value: unknown, since: number): void {
    const state = asState(value);
    if (!state || this.stale(state.key, since)) return;
    this.keep(state);
    this.notify([state.key]);
  }

  private keep(state: AutomationState, touched?: Set<string>): void {
    this.states.set(state.key, state);
    this.refusals.delete(state.key);
    if (state.approved) this.approved.add(state.key);
    touched?.add(state.key);
  }

  /** Reads the state of `key` again (its hash now); `undefined` when the core holds none. */
  async readOne(key: string): Promise<AutomationState | undefined> {
    const since = this.mark();
    if (!this.stale(key, since)) this.states.delete(key);
    try {
      this.merge(await call("automation.state", { keys: [key] }), false, since);
    } catch (e) {
      // Within the person's act: told each time.
      this.unread = true;
      this.problems.states = null;
      this.failed("states", reasonOf(e));
    }
    this.notify([key]);
    return this.states.get(key);
  }

  /**
   * After the form's save, still within the press that saved: approves on this computer `hash`,
   * the hash the save answered for the automation it saved (the press's one act), never one read
   * since, which may be of a change not shown yet: the core then refuses it. Answers whether it is
   * approved: `false` when the press had passed, the shell refused or the save gave no hash (the
   * panel then offers Run here), `null` when the core holds no such automation (the panel says why
   * it cannot run).
   */
  async approveSaved(key: string, hash: string | undefined): Promise<boolean | null> {
    const state = await this.readOne(key);
    if (!state) return null;
    if (state.approved && state.hash === hash) return true;
    if (hash === undefined) return false;
    const since = this.mark();
    try {
      this.put((await approveAutomation(key, hash)).state, since);
      return true;
    } catch {
      return false;
    }
  }

  /** Turn off on this computer (within the person's press); answers why not, or `null`. */
  async revoke(key: string): Promise<string | null> {
    try {
      await revokeAutomation(key);
    } catch (e) {
      return reasonOf(e);
    }
    this.approved.delete(key);
    // The core purges its runs here with the approval: read what is left.
    await this.readOne(key);
    return null;
  }

  /** The note is manual again, or gone: nothing of it is kept. */
  forget(id: string): void {
    this.states.delete(id);
    this.refusals.delete(id);
    this.outputs.delete(id);
    this.unsure.delete(id);
    this.approved.delete(id);
  }

  /**
   * The backend wrote (or moved) the output of `id`: read again if a panel shows it, or a read of
   * it is on its way (its answer may be older than the event, which can come first).
   */
  outputChanged(id: string): void {
    if (this.watchers.has(id) || this.outputs.has(id) || this.reading.has(id)) this.enqueue(id);
  }

  private enqueue(id: string): void {
    this.queue.add(id);
    if (this.flushing) return;
    this.flushing = true;
    queueMicrotask(() => void this.flush());
  }

  /** Reads the outputs asked for, together; what the backend puts off (`later`) is asked again. */
  private async flush(): Promise<void> {
    while (this.queue.size > 0) {
      let left = [...this.queue];
      this.queue.clear();
      while (left.length > 0) {
        let answer: unknown;
        let failed = false;
        for (const id of left) this.reading.add(id);
        try {
          answer = await call("outputs.read", { panels: left });
          this.problems.outputs = null;
        } catch (e) {
          answer = null;
          failed = true;
          this.failed("outputs", reasonOf(e));
        }
        for (const id of left) this.reading.delete(id);
        const found = isObject(answer) && isObject(answer.outputs) ? answer.outputs : null;
        const put: unknown[] = found !== null && isObject(answer) && Array.isArray(answer.later) ? answer.later : [];
        const asked = left;
        const later = asked.filter((id) => put.includes(id));
        // An answer that is none, or that puts everything off, is not asked again: said unreadable.
        const stuck = found === null || later.length === asked.length;
        left = stuck ? [] : later;
        const read = asked.filter((id) => !left.includes(id));
        const outputs = found ?? {};
        for (const id of read) {
          const kept = stuck ? { unreadable: true as const } : asOutput(Object.hasOwn(outputs, id) ? outputs[id] : undefined);
          this.outputs.set(id, failed ? { unread: true } : kept);
          // A request that failed says nothing of the file: read again on the next look.
          if (failed) this.unsure.add(id);
          else this.unsure.delete(id);
        }
        this.notify(read);
      }
    }
    this.flushing = false;
  }
}
