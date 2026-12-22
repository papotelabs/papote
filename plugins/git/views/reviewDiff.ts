// The Git tab's Review screen (`/w/<ws>/git/…?view=review&kind=…`): under the source the rail's
// pane picked, a summary bar, the tree of the changed files on the left and ONE file's diff on the
// right (as `review.file` gives it, in `ui-diff`, drawn by fileDiff.ts). The tab reads the review
// itself (`review.open`) and keeps the marks (`review.mark`): a file is viewed, not viewed, or
// edited since it was viewed. The person's choices (Unified | Split, Hide whitespace, the list's
// options) are kept for the whole plugin in `viewState` (`OPTIONS_KEY`). Opening a file, marking
// one and filtering draw only the part that changed, so the tree keeps its scroll and the filter
// field its focus. Its sides are read through `side.open`: a commit's blob, the working folder's
// file (a Folder source), or nothing.

import { el, navigate, refill, send, viewState, type DiffLayout, type DiffSide, type ElementNode, type Outcome, type ToolbarItem, type ViewSize } from "@papote/plugin/view";
import type { Review, ReviewFile, ReviewFolded, ReviewOk, ReviewRefused, ReviewRow, ReviewSide } from "../shared/review.ts";
import { Backend, inFolder } from "./data.ts";
import { failureOf, notLoaded, tell } from "./failures.ts";
import { FileDiff } from "./fileDiff.ts";
import { withFolder } from "./folder.ts";
import { editorHref, type Place } from "./model.ts";
import { pageHead, type HeadBar, type Page } from "./parts.ts";
import { foldedNote } from "./reviewFolded.ts";
import { endState, fileHeader, summaryBar } from "./reviewHeader.ts";
import { recount, reviewHref, sameTarget, sourceFolder, type ReviewTarget } from "./reviewModel.ts";
import { pairLine } from "./reviewPair.ts";
import { ReviewList } from "./reviewTree.ts";
import { DEFAULT_OPTIONS, OPTIONS_KEY, allFolders, allViewed, fileOrder, filterFiles, foldersAbove, isViewed, neighbour, nextUnviewed, readOptions, summarize, viewedFolders, type ListFilter, type ReviewOptions } from "./reviewTreeModel.ts";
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
  private summary: ElementNode<"ui-stack"> | null = null;
  private right: ElementNode<"ui-stack"> | null = null;
  /** How the tree and the diff were last drawn; null: not drawn. */
  private drawnDirection: "row" | "column" | null = null;
  /** The file's diff: the person's choices, its controls and the `ui-diff` (fileDiff.ts). */
  private readonly diff: FileDiff;
  private readonly list: ReviewList;

  constructor(host: ReviewHost) {
    this.host = host;
    this.diff = new FileDiff({ size: () => host.size(), redraw: () => this.paintRight(), reread: () => void this.show(this.current), showAll: () => this.hideWhitespace(false) });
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
      open: (path) => void this.show(path),
      mark: (path, viewed) => void this.mark(path, viewed),
      editor: (path) => navigate({ route: editorHref(path) }),
      act: (action) => this.act(action),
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

  /** Reads the review the address names, then the file to show. */
  async load(place: Place): Promise<void> {
    const seq = ++this.loads;
    const before = this.place;
    this.place = place;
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
    }
    const read = await this.host.backend().reviewOpen(target.source, target.folder);
    if (seq !== this.loads) return;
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
    this.current = this.firstFile(state, place.path !== "" && place.path !== before.path ? place.path : null);
    // The file may sit in a folder seeded as closed: open it, so that the tree has its row selected.
    this.reveal(this.current);
    await this.readFile(++this.reads);
  }

  /** The file to show: the one asked, else the one shown while it is still there, else the first not viewed; null when all are viewed. */
  private firstFile(state: ReviewOk, asked: string | null): string | null {
    const has = (p: string | null): p is string => p !== null && state.files.some((f) => f.path === p);
    if (has(asked)) return asked;
    if (has(this.current)) return this.current;
    const byPath = new Map(state.files.map((f) => [f.path, f]));
    const first = nextUnviewed(fileOrder(state.files, this.options, this.host.words().locale), byPath, null);
    return first ?? (allViewed(state.files) ? null : (state.files[0]?.path ?? null));
  }

  /** Reads the file shown; true when the answer changed the file's row (its id or review state). */
  private async readFile(seq: number): Promise<boolean> {
    const target = this.target();
    const path = this.current;
    if (target === null || path === null || this.foldedOf(path) !== undefined) return false;
    const loads = this.loads;
    const from = this.files().find((f) => f.path === path)?.from;
    const read = await this.host.backend().reviewFile(target.source, target.folder, path, from, this.diff.whitespace);
    if (seq !== this.reads || loads !== this.loads) return false;
    this.file = read;
    const w = this.host.words();
    const why = failureOf(w, read);
    if (why !== null) tell(w, "git-review-file", w.t("fileFailed", { path, reason: why }), () => void this.show(path));
    return this.reconcile(path, read);
  }

  /** The file read is what the backend now knows of the row (a Folder review's file can change after `review.open`): the row, the counts follow. */
  private reconcile(path: string, read: Outcome<ReviewFile | ReviewRefused>): boolean {
    const state = this.ok();
    const row = state?.files.find((f) => f.path === path);
    if (state === null || row === undefined || !read.ok || !("a" in read.value)) return false;
    const f = read.value;
    if (row.id === f.id && row.review === f.review) return false;
    if (row.review !== f.review) state.counts = recount(state.counts, row.review, f.review);
    row.id = f.id;
    row.review = f.review;
    return true;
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
    this.file = null;
    this.reveal(path);
    this.paintRight();
    const changed = await this.readFile(seq);
    if (seq !== this.reads) return;
    if (changed) {
      this.paintSummary();
      this.list.redraw();
    }
    this.paintRight();
  }

  /** Draws the list again; the file's header steps (Previous, Next) follow its order, so they are drawn again when they moved. */
  private redrawList(change: () => void): void {
    const before = this.steps();
    change();
    this.list.redraw();
    if (this.steps() !== before) this.paintRight();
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
    this.paintSummary();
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
    if (next !== null) void this.show(next);
    void this.mark(row.path, true).finally(() => this.marking.delete(row.path));
  }

  private goTo(path: string | null): void {
    if (path !== null) void this.show(path);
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
        this.file = null;
      }
    }
    this.paintSummary();
    this.reveal(this.current);
    this.list.redraw();
    this.paintRight();
  }

  // Drawing ------------------------------------------------------------------------------------

  /** The page is being redrawn: the nodes drawn before are gone from the tree, so they are no longer written to. */
  forget(): void {
    this.diff.forget();
    this.list.forget();
    this.summary = null;
    this.right = null;
    this.drawnDirection = null;
  }

  /** The layout of the diff: the remembered choice, Unified until one is made; the width never decides. */
  private layout(): DiffLayout {
    return this.options.layout ?? "inline";
  }

  /** The view's width changed: the diff keeps its layout, but the tree and the diff stack or sit side by side by the width. */
  resized(): void {
    if (this.drawnDirection !== null && this.drawnDirection !== this.direction()) this.host.redraw();
  }

  private direction(): "row" | "column" {
    return this.host.size() === "compact" ? "column" : "row";
  }

  draw(): Page {
    const w = this.host.words();
    this.forget();
    const target = this.target();
    const title = { title: w.t("rv.diff.title") };
    if (target === null) return { head: pageHead(title), body: [el("ui-text", {}, [w.t("rv.diff.needSource")])] };
    const bar: HeadBar = {
      label: w.t("actionsLabel"),
      overflowLabel: w.t("moreActions"),
      items: [{ key: "refresh", label: w.t("refreshLabel"), icon: "refresh-cw", iconOnly: true } satisfies ToolbarItem],
      press: () => this.host.reload(),
    };
    const head = pageHead(title, [this.what(w, target)], bar);
    return { head, body: this.screen(w) };
  }

  /** The pair in a line ("dev ← chat/refactor-queue"); pressing it brings the Review pane, where the pair is changed, to the front. */
  private what(w: Words, t: ReviewTarget): ElementNode {
    const line = pairLine(w, t.source);
    return el("ui-chip", { label: line, size: "small", mono: true }, [], { press: () => navigate(reviewHref(t, this.place.path)) });
  }

  private screen(w: Words): ElementNode[] {
    const review = this.review;
    if (review === null) return [el("ui-spinner", { label: w.t("rv.loading") })];
    // The failure was told in a toast (load): here, what is missing.
    if (!review.ok || failureOf(w, review) !== null) return [notLoaded(w, "missing.review", () => this.host.reload())];
    const state = review.value;
    if (state.state !== "ok") return [el("ui-text", { tone: "warning" }, [w.maybe(`rv.state.${state.state}`, state.message)]), el("ui-text", { size: "small" }, [state.message])];
    if (state.files.length === 0) return [el("ui-text", { emphasis: "low" }, [w.t("rv.none")])];
    const out: ElementNode[] = [];
    if (state.truncated) out.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("rv.truncated", { listed: state.files.length, total: state.total })]));
    this.summary = el("ui-stack", { gap: 0 }, [this.summaryNode(w, state)]);
    this.right = el("ui-stack", { gap: 2 }, [this.rightNode()]);
    const direction = this.direction();
    this.drawnDirection = direction;
    out.push(this.summary, el("ui-splitter", { label: w.t("rv.title"), value: direction === "row" ? 30 : 40, min: 15, max: 70, direction }, [this.list.draw(), this.right]));
    return out;
  }

  private summaryNode(w: Words, state: ReviewOk): ElementNode {
    return summaryBar(w, summarize(state.files), {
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

  private paintSummary(): void {
    const state = this.ok();
    if (this.summary === null || state === null) return;
    send(...refill(this.summary, 1, [this.summaryNode(this.host.words(), state)]));
  }

  private paintRight(): void {
    if (this.right === null) return;
    this.diff.forget();
    send(...refill(this.right, 1, [this.rightNode()]));
  }

  /** The right side: the file's header and its diff, or the end message once every file is viewed. */
  private rightNode(): ElementNode {
    const w = this.host.words();
    const state = this.ok();
    if (state === null) return el("ui-stack", { gap: 2 }, []);
    const row = this.current === null ? undefined : state.files.find((f) => f.path === this.current);
    if (row === undefined) {
      if (this.current === null && allViewed(state.files)) {
        const s = this.target()?.source;
        return endState(w, { summary: summarize(state.files), pull: s?.kind === "pr" && state.pull !== undefined ? { number: s.number, url: state.pull.url } : null });
      }
      return el("ui-text", { emphasis: "low" }, [this.current === null ? w.t("rv.pick") : w.t("rv.diff.notInList", { path: this.current })]);
    }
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
    const a = this.side(f.a, w.t("rv.diff.label.base", { short: (f.a.commit ?? "").slice(0, 7) }), target, w);
    const b = this.side(f.b, f.b.ref === "worktree" ? w.t("rv.diff.label.worktree") : w.t("rv.diff.label.head", { ref: this.headName(target) }), target, w);
    return this.diff.draw(f, a, b);
  }

  private headName(t: ReviewTarget | null): string {
    return t?.source.kind === "branches" ? t.source.head : "";
  }

  /** A side `ui-diff` reads through `side.open`: a commit's blob, the working file, or nothing. */
  private side(s: ReviewSide, label: string, target: ReviewTarget | null, w: Words): DiffSide {
    // A source names its worktree (a Folder source with none: the main checkout); the others read the folder the tab looks at.
    const slug = target === null ? null : sourceFolder(target.source);
    const named = <T extends Record<string, unknown>>(args: T): T & { folder?: string } => (slug !== null ? inFolder(args, slug) : target?.source.kind === "folder" ? args : withFolder(args));
    if (s.ref === "commit" && s.commit !== undefined) return { label, source: "side", args: named({ path: s.path, ref: "commit", commit: s.commit }) };
    if (s.ref === "worktree") return { label, source: "side", args: named({ path: s.path, ref: "worktree" }) };
    return { label: w.t("label.empty"), source: "side", args: named({ path: s.path, ref: "empty" }) };
  }
}
