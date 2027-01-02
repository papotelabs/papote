// The Git tab's Review screen (`/w/<ws>/git/…?view=review&kind=…`): ONE file of the review the
// address names, as `review.file` gives it, in a `ui-diff` that fills the page (fileDiff.ts), under
// its header, the line and above the bar (reviewColumn.ts). The list of files, its filter and options
// are the Review pane's, in the rail (review.ts, reviewRail.ts): the pane tells this screen its list
// (reviewShare.ts, reviewPaneList.ts) and opens a file by moving its window's address, and this
// screen walks the files in the pane's order. The screen reads the review itself (`review.open`) and
// keeps the marks (`review.mark`), which the backend tells every view. A mark is only ever of what
// was on screen: while the file's diff is read, Viewed and `v` do nothing. The address follows the
// file shown (reviewAddress.ts). The diff's choices (Unified | Split, Hide whitespace) are kept for
// the whole plugin (reviewDiffChoices.ts). The keys v, n, j and k are the manifest's commands
// (`shell.command`, scope `git.review`), sent to every view of the plugin.

import { el, navigate, send, setProp, type ElementNode, type Outcome, type ViewSize } from "@papote/plugin/view";
import type { Review, ReviewFile, ReviewFolded, ReviewMark, ReviewOk, ReviewRefused, ReviewRow } from "../shared/review.ts";
import type { Backend } from "./data.ts";
import { failureOf, tell } from "./failures.ts";
import { FileDiff } from "./fileDiff.ts";
import { editorHref, overviewHref, type Place } from "./model.ts";
import type { Page } from "./parts.ts";
import { FollowedAddress } from "./reviewAddress.ts";
import { FileColumn } from "./reviewColumn.ts";
import { DiffChoices } from "./reviewDiffChoices.ts";
import { fileHead, type HeadAction } from "./reviewFile.ts";
import { noFile, noFiles } from "./reviewHeader.ts";
import { type ReviewKey } from "./reviewKeys.ts";
import { markAnswered } from "./reviewMarking.ts";
import { reconcileRow, recount, reviewHref, sameTarget, type ReviewTarget } from "./reviewModel.ts";
import { PaneList } from "./reviewPaneList.ts";
import { PickPage } from "./reviewPick.ts";
import { rowAfterReread } from "./reviewReread.ts";
import { sameReview, share, tagOf, type MarkedFile, type Shared } from "./reviewShare.ts";
import { shownCommit } from "./reviewTitle.ts";
import { allViewed, firstShown, isViewed, neighbour, nextUnviewed } from "./reviewTreeModel.ts";
import type { Words } from "./strings.ts";

/** What the page needs from the tab. */
export interface ReviewHost {
  words(): Words;
  backend(): Backend;
  size(): ViewSize;
  redraw(): void;
  reload(): void;
}

export class ReviewSection {
  private readonly host: ReviewHost;
  private place: Place = { path: "", side: null };
  private review: Outcome<Review> | null = null;
  private file: Outcome<ReviewFile | ReviewRefused> | null = null;
  /** The path of the file shown; null: none (everything viewed, or nothing to review). */
  private current: string | null = null;
  /** Counts the review loads, and `reads` the file reads: each invalidates only its own kind of answer. */
  private loads = 0;
  private reads = 0;
  /** The files whose mark by `v` is on its way to the backend. */
  private readonly marking = new Set<string>();
  /** The folded file whose diff the person asked for; it stays loaded while the screen stays on that file. */
  private loaded: string | null = null;
  /** The pane's list, as it last told it: the order the files are walked in. */
  private readonly list = new PaneList(() => { if (this.active) this.column.paintChrome(); });
  private readonly diff: FileDiff;
  /** The line, the file's part and the bar. */
  private readonly column: FileColumn;
  /** The diff's choices (layout, Hide whitespace), this screen's own. */
  private readonly choices: DiffChoices;
  /** The address follows the file shown (reviewAddress.ts). */
  private readonly address = new FollowedAddress();
  /** The file a new address asks for, until a load shows it; null: none, the load keeps the file shown. */
  private asked: string | null = null;
  /** Whether the tab shows this screen: once it left, nothing here writes the address nor acts on a key. */
  private active = false;
  /** The header's Viewed switch, as last drawn. */
  private viewedSwitch: ElementNode<"ui-switch"> | null = null;
  /** The page while the address names no review (reviewPick.ts). */
  private readonly pickPage: PickPage;

