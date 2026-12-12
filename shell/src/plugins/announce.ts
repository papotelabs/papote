// A view's announcements (`announce`, wiki: Remote rendering): read out in the view's own live
// region, never shown. A view is untrusted, so the text is already cut (protocol.ts) and the pace
// is the shell's: one at most each ANNOUNCE_GAP_MS; one that comes sooner waits for the gap, and a
// newer one replaces it, so a burst says its last word once instead of flooding the reader.

import { createSignal, type Accessor } from "solid-js";
import { ANNOUNCE_GAP_MS } from "@papote/plugin";

/** What the live regions show: the polite one's text and the assertive one's. */
export interface Spoken {
  polite: string;
  assertive: string;
}

export interface AnnouncerDeps {
  now: () => number;
  /** Runs `fn` once after `ms`. */
  later: (fn: () => void, ms: number) => void;
}

/**
 * A no-break space that alternates at the end of each text: the same words said twice in a row
 * still change the region, so the reader says them again.
 */
const MARK = " ";

export class Announcer {
  readonly spoken: Accessor<Spoken>;
  private readonly setSpoken: (s: Spoken) => void;
  private last = -Infinity;
  private waiting: { text: string; assertive: boolean } | null = null;
  private scheduled = false;
  private count = 0;
  private stopped = false;

  constructor(private readonly deps: AnnouncerDeps) {
    const [spoken, setSpoken] = createSignal<Spoken>({ polite: "", assertive: "" });
    this.spoken = spoken;
    this.setSpoken = setSpoken;
  }

  /** The view said `text` (already read by the protocol: one line, not blank, cut). */
  say(text: string, assertive: boolean): void {
    if (this.stopped) return;
    this.waiting = { text, assertive };
    const wait = this.last + ANNOUNCE_GAP_MS - this.deps.now();
    if (wait <= 0) {
      this.flush();
      return;
    }
    if (this.scheduled) return;
    this.scheduled = true;
    this.deps.later(() => {
      this.scheduled = false;
      this.flush();
    }, wait);
  }

  /** The view ended: nothing more is said, and what waits is dropped. */
  stop(): void {
    this.stopped = true;
    this.waiting = null;
  }

  private flush(): void {
    const w = this.waiting;
    if (!w || this.stopped) return;
    this.waiting = null;
    this.last = this.deps.now();
    this.count += 1;
    const text = this.count % 2 === 0 ? w.text + MARK : w.text;
    // Only the region spoken in changes; the other is emptied, so an old line is not read again.
    this.setSpoken(w.assertive ? { polite: "", assertive: text } : { polite: text, assertive: "" });
  }
}
