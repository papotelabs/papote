// The Review screen's address follows the file it shows (`/w/<ws>/git/<path>?view=review&…`), so
// that a link to a file of the review is always another address than the one the screen is on: the
// shell drops a navigation to the address it already has, and a card's See diff pressed a second
// time, after the person moved to another file, would otherwise do nothing. The screen writes the
// address itself (`replace`, so Back skips these steps), and the shell tells it back as the tab's
// context, as it tells a link the person followed. Nothing is read again for an address that names
// the file shown, nor for the screen's own write of a file it has left since; any other address is
// read, a doubtful one too.
//
// The shell also drops, without a word, a view's navigations above 10 a second. So one write is
// under way at a time (the latest file shown is written once it is told back), `MOST` a second at
// most, and a write not told back within `LOST_MS` is taken as dropped: it no longer hides a link
// to that file.

import { navigate } from "@papote/plugin/view";
import { pathSegments, reviewQuery, type ReviewTarget } from "./reviewModel.ts";

/** A write the shell has not told back after this long was dropped. */
export const LOST_MS = 2_000;
/** The writes sent in a second, at most: half the shell's 10, which the tab's other navigations share. */
export const MOST = 5;
const SECOND = 1_000;

export class FollowedAddress {
  /** The file the address names, as the shell last told it (`""`: the review's list). */
  private at = "";
  /** The write under way: sent, and not told back yet. */
  private flying: { path: string; since: number } | null = null;
  /** What to write once the write under way is back: the latest file shown. */
  private next: { target: ReviewTarget; path: string } | null = null;
  /** When the last writes were sent. */
  private stamps: number[] = [];
  private timer: ReturnType<typeof setTimeout> | null = null;

  /** The screen shows `path` (`""`: no file) of the review of `target`: the address is to name it. */
  want(target: ReviewTarget, path: string): void {
    this.next = { target, path };
    this.pump();
  }

  /**
   * The shell told the address: it names `path`; `same`: in the review the screen shows, which is
   * on the file `shown`. True when nothing is to be read for it.
   */
  told(same: boolean, path: string, shown: string): boolean {
    const ours = same && this.flying?.path === path && !this.lost();
    if (!same) this.forget();
    else if (ours) this.flying = null;
    this.at = path;
    if (!same) return false;
    // The screen's own write of a file it has left since: the latest one is written after it.
    const passed = ours && this.next !== null && this.next.path !== path;
    if (path !== shown && !passed) {
      // A link to another file, or a doubt: it is read, and the address stays the link's until the screen shows a file.
      this.next = null;
      return false;
    }
    this.pump();
    return true;
  }

  /** Nothing written counts any more and nothing waits to be: the screen was left, or shows another review. */
  forget(): void {
    this.flying = null;
    this.next = null;
    if (this.timer !== null) clearTimeout(this.timer);
    this.timer = null;
  }

  /** Whether the write under way was dropped: not told back in time. */
  private lost(): boolean {
    return this.flying !== null && Date.now() - this.flying.since >= LOST_MS;
  }

  /** Sends what waits to be written, when it may go. */
  private pump(): void {
    if (this.lost()) this.flying = null;
    const next = this.next;
    if (next === null || this.flying !== null) return;
    if (next.path === this.at) {
      // The address names it already: the shell would drop that navigation.
      this.next = null;
      return;
    }
    const now = Date.now();
    this.stamps = this.stamps.filter((sent) => now - sent < SECOND);
    if (this.stamps.length >= MOST) {
      // Too many in a second: the latest file is written when the oldest write is a second old.
      this.timer ??= setTimeout(() => {
        this.timer = null;
        this.pump();
      }, (this.stamps[0] ?? now) + SECOND - now);
      return;
    }
    this.next = null;
    this.flying = { path: next.path, since: now };
    this.stamps.push(now);
    navigate({ path: pathSegments(next.path), query: reviewQuery(next.target), replace: true });
  }
}