  constructor(host: ReviewHost) {
    this.host = host;
    this.diff = new FileDiff({ size: () => host.size(), redraw: () => this.paintFile(), reread: () => void this.show(this.current), showAll: () => this.hideWhitespace(false) });
    this.choices = new DiffChoices(this.diff);
    this.pickPage = new PickPage({ words: () => host.words(), backend: () => host.backend(), redraw: () => { if (this.active && this.target() === null) host.redraw(); } });
    this.column = new FileColumn({
      words: () => host.words(),
      file: () => this.file,
      current: () => this.current,
      files: () => this.files(),
      target: () => this.target(),
      isCommit: () => this.isCommit(),
      order: () => this.order(),
      folded: (path) => this.foldedOf(path),
      nextUnviewed: (from) => this.nextUnviewed(from),
      markable: () => this.markable(),
      goTo: (path) => this.goTo(path),
      reshow: (path, load) => {
        if (load) this.loaded = path;
        void this.show(path);
      },
      skip: () => this.key("skip"),
      viewedNext: () => this.viewedNext(),
    }, this.diff);
  }

  /** Another folder is looked at: drops the review, the file and the marks on their way, and invalidates the reads under way. */
  reset(): void {
    this.loads += 1;
    this.reads += 1;
    this.review = null;
    this.file = null;
    this.current = null;
    this.loaded = null;
    this.column.newReview();
    this.marking.clear();
    this.pickPage.reset();
  }

  private target(): ReviewTarget | null { return this.place.review ?? null; }

  private ok(): ReviewOk | null {
    return this.review?.ok && this.review.value.state === "ok" ? this.review.value : null;
  }

  private files(): readonly ReviewRow[] {
    return this.ok()?.files ?? [];
  }

  private row(path: string | null): ReviewRow | undefined {
    return path === null ? undefined : this.files().find((f) => f.path === path);
  }

  /**
   * Reads the review the address names, then the file to show: the one a new address asked for (`told`), else the one shown
   * (Refresh, a notice), else the first not viewed. Another review asks the pane for its list. A failed read of the review shown
   * keeps it and its file (told only when `asked`). True when a notice's read repainted in place (`repaintInPlace`).
   */
  async load(place: Place, asked = true): Promise<boolean> {
    const seq = ++this.loads;
    const before = this.place;
    const wasActive = this.active;
    this.place = place;
    this.active = true;
    await this.restoreOptions();
    const target = this.target();
    if (target === null) {
      this.review = null;
      await this.pickPage.load();
      return false;
    }
    const again = sameTarget(target, before.review ?? null);
    if (!again) {
      this.review = null;
      this.current = null;
      this.column.newReview();
      this.askPane(true);
    }
    const kept = this.review?.ok === true;
    const read = await this.host.backend().reviewOpen(target.source, target.folder, this.asked ?? this.current);
    if (seq !== this.loads) return false;
    const w = this.host.words();
    const why = failureOf(w, read);
    if (why !== null && (asked || !again)) tell(w, "git-review", w.t("rv.failed", { reason: why }), () => this.host.reload());
    // A review read before stays as it was, with its file: a notice's timeout does not wipe the diff.
    if (why !== null && kept) return true;
    // A file the address named and the review lacks stays said until the person moves: no read swaps it for
    // another. Looked at once the review is read: the person may have picked a file while it was.
    const missing = this.ok() !== null && this.current !== null && this.row(this.current) === undefined ? this.current : null;
    const old = this.row(this.current);
    // Only a notice repaints in place: Refresh, Retry and an address read the file and draw the page again.
    const drawn = !asked && wasActive && this.column.drawn() && this.ok() !== null;
    this.review = read;
    const state = this.ok();
    const row = rowAfterReread(old, this.row(this.current));
    if (drawn && row !== null && (this.asked === null || this.asked === this.current)) {
      this.asked = null;
      this.follow();
      return this.repaintInPlace(row === "same");
    }
    this.file = null;
    if (state === null) return false;
    this.current = firstShown(state.files, this.order(), this.asked ?? missing, this.current);
    this.asked = null;
    this.follow();
    await this.readFile(++this.reads);
    return false;
  }

