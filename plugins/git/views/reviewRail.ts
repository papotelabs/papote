// The Review pane once a review is open (review.ts switches to it): Review something else, the
// source's title and `base ← compare`, Refresh, Include uncommitted changes where it applies, the
// progress ("6 of 14 files viewed", its bar, the total +/−, the files edited since viewed), then the
// list of files (reviewTree.ts) with its filter, chips and options. The pane owns the list: its
// filter and options, its folders, and which file it shows selected (the one the address names,
// which the screen in the tab writes). A file opened in it is opened by this window's address; the
// list is told to the screen tagged with its review (reviewShare.ts); the marks come back from the
// backend to every view. The filter and the chip are kept for every review, the folders closed per
// folder and review (kept.ts).

import { el, navigate, refill, send, viewState, type ElementNode } from "@papote/plugin/view";
import type { ReviewMark, ReviewOk } from "../shared/review.ts";
import type { Backend } from "./data.ts";
import { COLLAPSED_MAX, kept, rootId } from "./kept.ts";
import { editorHref, overviewHref } from "./model.ts";
import { listNotes, progressLines } from "./reviewHeader.ts";
import { markAnswered } from "./reviewMarking.ts";
import { staleNote } from "./reviewPaneParts.ts";
import { recount, type ReviewTarget } from "./reviewModel.ts";
import { sameReview, share, tagOf, type MarkedFile, type Shared } from "./reviewShare.ts";
import { ReviewList } from "./reviewTree.ts";
import { DEFAULT_OPTIONS, OPTIONS_KEY, allFolders, foldersAbove, readOptions, summarize, viewedFolders, type ListFilter, type ReviewOptions } from "./reviewTreeModel.ts";
import type { Words } from "./strings.ts";

/** What the pane gives the list. */
export interface RailHost {
  words(): Words;
  backend(): Backend;
  /** The review open, as the pane read it; null while there is none. */
  state(): ReviewOk | null;
  /** The source's own lines (reviewTitle.ts's `sourceLines`) and, when the pair is a conversation's, its Include uncommitted changes. */
  source(): ElementNode[];
  /** One commit the History opened: History goes back to it. */
  commit(): boolean;
  refresh(): void;
  /** Review something else: back to the compare picker. */
  elsewhere(): void;
  /** The pane is narrow (its size class `compact`). */
  compact(): boolean;
  /** The review this window's address names; null when it names none. */
  review(): ReviewTarget | null;
  /** Opens a file of the review in this window's screen (its address). */
  open(path: string): void;
  /** The last read of the review failed: the list shown is the one read before. */
  stale(): boolean;
  /** Reads the review again (Retry, a mark refused because the file changed). */
  reread(): void;
  /** Draws the whole pane again (the list crossed zero files, or its notes changed). */
  rerender(): void;
  mark(path: string, viewed: boolean, id: string): ReturnType<Backend["reviewMark"]>;
}

export class RailReview {
  private readonly host: RailHost;
  private readonly list: ReviewList;
  private options: ReviewOptions = DEFAULT_OPTIONS;
  private readonly collapsed = new Set<string>();
  /** The review whose viewed folders were closed once: another one closes its own. */
  private seeded: string | null = null;
  /** The file the screen shows, as the address names it; null: none. */
  private current: string | null = null;
  private head: ElementNode<"ui-stack"> | null = null;
  private headCount = 0;
  /** What the last draw depended on besides the rows (files or none, the list's notes): a read that changes it draws the pane again. */
  private shape = "";

