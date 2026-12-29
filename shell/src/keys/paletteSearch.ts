// Asking the header search's remote sources for the query (wiki: Core slot handlers,
// "shell.search", Concurrency): each `shell.search` provider, and the conversations, after a short
// pause in typing, each ask with a rising `seq`; an answer for an older ask is dropped. Each source
// has its own state: waiting, answered, given up on after the timeout (a late answer is still
// taken, marked late), or failed; one that was given up on or failed can be asked again. A source
// not asked keeps what it last answered, with the text it was for; one asked the same text again
// (more rows, narrowed to its kind) keeps its last answer while the new ask waits, and when it
// fails or times out. Timers and the call are given, so it is tested without a page or a socket.

import type { PluginSearchParams } from "@bindings/PluginSearchParams";

export interface ProviderRef {
  /** `<plugin>.<id>`. */
  key: string;
  plugin: string;
  title: string;
}

export type SourceStatus = "waiting" | "answered" | "timeout" | "failed";

/** One source's state for the text it was last asked. */
export interface SourceState<A> {
  provider: ProviderRef;
  /** The text asked, trimmed. */
  text: string;
  limit: number;
  /** The ask's `seq`; 0 while the pause runs. */
  seq: number;
  status: SourceStatus;
  /**
   * Its answer once `answered`; while waiting, given up on or failed, the answer an earlier ask of
   * the same text gave (null when none did).
   */
  answer: A | null;
  /** It answered after the timeout. */
  late: boolean;
}

export interface SearchDeps<A> {
  call: (provider: ProviderRef, params: { query: string; seq: number; limit: number }) => Promise<unknown>;
  /** The answer read as data; null when it is not one (for another `seq`, malformed). */
  read: (raw: unknown, seq: number, limit: number, provider: ProviderRef) => A | null;
  setTimer: (fn: () => void, ms: number) => unknown;
  clearTimer: (timer: unknown) => void;
  /** The pause in typing before asking (default 120 ms). */
  pauseMs: number;
  /** How long a source has before the search stops waiting for it (default 1.5 s). */
  timeoutMs: number;
  /** Called with every source's state, in the order they were first asked, after each change. */
  onChange: (states: SourceState<A>[]) => void;
  /** A source failed or answered nonsense. */
  onFailure?: (provider: ProviderRef, error: unknown) => void;
}

/**
 * The `plugin.search` params of one query to one provider (its bare `id`): where the palette
 * opened (`context.route`) and the person's language (`locale`), left out when unknown.
 */
export function searchParams(
  workspace: string,
  provider: { plugin: string; id: string },
  query: { query: string; seq: number; limit: number },
  route: string,
  locale: string | null,
): PluginSearchParams {
  const params: PluginSearchParams = { workspace, plugin: provider.plugin, provider: provider.id, ...query, context: { route } };
  if (locale !== null && locale !== "") params.locale = locale;
  return params;
}

/**
 * `limit`: rows asked of each source in All; `narrowed`: of the one kind narrowed to, the most
 * `plugin.search` takes (the server refuses more: `MAX_SEARCH_LIMIT`, gateway_slots.rs;
 * `conversation.search` reads up to 100).
 */
export const SEARCH_DEFAULTS = { pauseMs: 120, timeoutMs: 1500, limit: 8, narrowed: 50 } as const;

export class PaletteSearch<A> {
  private seq = 0;
  private pause: unknown = null;
  private readonly states = new Map<string, SourceState<A>>();
  private readonly timers = new Map<string, unknown>();

  constructor(private readonly deps: SearchDeps<A>) {}

  /** The `seq` of the latest ask. */
  get current(): number {
    return this.seq;
  }

  /**
   * Asks `asks` for `text` after the pause (at once with `immediate`); the others keep what they
   * have. An empty text asks none and forgets everything.
   */
  query(text: string, asks: readonly { provider: ProviderRef; limit: number }[], immediate = false): void {
    this.cancelPause();
    const q = text.trim();
    if (q === "") {
      this.stop();
      this.emit();
      return;
    }
    // Sources the cancelled pause was to ask, and this query does not, were never asked: forgotten.
    const now = new Set(asks.map((a) => a.provider.key));
    for (const [key, s] of this.states) if (s.seq === 0 && !now.has(key)) this.states.delete(key);
    for (const { provider, limit } of asks) {
      this.cancelTimer(provider.key);
      this.states.set(provider.key, { provider, text: q, limit, seq: 0, status: "waiting", answer: this.held(provider.key, q), late: false });
    }
    const run = () => {
      this.pause = null;
      this.seq += 1;
      for (const { provider, limit } of asks) this.ask(provider, q, this.seq, limit);
    };
    if (immediate) run();
    else this.pause = this.deps.setTimer(run, this.deps.pauseMs);
    this.emit();
  }

