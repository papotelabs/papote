// Asking the `shell.search` providers for the palette's query (wiki: Core slot handlers,
// "shell.search", Concurrency): all at once after a short pause in typing, each with a rising
// `seq`; an answer for an older `seq` is dropped; a provider that has not answered within the
// timeout shows nothing, and its late answer goes below what is on screen. A failing provider is
// skipped. Timers and the call are given, so it is tested without a page or a socket.

import type { PluginSearchParams } from "@bindings/PluginSearchParams";
import { readAnswer, type ProviderAnswer } from "./searchResults";

export interface ProviderRef {
  /** `<plugin>.<id>`. */
  key: string;
  plugin: string;
  title: string;
}

export interface SearchDeps {
  call: (provider: ProviderRef, params: { query: string; seq: number; limit: number }) => Promise<unknown>;
  setTimer: (fn: () => void, ms: number) => unknown;
  clearTimer: (timer: unknown) => void;
  /** The pause in typing before asking (default 120 ms). */
  pauseMs: number;
  /** How long a provider has before the palette stops waiting for it (default 1.5 s). */
  timeoutMs: number;
  /** Results per provider (default 8). */
  limit: number;
  /** Called with the answers in the order to draw them, after each change. */
  onChange: (answers: ProviderAnswer[], pending: number) => void;
  /** A provider failed or answered nonsense. */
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

export const SEARCH_DEFAULTS = { pauseMs: 120, timeoutMs: 1500, limit: 8, total: 50 } as const;

export class PaletteSearch {
  private seq = 0;
  private pause: unknown = null;
  private timeout: unknown = null;
  /** The providers asked for the current `seq`, in plugin order. */
  private asked: ProviderRef[] = [];
  private readonly answers = new Map<string, ProviderAnswer>();
  /** Providers whose answer came after the timeout, in the order they came. */
  private late: string[] = [];
  private timedOut = false;
  private waiting = new Set<string>();

  constructor(private readonly deps: SearchDeps) {}

  /** The `seq` of the latest query. */
  get current(): number {
    return this.seq;
  }

  /** A new query: providers are asked after the pause; an empty query asks none and clears. */
  query(text: string, providers: readonly ProviderRef[]): void {
    this.cancelTimers();
    const q = text.trim();
    if (q === "" || providers.length === 0) {
      this.seq += 1;
      this.reset([]);
      this.emit();
      return;
    }
    this.pause = this.deps.setTimer(() => { this.ask(q, providers); }, this.deps.pauseMs);
  }

  /** `search.update` `{ seq, id, detail }` from `plugin`: a detail that was not ready. */
  update(plugin: string, data: unknown): void {
    if (typeof data !== "object" || data === null) return;
    const { seq, id, detail } = data as Record<string, unknown>;
    if (seq !== this.seq || typeof id !== "string" || typeof detail !== "string") return;
    let changed = false;
    const text = detail.trim().slice(0, 300);
    for (const [key, answer] of this.answers) {
      const at = answer.results.findIndex((r) => r.plugin === plugin && r.id === id);
      if (at < 0) continue;
      changed = true;
      const results = answer.results.map((r, i) => (i === at ? { ...r, detail: text === "" ? null : text } : r));
      this.answers.set(key, { ...answer, results });
    }
    if (changed) this.emit();
  }

  /** Stops waiting: the palette closed. */
  stop(): void {
    this.cancelTimers();
    this.seq += 1;
    this.reset([]);
  }

  private ask(query: string, providers: readonly ProviderRef[]): void {
    this.pause = null;
    this.seq += 1;
    const seq = this.seq;
    // What the last query showed stays until each provider answers this one, or the timeout.
    this.reset([...providers]);
    this.waiting = new Set(providers.map((p) => p.key));
    this.timeout = this.deps.setTimer(() => {
      this.timeout = null;
      if (seq !== this.seq) return;
      this.timedOut = true;
      for (const key of this.waiting) this.answers.delete(key);
      this.emit();
    }, this.deps.timeoutMs);
    for (const provider of providers) {
      this.deps.call(provider, { query, seq, limit: this.deps.limit }).then(
        (raw) => { this.answered(provider, seq, raw); },
        (error: unknown) => { this.failed(provider, seq, error); },
      );
    }
    this.emit();
  }

  private answered(provider: ProviderRef, seq: number, raw: unknown): void {
    if (seq !== this.seq) return;
    const answer = readAnswer(raw, seq, this.deps.limit, provider);
    if (answer === null) {
      this.failed(provider, seq, new Error("the answer is not a search result"));
      return;
    }
    this.waiting.delete(provider.key);
    this.answers.set(provider.key, answer);
    if (this.timedOut && !this.late.includes(provider.key)) this.late.push(provider.key);
    this.emit();
  }

  private failed(provider: ProviderRef, seq: number, error: unknown): void {
    if (seq !== this.seq) return;
    this.waiting.delete(provider.key);
    this.answers.delete(provider.key);
    this.deps.onFailure?.(provider, error);
    this.emit();
  }

  private reset(providers: ProviderRef[]): void {
    this.asked = providers;
    this.late = [];
    this.timedOut = false;
    this.waiting = new Set();
    // Answers of providers no longer asked go; the others stay until replaced.
    for (const key of this.answers.keys()) if (!providers.some((p) => p.key === key)) this.answers.delete(key);
  }

  private cancelTimers(): void {
    if (this.pause !== null) this.deps.clearTimer(this.pause);
    if (this.timeout !== null) this.deps.clearTimer(this.timeout);
    this.pause = null;
    this.timeout = null;
  }

  /** On time first, in plugin order; then the late ones, in the order they came. */
  private ordered(): ProviderAnswer[] {
    const out: ProviderAnswer[] = [];
    for (const p of this.asked) {
      const a = this.answers.get(p.key);
      if (a && !this.late.includes(p.key)) out.push(a);
    }
    for (const key of this.late) {
      const a = this.answers.get(key);
      if (a) out.push(a);
    }
    return out;
  }

  private emit(): void {
    this.deps.onChange(this.ordered(), this.timedOut ? 0 : this.waiting.size);
  }
}