  /** The review was read again and the file shown is still listed: the line, the bar and the Viewed switch follow; its diff is read again only when its row changed. */
  private async repaintInPlace(same: boolean): Promise<true> {
    // A diff on screen says nothing of the row's new id: not markable until it is read again.
    const [seq, loads] = [same ? this.reads : ++this.reads, this.loads];
    if (!same) this.file = null;
    this.syncSwitch();
    this.column.paintChrome();
    if (same) return true;
    await this.readFile(seq);
    if (seq === this.reads && loads === this.loads) {
      this.paintFile();
      this.column.paintChrome();
    }
    return true;
  }

  /** The address takes the file shown, so that a link to any file of this review, the one it first opened on too, is another address. Not once the tab left this screen. */
  private follow(): void {
    const target = this.target();
    if (target !== null && this.active) this.address.want(target, this.current ?? "", this.place.fromHistory === true);
  }

  /**
   * The shell told the tab's address. False when nothing is to be read for it: it is this screen's
   * own write, names the file it shows (reviewAddress.ts), or names another file of the review read
   * (a click in this window's Review pane, a link), shown at once. Any other address of a review is
   * read, on the file it names, and kept as the file to open while a load is under way. An address
   * of another page: what is under way here is dropped, so that no late answer writes this screen's
   * address and brings the person back to it.
   */
  told(place: Place): boolean {
    if (place.view !== "review") {
      this.active = false;
      this.loads += 1;
      this.reads += 1;
      this.asked = null;
      this.address.forget();
      this.list.stop();
      return true;
    }
    const same = this.active && sameTarget(place.review ?? null, this.target());
    // The same review picked in the pane is the person's own: the addresses written next drop `from=history`.
    if (same) this.place = { ...this.place, fromHistory: place.fromHistory === true };
    const heard = this.address.told(same, place.path, this.current ?? "");
    // The address came back to the file shown (Back): a link still being read no longer says which file to open.
    if (heard === "shown") this.asked = null;
    if (heard !== "read") return false;
    if (same && place.path !== "" && this.row(place.path) !== undefined) {
      this.pick(place.path);
      return false;
    }
    this.asked = place.path === "" ? null : place.path;
    return true;
  }

  // What the pane tells, and the keys --------------------------------------------------------

  /** A pane told the started reviews' counts (for the page for choosing), or this review's list or Refresh; a message about another review (another window's) is dropped. */
  heard(told: Shared): void {
    if (told.kind === "started") this.pickPage.heard(told.filled);
    if (!sameReview(told.review, this.target())) return;
    if (told.kind === "list") {
      const before = this.order().join("\n");
      this.list.heard(told.filter, told.options);
      if (this.active && this.order().join("\n") !== before) this.column.paintChrome();
    } else if (told.kind === "reload" && this.active) {
      this.host.reload();
    }
  }

  /** The backend kept a mark (this screen's, or the pane's): the row and the counts follow; all viewed, the end screen. */
  marked(m: MarkedFile): void {
    const state = this.ok();
    if (state === null || state.key !== m.key) return;
    this.apply(state, m.path, m.review);
  }

  /** A key of the review (the manifest's commands): only while the tab shows it. */
  key(action: ReviewKey): void {
    if (!this.active || this.ok() === null) return;
    if (action === "viewed") this.viewedNext();
    else if (action === "skip") this.goTo(this.nextUnviewed(this.current));
    else if (action === "next" || action === "previous") this.goTo(neighbour(this.order(), this.current, action === "next" ? 1 : -1));
  }

  /** Asks the pane of this review for its list (reviewPaneList.ts): at a new review, and on a move while a filter is on. */
  private askPane(always = false): void {
    const target = this.target();
    if (target !== null) this.list.ask(() => share({ kind: "ask", review: tagOf(target) }), always);
  }

  // Moving -------------------------------------------------------------------------------------

  /** The person chose `path` (the pane's list, ‹ ›, a key, Skip): it wins over the file of a link still being read. */
  private pick(path: string): void {
    this.asked = null;
    void this.show(path);
  }

  private goTo(path: string | null): void { if (path !== null) this.pick(path); }