  constructor(host: RailHost) {
    this.host = host;
    this.list = new ReviewList({
      words: () => host.words(),
      locale: () => host.words().locale,
      files: () => host.state()?.files ?? [],
      current: () => this.current,
      options: () => this.options,
      collapsed: () => this.collapsed,
      filter: () => this.filter,
      compact: () => host.compact(),
      setFilter: (filter) => {
        kept().listFilter.set(filter);
        this.list.redraw();
        this.tell();
      },
      setOptions: (patch) => this.setOptions(patch),
      foldAll: (open) => {
        this.collapsed.clear();
        if (!open) for (const key of allFolders(host.state()?.files ?? [], this.options.compact)) this.collapsed.add(key);
        this.keepFolders();
        this.list.redraw();
      },
      toggleFolder: (key, open) => {
        if (open) this.collapsed.delete(key);
        else this.collapsed.add(key);
        this.keepFolders();
        this.list.redraw();
      },
      open: (path) => this.open(path),
      mark: (path, viewed) => void this.mark(path, viewed),
      editor: (path) => navigate({ route: editorHref(path) }),
    });
  }

  /** The filter and the chip, kept for every review (kept.ts). */
  private get filter(): ListFilter {
    return kept().listFilter.get();
  }

  /** The id of the review open among the kept folders: the folder looked at and the review's key. */
  private foldersId(): string | null {
    const state = this.host.state();
    return state === null ? null : `${rootId()}\n${state.key}`;
  }

  /** Keeps the folders closed of the review open. */
  private keepFolders(): void {
    const id = this.foldersId();
    if (id !== null) kept().reviewFolders.set(id, [...this.collapsed].slice(-COLLAPSED_MAX));
  }

  /** The list's options, as the person kept them for the whole plugin. */
  async restore(): Promise<void> {
    try {
      this.options = readOptions(await viewState.get(OPTIONS_KEY));
    } catch (e) {
      // Without a store (no workspace) the choices live as long as the view.
      console.warn("git: review options not read", e);
    }
  }

  /** Tells the screen the list: its order is the one the screen walks. */
  tell(): void {
    const shown = this.host.review();
    if (shown !== null) share({ kind: "list", review: tagOf(shown), filter: this.filter, options: this.options });
  }

  private setOptions(patch: Partial<ReviewOptions>): void {
    this.options = { ...this.options, ...patch };
    this.list.redraw();
    viewState.set(OPTIONS_KEY, this.options).catch((e: unknown) => { console.warn("git: review options not kept", e); });
    this.tell();
  }

  /** The file the screen shows moved (the address): its folders open and its row is selected, nothing else drawn. */
  setCurrent(path: string | null): void {
    if (path === this.current) return;
    this.current = path;
    this.reveal();
  }

  private reveal(): void {
    const path = this.current;
    const opened = path !== null && foldersAbove(path, this.options.compact, this.host.state()?.files ?? []).filter((k) => this.collapsed.delete(k)).length > 0;
    if (opened) {
      this.keepFolders();
      this.list.redraw();
    } else this.list.select(path);
  }

  /** A file opened from the list (a click, Enter): this window's address names it, so its screen shows it. */
  private open(path: string): void {
    if (this.host.state() === null) return;
    this.current = path;
    this.list.select(path);
    this.host.open(path);
  }

  /** The row menu's mark: the backend keeps it and tells every view; refused because the file changed, the review is read again. */
  private async mark(path: string, viewed: boolean): Promise<void> {
    const state = this.host.state();
    const row = state?.files.find((f) => f.path === path);
    if (state === null || row === undefined) return;
    const done = await this.host.mark(path, viewed, row.id);
    markAnswered(this.host.words(), path, done, {
      kept: (review) => {
        if (this.host.state() === state) this.apply(state, path, review);
      },
      changed: () => this.host.reread(),
    });
  }

  /** The backend kept a mark (the screen's or this pane's): the row, the folders' counts and the progress follow. */
  marked(m: MarkedFile): void {
    const state = this.host.state();
    if (state !== null && state.key === m.key) this.apply(state, m.path, m.review);
  }

  private apply(state: ReviewOk, path: string, review: ReviewMark): void {
    const row = state.files.find((f) => f.path === path);
    if (row === undefined || row.review === review) return;
    state.counts = recount(state.counts, row.review, review);
    row.review = review;
    this.paint();
  }

