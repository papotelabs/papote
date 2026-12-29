// What views share when they tell failures and writes, built on `fail`, `started` and `toast`
// (toasts.ts), so no plugin copies it. The toolkit has no plugin's words: each helper takes its
// texts, and the Retry label with what it runs (`RetryAction`).
//
// - `ReadTeller`: the failures of one read a view makes again by itself, told once and not at each event.
// - `tellWrite`: a write's start, told only once it has run for SLOW_MS, then its end in its place.
// - `notLoaded` / `notLoadedPage`: the place that could not load: what is missing, muted, with Retry.

import { el, fail, started, toast } from "./index.js";
import type { ElementNode } from "./view.js";

/** Trying again: the button's label ("Retry", in the person's language) and what it runs. */
export interface RetryAction {
  label: string;
  run: () => void;
}

/**
 * The failures of one read the view makes again by itself (the tab shown again, an event of the
 * backend): told through `fail`, in the toast `id` with Retry, when the failure is new or when the
 * person asked for the read (Retry, Refresh), so the same failure is not told at each event.
 */
export class ReadTeller {
  private readonly id: string;
  private last: string | null = null;

  constructor(id: string) {
    this.id = id;
  }

  /** The read ended: `failure` is its toast's text, null when it worked. `asked`: by the person. */
  end(failure: string | null, asked: boolean, retry: RetryAction): void {
    if (failure !== null && (asked || failure !== this.last)) fail(failure, { id: this.id, action: { label: retry.label, run: retry.run } });
    this.last = failure;
  }

  /** What was read is left (another page): its next failure is a new one. */
  forget(): void {
    this.last = null;
  }
}

function retryButton(retry: RetryAction): ElementNode {
  return el("ui-button", { size: "small", emphasis: "low", icon: "refresh-cw" }, [retry.label], { press: retry.run });
}

/** A place in a pane or a panel that could not load: `what` is missing ("Pages not loaded", never the error), in the muted colour, and Retry. */
export function notLoaded(what: string, retry: RetryAction): ElementNode {
  return el("ui-stack", { gap: 1 }, [el("ui-text", { emphasis: "low", size: "small" }, [what]), el("ui-row", {}, [retryButton(retry)])]);
}

/** What {@link notLoadedPage} may add to its empty state. */
export interface NotLoadedPageOptions {
  /** What may help, never the error; left out or empty: none. */
  hint?: string;
  /** More ways out, after Retry. */
  more?: readonly ElementNode[];
  /** The compact empty state (`ui-empty`'s `compact`), for a panel or a card; the full one when left out. */
  compact?: boolean;
}

/** A page or a whole view that could not load: the empty state titled `what`, with Retry. */
export function notLoadedPage(what: string, retry: RetryAction, options: NotLoadedPageOptions = {}): ElementNode {
  const { hint = "", more = [], compact = false } = options;
  return el("ui-empty", { title: what, ...(hint === "" ? {} : { text: hint }), ...(compact ? { compact: true } : {}) }, [retryButton(retry), ...more]);
}

/** How long a write may run before its start is told: most end sooner, and say nothing. */
export const SLOW_MS = 1000;

/** The end of a write whose start {@link tellWrite} may yet tell. */
export interface Telling {
  /** It worked: `text` takes the place of the start's toast, and `true` is answered; `false` when the start was never told (nothing is said). */
  done(text: string): boolean;
  /** It was refused, or the call failed: why, in the place of the start's toast. */
  failed(text: string): void;
}

/** Follows one write: tells `starting` in the toast `id` once it has run for SLOW_MS, and answers how to tell its end. */
export function tellWrite(id: string, starting: string): Telling {
  let begun = false;
  const timer = setTimeout(() => {
    begun = true;
    started(starting, { id });
  }, SLOW_MS);
  return {
    done(text) {
      clearTimeout(timer);
      if (begun) toast(text, { id });
      return begun;
    },
    failed(text) {
      clearTimeout(timer);
      fail(text, { id });
    },
  };
}
