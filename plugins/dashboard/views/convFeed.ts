// The conversation panels' answers (wiki: Dashboard plugin › Conversation panels): one
// `conversations.list` call per query (views/convModel.ts `queryKey`), shared by the panels that
// ask the same, read when the first of them is drawn and again, for every query watched, when the
// core says `conversations.changed` (coalesced by the core, about once a second) and when the tab
// is shown again. No timer: a change heard while the tab is hidden is read once it is shown.
// One read per query at a time; a change heard during a read asks for one more after it.

import { call, isObject } from "@papote/plugin/view";
import { asConversationList, type ConvList } from "./convModel.ts";

/** The backend's handler (backend/src/conversations.rs). */
export const LIST_HANDLER = "conversations.list";

/** A query's last answer: the list, or why it could not be read (`denied`: the grant is missing). */
export type Answer = { ok: true; list: ConvList; at: number } | { ok: false; reason: string; denied: boolean };

interface Entry {
  params: () => Record<string, unknown>;
  answer: Answer | null;
  watchers: Set<() => void>;
  reading: boolean;
  again: boolean;
}

function reasonOf(e: unknown): string {
  if (isObject(e) && isObject(e.data) && typeof e.data.message === "string") return e.data.message;
  return e instanceof Error ? e.message : String(e);
}

export class ConversationFeed {
  private readonly entries = new Map<string, Entry>();
  private hidden = false;
  /** A change was heard while hidden. */
  private stale = false;

  /**
   * Follows query `key`, asked with `params()` at each read: `changed` runs after each answer.
   * The first watcher of a query reads it. Answers how to stop; the last to stop forgets it.
   */
  watch(key: string, params: () => Record<string, unknown>, changed: () => void): () => void {
    const known = this.entries.get(key);
    const kept: Entry = known ?? { params, answer: null, watchers: new Set(), reading: false, again: false };
    kept.watchers.add(changed);
    if (!known) {
      this.entries.set(key, kept);
      void this.read(key);
    }
    return () => {
      kept.watchers.delete(changed);
      if (kept.watchers.size === 0 && this.entries.get(key) === kept) this.entries.delete(key);
    };
  }

  /** The last answer of `key`; `null` while the first read goes. */
  answer(key: string): Answer | null {
    return this.entries.get(key)?.answer ?? null;
  }

  /** Reads `key` again now (Try again). */
  retry(key: string): void {
    void this.read(key);
  }

  /** The core says the list changed: every query watched is read again, or once shown. */
  changed(): void {
    if (this.hidden) this.stale = true;
    else this.readAll();
  }

  /** The tab was shown again (`true`) or hidden; shown, everything watched is read again. */
  shown(visible: boolean): void {
    this.hidden = !visible;
    if (!visible) return;
    this.stale = false;
    this.readAll();
  }

  private readAll(): void {
    for (const key of this.entries.keys()) void this.read(key);
  }

  private async read(key: string): Promise<void> {
    const entry = this.entries.get(key);
    if (!entry) return;
    if (entry.reading) {
      entry.again = true;
      return;
    }
    entry.reading = true;
    let answer: Answer;
    try {
      const list = asConversationList(await call(LIST_HANDLER, entry.params()));
      answer = list ? { ok: true, list, at: Date.now() } : { ok: false, reason: "", denied: false };
    } catch (e) {
      const reason = reasonOf(e);
      answer = { ok: false, reason, denied: /not granted/u.test(reason) };
    }
    entry.reading = false;
    entry.answer = answer;
    for (const changed of [...entry.watchers]) changed();
    if (entry.again && this.entries.get(key) === entry) {
      entry.again = false;
      await this.read(key);
    }
  }
}

/** The page's one feed: the panels watch it, views/dashboard.ts tells it of changes and showings. */
export const feed = new ConversationFeed();