  /** A screen started, or moved with a filter on, and asks for the list: answered when it shows this window's review. */
  heard(told: Shared): void {
    if (told.kind === "ask" && sameReview(told.review, this.host.review())) this.tell();
  }

  /** The pane's width class changed: the rows are drawn again (their counts come or go). */
  resized(): void {
    this.list.redraw();
  }

  /** `/`: the filter field takes the focus. */
  focusFilter(): void {
    this.list.focusFilter();
  }

  /** The nodes drawn before are gone. */
  forget(): void {
    this.list.forget();
    this.head = null;
  }

  /** What `draw` builds apart from the rows: whether there are files, and what the list's notes say (the counts only while the list is cut). */
  private shapeOf(state: ReviewOk): string {
    const cut = state.truncated ? [state.files.length, state.total] : [];
    return JSON.stringify([state.files.length > 0, state.more, ...cut]);
  }

  /**
   * The review read again (the same source): the progress and the rows follow, the tree keeps its scroll and the filter its focus.
   * When the list crossed zero files or its notes changed, the pane is drawn again: patching cannot add or drop those nodes.
   */
  paint(): void {
    if (this.head === null) return;
    const state = this.host.state();
    if (state !== null && this.shapeOf(state) !== this.shape) {
      this.host.rerender();
      return;
    }
    const nodes = this.headNodes();
    send(...refill(this.head, this.headCount, nodes));
    this.headCount = nodes.length;
    this.list.redraw();
  }

  /** The pane's nodes for the review open. */
  draw(state: ReviewOk): ElementNode[] {
    const w = this.host.words();
    if (this.seeded !== state.key) {
      this.seeded = state.key;
      this.collapsed.clear();
      // The folders the person left closed in this review; else its viewed folders, closed.
      const left = kept().reviewFolders.get(`${rootId()}\n${state.key}`);
      for (const key of left ?? viewedFolders(state.files, this.options.compact)) this.collapsed.add(key);
      // The file shown may sit in a folder seeded as closed.
      if (this.current !== null) for (const key of foldersAbove(this.current, this.options.compact, state.files)) this.collapsed.delete(key);
    }
    this.shape = this.shapeOf(state);
    const nodes = this.headNodes();
    this.headCount = nodes.length;
    this.head = el("ui-stack", { gap: 2 }, nodes);
    if (state.files.length === 0) return [this.head, el("ui-text", { emphasis: "low", size: "small" }, [w.t("rv.none")])];
    return [this.head, ...listNotes(w, state), this.list.draw()];
  }

  private headNodes(): ElementNode[] {
    const w = this.host.words();
    const state = this.host.state();
    const back = el("ui-button", { size: "small", emphasis: "low", icon: "arrow-left" }, [w.t("rv.elsewhere")], { press: () => this.host.elsewhere() });
    const tools: ElementNode[] = [];
    if (this.host.commit()) tools.push(el("ui-icon-button", { icon: "history", label: w.t("rv.commit.history"), size: "small" }, [], { press: () => navigate(overviewHref()) }));
    tools.push(el("ui-icon-button", { icon: "refresh-cw", label: w.t("rv.refresh"), size: "small" }, [], { press: () => this.host.refresh() }));
    const top = el("ui-row", { gap: 1, align: "center", justify: "between" }, [back, el("ui-row", { gap: 1, align: "center" }, tools)]);
    const progress = state === null || state.files.length === 0 ? [] : progressLines(w, summarize(state.files));
    return [top, ...this.host.source(), ...this.staleNodes(), ...progress];
  }

  /** The last read failed: the list is the one read before, said so, with Retry. */
  private staleNodes(): ElementNode[] {
    return this.host.stale() ? [staleNote(this.host.words(), () => this.host.reread())] : [];
  }
}