  /** Reads the file shown; true when the answer changed the file's row (its id or review state). */
  private async readFile(seq: number): Promise<boolean> {
    const target = this.target();
    const path = this.current;
    const row = this.row(path);
    if (target === null || path === null || row === undefined || this.foldedOf(path) !== undefined) return false;
    const loads = this.loads;
    const read = await this.host.backend().reviewFile(target.source, target.folder, path, row.from, this.diff.whitespace);
    if (seq !== this.reads || loads !== this.loads) return false;
    this.file = read;
    const w = this.host.words();
    const why = failureOf(w, read);
    if (why !== null) tell(w, "git-review-file", w.t("fileFailed", { path, reason: why }), () => { if (this.active && sameTarget(target, this.target()) && this.files().some((f) => f.path === path)) void this.show(path); });
    return reconcileRow(this.ok(), path, read);
  }

  /** Why `path` is shown folded (its diff not read yet), undefined when its diff is to be read. */
  private foldedOf(path: string): ReviewFolded | undefined {
    return this.loaded === path ? undefined : this.row(path)?.folded;
  }

  /** Shows `path` (null: none): another file draws the page again (its header is another), the same one only its diff. */
  private async show(path: string | null): Promise<void> {
    const seq = ++this.reads;
    const moved = path !== this.current;
    if (moved) this.loaded = null;
    this.current = path;
    this.follow();
    this.file = null;
    if (moved && path !== null) this.askPane();
    if (moved) this.host.redraw();
    else this.paintFile();
    await this.readFile(seq);
    if (seq !== this.reads) return;
    this.paintFile();
    this.column.paintChrome();
  }

  private order(): string[] {
    return this.list.order(this.files(), this.host.words().locale);
  }

  /** The next file not viewed after `from` in the list's order, the marks on their way counted as kept. */
  private nextUnviewed(from: string | null): string | null {
    const pending = new Map(this.files().map((f) => [f.path, this.marking.has(f.path) ? { ...f, review: "reviewed" as const } : f]));
    return nextUnviewed(this.order(), pending, from);
  }

  // Marks --------------------------------------------------------------------------------------

  /**
   * Whether the file shown may be marked: what the screen shows of it is on screen, its diff or what
   * stands in its place (a binary file, a submodule, a diff too large, a folded file's note), the
   * row's id then being the one of what was shown. Not while it is read, nor when it could not be.
   */
  private markable(): boolean {
    const path = this.current;
    if (path === null || this.row(path) === undefined) return false;
    if (this.foldedOf(path) !== undefined) return true;
    return this.file !== null && this.file.ok && "a" in this.file.value;
  }

  /**
   * `v` and the main button: the file is marked and the screen moves on to the next not viewed at
   * once, counting the marks still on their way as viewed, so a quick second press marks the next
   * file rather than the same one again. A file viewed already: only the move. A press on a file
   * whose mark is on its way, or whose diff is still being read, does nothing.
   */
  private viewedNext(): void {
    const row = this.row(this.current);
    if (row === undefined || this.marking.has(row.path)) return;
    if (isViewed(row)) {
      this.goTo(this.nextUnviewed(row.path));
      return;
    }
    if (!this.markable()) return;
    this.marking.add(row.path);
    const next = this.nextUnviewed(row.path);
    if (next !== null) this.pick(next);
    void this.mark(row.path, true).finally(() => this.marking.delete(row.path));
  }

  /**
   * Marks or unmarks a file: the backend keeps the mark and tells the views, this one too; a mark not
   * kept is told in a toast, and one refused because the file changed since it was shown reads the
   * review again (reviewMarking.ts), the file staying not viewed.
   */
  private async mark(path: string, viewed: boolean): Promise<void> {
    const target = this.target();
    const state = this.ok();
    const row = this.row(path);
    if (target === null || state === null || row === undefined) return;
    const done = await this.host.backend().reviewMark(target.source, target.folder, path, viewed, row.id);
    markAnswered(this.host.words(), path, done, {
      // The answer is about the review it was asked of: another one opened meanwhile ignores it.
      kept: (review) => { if (this.ok() === state) this.apply(state, path, review); },
      changed: () => {
        this.syncSwitch();
        if (this.active && this.ok() === state) this.host.reload();
      },
    });
  }

  /** The row of `path` is in `review` now (said twice, by the answer and by the notice: the second changes nothing). */
  private apply(state: ReviewOk, path: string, review: ReviewMark): void {
    const row = state.files.find((f) => f.path === path);
    if (row === undefined || row.review === review) return;
    state.counts = recount(state.counts, row.review, review);
    row.review = review;
    // The tab shows another page: the row is kept for the return, nothing is drawn.
    if (!this.active) return;
    if (review === "reviewed" && allViewed(state.files) && this.current !== null) {
      void this.show(null);
      return;
    }
    // No file shown: the page is drawn again (the end message gives way to Open the first file not viewed), the address stays, as a mark made in another view must not move this one.
    if (this.current === null) return this.host.redraw();
    if (path === this.current) this.syncSwitch();
    this.column.paintChrome();
  }

