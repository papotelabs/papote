// The Git tab's Review screen (`/w/<ws>/git/…?view=review&kind=…`): under the source the rail's
// pane picked, a summary bar, the tree of the changed files on the left and ONE file's diff on the
// right (as `review.file` gives it, in `ui-diff`, drawn by fileDiff.ts). The tab reads the review
// itself (`review.open`) and keeps the marks (`review.mark`): a file is viewed, not viewed, or
// edited since it was viewed. The person's choices (Unified | Split, Hide whitespace, the list's
// options) are kept for the whole plugin in `viewState` (`OPTIONS_KEY`). Opening a file, marking
// one and filtering draw only the part that changed, so the tree keeps its scroll and the filter
// field its focus. Its sides are read through `side.open`: a commit's blob, the working folder's
// file (a Folder source), or nothing. At compact width the list and the file come one at a time
// (reviewFrame.ts).

import { el, navigate, viewState, type DiffLayout, type ElementNode, type Outcome, type ViewSize } from "@papote/plugin/view";
import type { Review, ReviewFile, ReviewFolded, ReviewOk, ReviewRefused, ReviewRow } from "../shared/review.ts";
import type { Backend } from "./data.ts";
import { failureOf, notLoaded, tell } from "./failures.ts";
import { FileDiff } from "./fileDiff.ts";
import { editorHref, type Place } from "./model.ts";
import { pageHead, type Page } from "./parts.ts";
import { FollowedAddress } from "./reviewAddress.ts";
import { foldedNote } from "./reviewFolded.ts";
import { fileHeader, listNotes, noFile, noFiles, summaryBar } from "./reviewHeader.ts";
import { ReviewFrame } from "./reviewFrame.ts";
import { reconcileRow, recount, sameTarget, type ReviewTarget } from "./reviewModel.ts";
import { reviewSides } from "./reviewSides.ts";
import { MessageFold, commitBody, reviewHead, shownCommit } from "./reviewTitle.ts";
import { ReviewList } from "./reviewTree.ts";
import { DEFAULT_OPTIONS, OPTIONS_KEY, allFolders, allViewed, fileOrder, filterFiles, firstShown, foldersAbove, isViewed, neighbour, nextUnviewed, readOptions, summarize, viewedFolders, type ListFilter, type ReviewOptions } from "./reviewTreeModel.ts";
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
  /** The files whose mark by the key is on its way to the backend. */
  private readonly marking = new Set<string>();
  /** The folded file whose diff the person asked for; it stays loaded while the screen stays on that file. */
  private loaded: string | null = null;
  private options: ReviewOptions = DEFAULT_OPTIONS;
  private optionsRead = false;
  private filter: ListFilter = { text: "", chip: "all" };
  private readonly collapsed = new Set<string>();
  private seeded = false;
  /** The summary, the list and the file, side by side or one at a time (reviewFrame.ts). */
  private readonly frame: ReviewFrame;
  /** The file's diff: the person's choices, its controls and the `ui-diff` (fileDiff.ts). */
  private readonly diff: FileDiff;
  private readonly list: ReviewList;
  /** The address follows the file shown (reviewAddress.ts). */
  private readonly address = new FollowedAddress();
  /** Whether the commit's long message is unfolded (reviewTitle.ts). */
  private readonly message = new MessageFold();
  /** The file a new address asks for, until a load shows it; null: none, the load keeps the file shown. */
  private asked: string | null = null;
  /** Whether the tab shows this screen: once it left, nothing here writes the address. */
  private active = false;

  constructor(host: ReviewHost) {
    this.host = host;
    this.diff = new FileDiff({ size: () => host.size(), redraw: () => this.frame.paintFile(), reread: () => void this.show(this.current), showAll: () => this.hideWhitespace(false) });
    this.list = new ReviewList({
      words: () => host.words(),
      locale: () => host.words().locale,
      files: () => this.files(),
      current: () => this.current,
      options: () => this.options,
      collapsed: () => this.collapsed,
      filter: () => this.filter,
      setFilter: (filter) => this.redrawList(() => { this.filter = filter; }),
      setOptions: (patch) => this.setOptions(patch),
      foldAll: (open) => this.foldAll(open),
      toggleFolder: (key, open) => {
        if (open) this.collapsed.delete(key);
        else this.collapsed.add(key);
        this.list.redraw();
      },
      open: (path) => this.openFromList(path),
      mark: (path, viewed) => void this.mark(path, viewed),
      editor: (path) => navigate({ route: editorHref(path) }),
      act: (action) => this.act(action),
    });
    this.frame = new ReviewFrame({
      words: () => host.words(),
      size: () => host.size(),
      redraw: () => host.redraw(),
      summary: () => this.summaryNode(),
      list: () => this.list.draw(),
      file: () => this.rightNode(),
      forgetFile: () => this.diff.forget(),
      hasFile: () => this.current !== null,
    });
  }

  /** Another folder is looked at: drops the review and the file, and invalidates the reads under way. */
  reset(): void {
    this.loads += 1;
    this.reads += 1;
    this.review = null;
    this.file = null;
    this.current = null;
    this.loaded = null;
    this.seeded = false;
    this.collapsed.clear();
  }

  private target(): ReviewTarget | null {
    return this.place.review ?? null;
  }

  private ok(): ReviewOk | null {
    return this.review?.ok && this.review.value.state === "ok" ? this.review.value : null;
  }

  private files(): readonly ReviewRow[] {
    return this.ok()?.files ?? [];
  }

  /**
   * Reads the review the address names, then the file to show: the one a new address asked for
   * (`told`), else the one shown (Refresh, a notice), else the first not viewed.
   */
  async load(place: Place): Promise<void> {
    const seq = ++this.loads;
    const before = this.place;
    this.place = place;
    this.active = true;
    await this.restoreOptions();
    const target = this.target();
    if (target === null) {
      this.review = null;
      return;
    }
    if (!sameTarget(target, before.review ?? null)) {
      this.review = null;
      this.current = null;
      this.seeded = false;
      this.collapsed.clear();
      this.frame.reset();
    }
    const read = await this.host.backend().reviewOpen(target.source, target.folder, this.asked ?? this.current);
    if (seq !== this.loads) return;
    // A file the address named and the review lacks stays said until the person moves: no read swaps it for
    // another. Looked at once the review is read: the person may have picked a file while it was.
    const missing = this.ok() !== null && this.current !== null && !this.files().some((f) => f.path === this.current) ? this.current : null;
    this.review = read;
    this.file = null;
    const w = this.host.words();
    const why = failureOf(w, read);
    if (why !== null) tell(w, "git-review", w.t("rv.failed", { reason: why }), () => this.host.reload());
    const state = this.ok();
    if (state === null) return;
    if (!this.seeded) {
      this.seeded = true;
      for (const key of viewedFolders(state.files, this.options.compact)) this.collapsed.add(key);
    }
    this.current = firstShown(state.files, fileOrder(state.files, this.options, w.locale), this.asked ?? missing, this.current);
    if (this.asked !== null) this.frame.linked();
    this.asked = null;
    this.follow();
    // The file may sit in a folder seeded as closed: open it, so that the tree has its row selected.
    this.reveal(this.current);
    await this.readFile(++this.reads);
  }

  /** The address takes the file shown, so that a link to any file of this review, the one it first opened on too, is another address. Not once the tab left this screen. */
  private follow(): void {
    const target = this.target();
    if (target !== null && this.active) this.address.want(target, this.current ?? "", this.place.fromHistory === true);
  }

  /**
   * The shell told the tab's address. False when nothing is to be read for it: it is this screen's
   * own write, or names the file it shows (reviewAddress.ts). Any other address of a review is
   * read, on the file it names. An address of another page: what is under way here is dropped, so
   * that no late answer writes this screen's address and brings the person back to it.
   */
  told(place: Place): boolean {
    if (place.view !== "review") {
      this.active = false;
      this.loads += 1;
      this.reads += 1;
      this.asked = null;
      this.address.forget();
      return true;
    }
    const same = this.active && sameTarget(place.review ?? null, this.target());
    // The same review picked in the pane is the person's own: the addresses written next drop `from=history`.
    if (same) this.place = { ...this.place, fromHistory: place.fromHistory === true };
    const heard = this.address.told(same, place.path, this.current ?? "");
    // The address came back to the file shown (Back): a link still being read no longer says which file to open.
    if (heard === "shown") this.asked = null;
    if (heard !== "read") return false;
    this.asked = place.path === "" ? null : place.path;
    return true;
  }

  /** The person chose `path` (the tree, Previous, Next, the next not viewed): it wins over the file of a link still being read. */
  private pick(path: string): void {
    this.asked = null;
    void this.show(path);
  }

  /** A file opened in the tree (a click, Enter): shown, and, one at a time, in the list's place. */
  private openFromList(path: string): void {
    const moved = this.frame.opened();
    this.pick(path);
    if (moved) this.host.redraw();
  }

  /** Reads the file shown; true when the answer changed the file's row (its id or review state). */
  private async readFile(seq: number): Promise<boolean> {
    const target = this.target();
    const path = this.current;
    const row = this.files().find((f) => f.path === path);
    if (target === null || path === null || row === undefined || this.foldedOf(path) !== undefined) return false;
    const loads = this.loads;
    const from = row.from;
    const read = await this.host.backend().reviewFile(target.source, target.folder, path, from, this.diff.whitespace);
    if (seq !== this.reads || loads !== this.loads) return false;
    this.file = read;
    const w = this.host.words();
    const why = failureOf(w, read);
    if (why !== null) tell(w, "git-review-file", w.t("fileFailed", { path, reason: why }), () => { if (this.active && sameTarget(target, this.target()) && this.files().some((f) => f.path === path)) void this.show(path); });
    return reconcileRow(this.ok(), path, read);
  }

  /** Why `path` is shown folded (its diff not read yet), undefined when its diff is to be read. */
  private foldedOf(path: string): ReviewFolded | undefined {
    return this.loaded === path ? undefined : this.files().find((f) => f.path === path)?.folded;
  }

  /** Shows `path` (null: none): the tree's selection and the file's pane change, nothing else is drawn. */
  private async show(path: string | null): Promise<void> {
    const seq = ++this.reads;
    if (path !== this.current) this.loaded = null;
    this.current = path;
    this.follow();
    this.file = null;
    this.reveal(path);
    this.frame.paintFile();
    const changed = await this.readFile(seq);
    if (seq !== this.reads) return;
    if (changed) {
      this.frame.paintSummary();
      this.list.redraw();
    }
    this.frame.paintFile();
  }

  /** Draws the list again; the file's header steps (Previous, Next) follow its order, so they are drawn again when they moved. */
  private redrawList(change: () => void): void {
    const before = this.steps();
    change();
    this.list.redraw();
    if (this.steps() !== before) this.frame.paintFile();
  }

  private steps(): string {
    const order = this.order();
    const at = this.current;
    return at === null ? "" : `${neighbour(order, at, -1)}|${neighbour(order, at, 1)}|${order.includes(at)}`;
  }

  /** Opens the folders above `path`, so that its row shows, and selects it. */
  private reveal(path: string | null): void {
    const opened = path !== null && foldersAbove(path, this.options.compact, this.files()).filter((k) => this.collapsed.delete(k)).length > 0;
    if (opened) this.list.redraw();
    else this.list.select(path);
  }

  // Options ------------------------------------------------------------------------------------

  private async restoreOptions(): Promise<void> {
    if (this.optionsRead) return;
    this.optionsRead = true;
    try {
      this.options = readOptions(await viewState.get(OPTIONS_KEY));
    } catch (e) {
      // Without a store (no workspace) the choices live as long as the view.
      console.warn("git: review options not read", e);
    }
    this.diff.setLayout(this.layout());
    this.applyWhitespace();
  }

  /** Hide whitespace is the whitespace option the diff reads; off, the setting applies until the person first chooses (kept in `whitespaceChosen`). */
  private applyWhitespace(): void {
    this.diff.whitespace = this.options.hideWhitespace ? "ignore-all" : this.options.whitespaceChosen ? "all" : null;
  }

  /** The person's choice of Hide whitespace (the switch, or Show all on a file with no change under it): kept, shown on the switch, and the file read again. */
  private hideWhitespace(hide: boolean): void {
    this.options = { ...this.options, hideWhitespace: hide, whitespaceChosen: true };
    this.applyWhitespace();
    this.keep();
    this.frame.paintSummary();
    void this.show(this.current);
  }

  private keep(): void {
    viewState.set(OPTIONS_KEY, this.options).catch((e: unknown) => { console.warn("git: review options not kept", e); });
  }

  private setOptions(patch: Partial<ReviewOptions>): void {
    this.redrawList(() => { this.options = { ...this.options, ...patch }; });
    this.keep();
  }

  private foldAll(open: boolean): void {
    this.collapsed.clear();
    if (!open) for (const key of allFolders(this.files(), this.options.compact)) this.collapsed.add(key);
    this.list.redraw();
  }

  // Marks and steps ----------------------------------------------------------------------------

  private order(): string[] {
    return fileOrder(filterFiles(this.files(), this.filter, this.options), this.options, this.host.words().locale);
  }

  private act(action: "toggle" | "next"): void {
    const current = this.current;
    const row = this.files().find((f) => f.path === current);
    if (action === "toggle" && row !== undefined) this.toggle(row);
    if (action === "next") this.goTo(nextUnviewed(this.order(), new Map(this.files().map((f) => [f.path, f])), current));
  }

  /**
   * The key's mark: unviewing waits for the backend; viewing moves on to the next file at once,
   * counting the marks still on their way as viewed, so a quick second press marks the next file
   * rather than the same one again. A press on a file whose mark is on its way does nothing.
   */
  private toggle(row: ReviewRow): void {
    if (this.marking.has(row.path)) return;
    if (isViewed(row)) {
      void this.mark(row.path, false);
      return;
    }
    this.marking.add(row.path);
    const pending = new Map(this.files().map((f) => [f.path, this.marking.has(f.path) ? { ...f, review: "reviewed" as const } : f]));
    const next = nextUnviewed(this.order(), pending, row.path);
    if (next !== null) this.pick(next);
    void this.mark(row.path, true).finally(() => this.marking.delete(row.path));
  }

  private goTo(path: string | null): void {
    if (path !== null) this.pick(path);
  }

  /**
   * Marks or unmarks a file: the backend keeps the mark, then the counts and the rows follow its
   * answer. All viewed: the end message.
   */
  private async mark(path: string, viewed: boolean): Promise<void> {
    const target = this.target();
    const review = this.review;
    const state = this.ok();
    const row = state?.files.find((f) => f.path === path);
    if (target === null || state === null || row === undefined) return;
    const done = await this.host.backend().reviewMark(target.source, target.folder, path, viewed, row.id);
    // Another source opened meanwhile: the answer is about the old one.
    if (this.review !== review) return;
    const w = this.host.words();
    // The mark not kept is told in a toast; the row stays as the backend last said it.
    if (!done.ok) tell(w, "git-review-mark", w.t("rv.markFailed", { path, reason: done.reason }));
    else if (done.value.state !== "ok") tell(w, "git-review-mark", w.t("rv.markFailed", { path, reason: done.value.message }));
    else {
      state.counts = recount(state.counts, row.review, done.value.review);
      row.review = done.value.review;
      if (viewed && allViewed(state.files)) {
        this.reads += 1;
        this.current = null;
        this.follow();
        this.file = null;
      }
    }
    this.frame.paintSummary();
    this.reveal(this.current);
    this.list.redraw();
    this.frame.paintFile();
  }

  // Drawing ------------------------------------------------------------------------------------

  /** The page is being redrawn: the nodes drawn before are gone from the tree, so they are no longer written to. */
  forget(): void {
    this.diff.forget();
    this.list.forget();
    this.frame.forget();
  }

  /** The layout of the diff: the remembered choice, Unified until one is made; the width never decides. */
  private layout(): DiffLayout {
    return this.options.layout ?? "inline";
  }

  /** The view's width changed: the diff keeps its layout, but the list and the file sit side by side or come one at a time by the width. */
  resized(): void {
    this.frame.resized();
  }

  draw(): Page {
    const w = this.host.words();
    this.forget();
    const target = this.target();
    if (target === null) return { head: pageHead({ title: w.t("rv.diff.title") }), body: [el("ui-text", {}, [w.t("rv.diff.needSource")])] };
    const head = reviewHead(w, target, this.review, { current: this.current, fromHistory: this.place.fromHistory, reload: () => this.host.reload() });
    return { head, body: [...commitBody(w, shownCommit(this.review, target), this.message), ...this.screen(w)] };
  }

  private screen(w: Words): ElementNode[] {
    const state = this.ok();
    if (state === null || state.files.length === 0) return noFiles(w, this.review, () => this.host.reload());
    return [...listNotes(w, state), ...this.frame.draw()];
  }

  private summaryNode(): ElementNode {
    const state = this.ok();
    if (state === null) return el("ui-stack", { gap: 0 }, []);
    return summaryBar(this.host.words(), summarize(state.files), {
      layout: this.layout(),
      hideWhitespace: this.options.hideWhitespace,
      setLayout: (layout) => {
        this.options = { ...this.options, layout };
        this.diff.setLayout(layout);
        this.keep();
      },
      setHideWhitespace: (hide) => this.hideWhitespace(hide),
    });
  }

  /** The right side: the file's header and its diff, or the end message once every file is viewed. */
  private rightNode(): ElementNode {
    const w = this.host.words();
    const state = this.ok();
    if (state === null) return el("ui-stack", { gap: 2 }, []);
    const row = this.current === null ? undefined : state.files.find((f) => f.path === this.current);
    if (row === undefined) return noFile(w, state, this.current, this.target()?.source);
    const order = this.order();
    const at = order.indexOf(row.path);
    const head = fileHeader(w, row, {
      viewed: isViewed(row),
      hasPrevious: at > 0,
      hasNext: at >= 0 && at < order.length - 1,
      deleted: row.letter.startsWith("D"),
      setViewed: (on) => void this.mark(row.path, on),
      openEditor: () => navigate({ route: editorHref(row.path) }),
      previous: () => this.goTo(neighbour(order, row.path, -1)),
      next: () => this.goTo(neighbour(order, row.path, 1)),
    });
    return el("ui-stack", { gap: 2 }, [head, ...this.body(w, row.path)]);
  }

  private body(w: Words, path: string): ElementNode[] {
    const folded = this.foldedOf(path);
    if (folded !== undefined) return foldedNote(w, folded, () => { this.loaded = path; void this.show(path); });
    if (this.file === null) return [el("ui-spinner", { label: w.t("loading") })];
    // The failure was told in a toast (readFile): here, what is missing.
    if (!this.file.ok || failureOf(w, this.file) !== null) return [notLoaded(w, "missing.diff", () => void this.show(path))];
    const f = this.file.value;
    if (!("a" in f)) return [el("ui-text", { tone: "warning" }, [w.maybe(`rv.state.${f.state}`, f.message)]), el("ui-text", { size: "small" }, [f.message])];
    const instead = this.diff.instead(w, path, f);
    if (instead !== null) return instead;
    const target = this.target();
    // One commit, its left side is its parent, not a merge base.
    const commit = target !== null && (this.place.fromHistory === true || shownCommit(this.review, target) !== null);
    const { a, b } = reviewSides(w, f, target, commit);
    return this.diff.draw(f, a, b);
  }
}