  /** Asks again a source that was given up on or failed, for the text it was asked. */
  retry(key: string): void {
    const s = this.states.get(key);
    if (!s || (s.status !== "timeout" && s.status !== "failed")) return;
    this.seq += 1;
    this.ask(s.provider, s.text, this.seq, s.limit);
    this.emit();
  }

  /** `search.update` `{ seq, id, detail }` from `plugin`: a detail that was not ready. */
  update(plugin: string, data: unknown, patch: (answer: A, id: string, detail: string | null) => A | null): void {
    if (typeof data !== "object" || data === null) return;
    const { seq, id, detail } = data as Record<string, unknown>;
    if (typeof seq !== "number" || typeof id !== "string" || typeof detail !== "string") return;
    const text = detail.trim().slice(0, 300);
    let changed = false;
    for (const s of this.states.values()) {
      if (s.provider.plugin !== plugin || s.seq !== seq || s.answer === null) continue;
      const next = patch(s.answer, id, text === "" ? null : text);
      if (next === null) continue;
      s.answer = next;
      changed = true;
    }
    if (changed) this.emit();
  }

  /** Stops waiting and forgets everything: the search closed, or the workspace changed. */
  stop(): void {
    this.cancelPause();
    for (const key of [...this.timers.keys()]) this.cancelTimer(key);
    this.seq += 1;
    this.states.clear();
  }

  /** The answer `key` holds for `text`, to keep while it is asked again. */
  private held(key: string, text: string): A | null {
    const s = this.states.get(key);
    return s?.text === text ? s.answer : null;
  }

  private ask(provider: ProviderRef, text: string, seq: number, limit: number): void {
    this.cancelTimer(provider.key);
    this.states.set(provider.key, { provider, text, limit, seq, status: "waiting", answer: this.held(provider.key, text), late: false });
    this.timers.set(provider.key, this.deps.setTimer(() => {
      this.timers.delete(provider.key);
      const s = this.states.get(provider.key);
      if (s?.seq !== seq || s.status !== "waiting") return;
      s.status = "timeout";
      this.emit();
    }, this.deps.timeoutMs));
    this.deps.call(provider, { query: text, seq, limit }).then(
      (raw) => { this.answered(provider, seq, raw); },
      (error: unknown) => { this.failed(provider, seq, error); },
    );
  }

  private answered(provider: ProviderRef, seq: number, raw: unknown): void {
    const s = this.states.get(provider.key);
    if (s?.seq !== seq || (s.status !== "waiting" && s.status !== "timeout")) return;
    const answer = this.deps.read(raw, seq, s.limit, provider);
    if (answer === null) {
      this.failed(provider, seq, new Error("the answer is not a search result"));
      return;
    }
    this.cancelTimer(provider.key);
    s.late = s.status === "timeout";
    s.status = "answered";
    s.answer = answer;
    this.emit();
  }

  private failed(provider: ProviderRef, seq: number, error: unknown): void {
    const s = this.states.get(provider.key);
    if (s?.seq !== seq || (s.status !== "waiting" && s.status !== "timeout")) return;
    this.cancelTimer(provider.key);
    // What an earlier ask of this text found stays: the source is missing only what it did not answer.
    s.status = "failed";
    this.deps.onFailure?.(provider, error);
    this.emit();
  }

  private cancelPause(): void {
    if (this.pause !== null) this.deps.clearTimer(this.pause);
    this.pause = null;
  }

  private cancelTimer(key: string): void {
    const t = this.timers.get(key);
    if (t !== undefined) this.deps.clearTimer(t);
    this.timers.delete(key);
  }

  private emit(): void {
    this.deps.onChange([...this.states.values()].map((s) => ({ ...s })));
  }
}
