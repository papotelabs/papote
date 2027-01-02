// What the Review screen (reviewDiff.ts) knows, apart from what it does: the address it shows, the
// review and the file read, the file shown, the reads under way, the marks on their way, and what
// follows from them alone (the target, the rows, whether a file is folded or may be marked, the next
// file not viewed). reviewDiff.ts's `ReviewSection` extends it with the reads, the moves, the marks
// and the drawing.

import type { Outcome, ViewSize } from "@papote/plugin/view";
import type { Review, ReviewFile, ReviewFolded, ReviewOk, ReviewRefused, ReviewRow } from "../shared/review.ts";
import type { Backend } from "./data.ts";
import { foldedLoaded, keepFoldedLoaded } from "./kept.ts";
import type { Place } from "./model.ts";
import type { ReviewTarget } from "./reviewModel.ts";
import { shownCommit } from "./reviewTitle.ts";
import { nextUnviewed } from "./reviewTreeModel.ts";
import type { Words } from "./strings.ts";

/** What the page needs from the tab. */
export interface ReviewHost {
  words(): Words;
  backend(): Backend;
  size(): ViewSize;
  redraw(): void;
  reload(): void;
}

export abstract class ReviewScreenState {
  protected readonly host: ReviewHost;
  protected place: Place = { path: "", side: null };
  protected review: Outcome<Review> | null = null;
  protected file: Outcome<ReviewFile | ReviewRefused> | null = null;
  /** The path of the file shown; null: none (everything viewed, or nothing to review). */
  protected current: string | null = null;
  /** Counts the review loads, and `reads` the file reads: each invalidates only its own kind of answer. */
  protected loads = 0;
  protected reads = 0;
  /** The files whose mark by `v` is on its way to the backend. */
  protected readonly marking = new Set<string>();
  /** The file a new address asks for, until a load shows it; null: none, the load keeps the file shown. */
  protected asked: string | null = null;
  /** Whether the tab shows this screen: once it left, nothing here writes the address nor acts on a key. */
  protected active = false;

  constructor(host: ReviewHost) {
    this.host = host;
  }

  /** The folded file whose diff the person asked for (kept per folder, kept.ts); it stays loaded while the screen stays on that file. */
  protected get loaded(): string | null {
    return foldedLoaded();
  }

  protected set loaded(path: string | null) {
    keepFoldedLoaded(path);
  }

  /** The files in the order the pane's list walks them. */
  protected abstract order(): string[];

  protected target(): ReviewTarget | null {
    return this.place.review ?? null;
  }

  protected ok(): ReviewOk | null {
    return this.review?.ok && this.review.value.state === "ok" ? this.review.value : null;
  }

  protected files(): readonly ReviewRow[] {
    return this.ok()?.files ?? [];
  }

  protected row(path: string | null): ReviewRow | undefined {
    return path === null ? undefined : this.files().find((f) => f.path === path);
  }

  /** Why `path` is shown folded (its diff not read yet), undefined when its diff is to be read. */
  protected foldedOf(path: string): ReviewFolded | undefined {
    return this.loaded === path ? undefined : this.row(path)?.folded;
  }

  /** The next file not viewed after `from` in the list's order, the marks on their way counted as kept. */
  protected nextUnviewed(from: string | null): string | null {
    const pending = new Map(this.files().map((f) => [f.path, this.marking.has(f.path) ? { ...f, review: "reviewed" as const } : f]));
    return nextUnviewed(this.order(), pending, from);
  }

  /**
   * Whether the file shown may be marked: what the screen shows of it is on screen, its diff or what
   * stands in its place (a binary file, a submodule, a diff too large, a folded file's note), the
   * row's id then being the one of what was shown. Not while it is read, nor when it could not be.
   */
  protected markable(): boolean {
    const path = this.current;
    if (path === null || this.row(path) === undefined) return false;
    if (this.foldedOf(path) !== undefined) return true;
    return this.file !== null && this.file.ok && "a" in this.file.value;
  }

  /** One commit, its left side is its parent, not a merge base. */
  protected isCommit(): boolean {
    const target = this.target();
    return target !== null && (this.place.fromHistory === true || shownCommit(this.review, target) !== null);
  }
}