  /** The Viewed switch says the file shown's state, and is on while it may be marked or unmarked. */
  private syncSwitch(): void {
    const row = this.row(this.current);
    if (this.viewedSwitch === null || row === undefined) return;
    send(setProp(this.viewedSwitch, "checked", isViewed(row)), setProp(this.viewedSwitch, "disabled", !isViewed(row) && !this.markable()));
  }

  // Options ------------------------------------------------------------------------------------

  /** The diff's choices, and the list's options until the pane tells its own. */
  private async restoreOptions(): Promise<void> {
    const kept = await this.choices.restore();
    if (kept?.list) this.list.kept(kept.list);
  }

  /** The person's choice of Hide whitespace (the ⋯ menu, or Show all on a file with no change under it): kept, and the page drawn again. */
  private hideWhitespace(hide: boolean): void {
    this.choices.setHideWhitespace(hide);
    this.host.redraw();
    void this.show(this.current);
  }

  // Drawing ------------------------------------------------------------------------------------

  /** The page is being redrawn: the nodes drawn before are gone from the tree, so they are no longer written to. */
  forget(): void {
    this.diff.forget();
    this.column.forget();
    this.viewedSwitch = null;
  }

  draw(): Page {
    const w = this.host.words();
    this.forget();
    const target = this.target();
    if (target === null) return this.pickPage.draw();
    const commit = shownCommit(this.review, target);
    const row = this.row(this.current) ?? null;
    const { head, viewed } = fileHead(w, {
      row,
      title: commit === null ? w.t("rv.diff.title") : w.t("rv.commit.title", { short: commit.short }),
      meta: commit?.subject ?? null,
      viewed: row !== null && isViewed(row),
      markable: this.markable(),
      layout: this.host.size() === "compact" ? this.diff.shown() : this.choices.layout(), compact: this.host.size() === "compact",
      hideWhitespace: this.choices.hideWhitespace,
      history: this.place.fromHistory === true || commit !== null,
    }, {
      setViewed: (on) => {
        // Only what is on screen is marked: the switch is off while the diff is read.
        if (row === null || (on && !this.markable())) this.syncSwitch();
        else void this.mark(row.path, on);
      },
      setLayout: (layout) => this.choices.setLayout(layout),
      press: (key) => this.pressed(key, target),
      menu: (key) => void this.diff.press(key),
    });
    this.diff.placed(head);
    this.viewedSwitch = viewed;
    const state = this.ok();
    const padded = (nodes: ElementNode[]): Page => ({ head, body: [el("ui-stack", { gap: 3, pad: 3 }, nodes)], flush: true });
    if (state === null || state.files.length === 0) return padded(noFiles(w, this.review, () => this.host.reload()));
    if (row === null) {
      const first = this.nextUnviewed(null);
      return padded([noFile(w, state, this.current, target.source, first === null ? null : () => this.pick(first))]);
    }
    // The line, the file and the bar are the body's three nodes: the page tells where it put them.
    return { head, body: this.column.nodes(row), flush: true, placed: (parent, end) => this.column.placed(parent, end) };
  }

  private pressed(key: HeadAction, target: ReviewTarget): void {
    if (key === "history") navigate(overviewHref());
    else if (key === "files") navigate(reviewHref(target, this.current ?? "", this.place.fromHistory === true));
    else if (key === "whitespace") this.hideWhitespace(!this.choices.hideWhitespace);
    else if (key === "editor" && this.current !== null) navigate({ route: editorHref(this.current) });
    else if (key === "refresh") this.host.reload();
  }

  /** The diff, or what stands in its place, again; the Viewed switch follows whether the file may now be marked. */
  private paintFile(): void {
    this.column.paintFile();
    this.syncSwitch();
  }

  /** One commit, its left side is its parent, not a merge base. */
  private isCommit(): boolean {
    const target = this.target();
    return target !== null && (this.place.fromHistory === true || shownCommit(this.review, target) !== null);
  }
}
