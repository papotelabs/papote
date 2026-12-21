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
import type { Review, ReviewFile, ReviewOk, ReviewRefused, ReviewRow, ReviewSide } from "../shared/review.ts";
import { Backend, inFolder } from "./data.ts";
import { failureOf, notLoaded, tell } from "./failures.ts";
import { FileDiff } from "./fileDiff.ts";
import { withFolder } from "./folder.ts";
import { editorHref, type Place } from "./model.ts";
import { pageHead, type HeadBar, type Page } from "./parts.ts";
import { endState, fileHeader, summaryBar } from "./reviewHeader.ts";
import { recount, sameTarget, type ReviewTarget } from "./reviewModel.ts";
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
  private loads = 0;
  private options: ReviewOptions = DEFAULT_OPTIONS;
  private optionsRead = false;
  private whitespaceTouched = false;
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
    this.diff = new FileDiff({ size: () => host.size(), redraw: () => this.paintRight(), reread: () => void this.show(this.current) });
    this.list = new ReviewList({
      words: () => host.words(),
      locale: () => host.words().locale,
      files: () => this.files(),
      current: () => this.current,
      options: () => this.options,
      collapsed: () => this.collapsed,
      filter: () => this.filter,
      setFilter: (filter) => {
        this.filter = filter;
        this.list.redraw();
      },
      setOptions: (patch) => this.setOptions(patch),
      foldAll: (open) => this.foldAll(open),
      toggleFolder: (key, open) => {
        if (open) this.collapsed.delete(key);
        else this.collapsed.add(key);
        this.list.redraw();
      },
      open: (path) => void this.show(path),
      mark: (path, viewed) => void this.mark(path, viewed, false),
      editor: (path) => navigate({ route: editorHref(path) }),
      act: (action) => this.act(action),
    });
  }

  /** Another folder is looked at: drops the review and the file, and invalidates the reads under way. */
  reset(): void {
    this.loads += 1;
    this.review = null;
    this.file = null;
    this.current = null;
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
    await this.readFile(seq);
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

  private async readFile(seq: number): Promise<void> {
    const target = this.target();
    const path = this.current;
    if (target === null || path === null) return;
    const from = this.files().find((f) => f.path === path)?.from;
    const read = await this.host.backend().reviewFile(target.source, target.folder, path, from, this.diff.whitespace);
    if (seq !== this.loads) return;
    this.file = read;
    const w = this.host.words();
    const why = failureOf(w, read);
    if (why !== null) tell(w, "git-review-file", w.t("fileFailed", { path, reason: why }), () => void this.show(path));
  }

  /** Shows `path` (null: none): the tree's selection and the file's pane change, nothing else is drawn. */
  private async show(path: string | null): Promise<void> {
    const seq = ++this.loads;
    this.current = path;
    this.file = null;
    this.reveal(path);
    this.paintRight();
    await this.readFile(seq);
    if (seq === this.loads) this.paintRight();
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

  /** Hide whitespace is the whitespace option the diff reads; off, the setting applies until the person first chooses. */
  private applyWhitespace(): void {
    this.diff.whitespace = this.options.hideWhitespace ? "ignore-all" : this.whitespaceTouched ? "all" : null;
  }

  private keep(): void {
    viewState.set(OPTIONS_KEY, this.options).catch((e: unknown) => { console.warn("git: review options not kept", e); });
  }

  private setOptions(patch: Partial<ReviewOptions>): void {
    this.options = { ...this.options, ...patch };
    this.keep();
    this.list.redraw();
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
    if (action === "toggle" && row !== undefined) void this.mark(row.path, !isViewed(row), true);
    if (action === "next") this.goTo(nextUnviewed(this.order(), new Map(this.files().map((f) => [f.path, f])), current));
  }

  private goTo(path: string | null): void {
    if (path !== null) void this.show(path);
  }

  /**
   * Marks or unmarks a file: the backend keeps the mark, then the counts and the rows follow its
   * answer. `advance`: after a mark, show the next file not viewed. All viewed: the end message.
   */
  private async mark(path: string, viewed: boolean, advance: boolean): Promise<void> {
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
        this.current = null;
        this.file = null;
      } else if (viewed && advance && this.current === path) {
        const next = nextUnviewed(this.order(), new Map(state.files.map((f) => [f.path, f])), path);
        if (next !== null) {
          this.paintSummary();
          this.list.redraw();
          await this.show(next);
          return;
        }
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
    const head = pageHead(title, [el("ui-text", { emphasis: "low" }, [this.what(w, target)])], bar);
    return { head, body: this.screen(w) };
  }

  /** The source in a line: the pull request, the two branches, or the folder and its base. */
  private what(w: Words, t: ReviewTarget): string {
    const s = t.source;
    if (s.kind === "pr") return w.t("rv.diff.pull", { number: s.number });
    if (s.kind === "branches") return w.t("rv.diff.range", { base: s.base, head: s.head });
    return w.t("rv.diff.folder", { folder: t.folder ?? w.t("rv.folder.main"), base: s.base });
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
      setHideWhitespace: (hide) => {
        this.options = { ...this.options, hideWhitespace: hide };
        this.whitespaceTouched = true;
        this.applyWhitespace();
        this.keep();
        void this.show(this.current);
      },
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
      setViewed: (on) => void this.mark(row.path, on, false),
      openEditor: () => navigate({ route: editorHref(row.path) }),
      previous: () => this.goTo(neighbour(order, row.path, -1)),
      next: () => this.goTo(neighbour(order, row.path, 1)),
    });
    return el("ui-stack", { gap: 2 }, [head, ...this.body(w, row.path)]);
  }

  private body(w: Words, path: string): ElementNode[] {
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
    // A Folder source names its worktree; the others read the folder the tab looks at.
    const named = <T extends Record<string, unknown>>(args: T): T & { folder?: string } => (target?.source.kind === "folder" ? inFolder(args, target.folder) : withFolder(args));
    if (s.ref === "commit" && s.commit !== undefined) return { label, source: "side", args: named({ path: s.path, ref: "commit", commit: s.commit }) };
    if (s.ref === "worktree") return { label, source: "side", args: named({ path: s.path, ref: "worktree" }) };
    return { label: w.t("label.empty"), source: "side", args: named({ path: s.path, ref: "empty" }) };
  }
}
