// The Review screen's copy of the pane's list (reviewDiff.ts): the filter and options the Review pane
// told, which order Previous, Next, Skip and Viewed, next. The screen asks the pane for it when it
// starts, and, while a filter is on, each time it moves to another file; a pane of the same review
// answers at once with its list (reviewRail.ts). When none answers within ANSWER_MS, the pane was
// closed (a closing view cannot say so: the shell stops hearing it first), and the screen walks all
// the files again, so it never follows a filter nobody sees.

import { DEFAULT_OPTIONS, fileOrder, filterFiles, type ListFilter, type ReviewOptions } from "./reviewTreeModel.ts";
import type { ReviewRow } from "../shared/review.ts";

/** How long a pane has to answer an ask before the screen takes it as closed. */
export const ANSWER_MS = 1_000;

const ALL: ListFilter = { text: "", chip: "all" };
const isAll = (f: ListFilter): boolean => f.text.trim() === "" && f.chip === "all";

export class PaneList {
  private filter: ListFilter = ALL;
  private options: ReviewOptions = DEFAULT_OPTIONS;
  private waiting: ReturnType<typeof setTimeout> | null = null;
  /** The filter went back to all files: what shows the order is drawn again. */
  private readonly dropped: () => void;

  constructor(dropped: () => void) {
    this.dropped = dropped;
  }

  /** The options the person kept for the plugin: the list's until a pane tells its own. */
  kept(options: ReviewOptions): void {
    this.options = options;
  }

  /** The paths of `files` in the list's order. */
  order(files: readonly ReviewRow[], locale: string): string[] {
    return fileOrder(filterFiles(files, this.filter, this.options), this.options, locale);
  }

  /** A pane told its list: it is the one walked, and the ask under way is answered. */
  heard(filter: ListFilter, options: ReviewOptions): void {
    this.stop();
    this.filter = filter;
    this.options = options;
  }

  /**
   * Asks the pane for its list (`send`): always when `always` (the screen starts), else only while a
   * filter is on, which a pane that is gone would leave behind. One ask waits at a time.
   */
  ask(send: () => void, always = false): void {
    if (this.waiting !== null || (!always && isAll(this.filter))) return;
    send();
    if (isAll(this.filter)) return;
    this.waiting = setTimeout(() => {
      this.waiting = null;
      this.filter = ALL;
      this.dropped();
    }, ANSWER_MS);
  }

  /** No answer is waited for any more: one came, or the tab left the screen. */
  stop(): void {
    if (this.waiting !== null) clearTimeout(this.waiting);
    this.waiting = null;
  }
}
