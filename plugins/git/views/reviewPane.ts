// The Review panel (wiki: Git plugin › The tab and the panes); review.ts starts it. While no review is
// open it is the list for choosing one (reviewChooser.ts), whose Compare two branches… opens the
// two-sided picker (reviewPicker.ts); a pick opens the review in the tab (`?view=review`,
// reviewDiff.ts) and the pane is its list (reviewRail.ts) until Review something else. Shown while
// the tab is elsewhere in Git, it moves the tab to its page for choosing (reviewPick.ts). The review
// is read again on Refresh, a notice, a return to it and `onFocus` (debounced), never while only the
// chooser shows; the chooser reads its own parts again each time it is shown. The last source picked
// is kept in `viewState`; the chooser or the picker left open, a pair left half filled and a commit's
// message unfolded are kept too (kept.ts).

import { ROOT_ID, el, insert, navigate, remove, send, viewState, type ElementNode, type MutationRecord, type ViewSize } from "@papote/plugin/view";
import type { Review, ReviewOk } from "../shared/review.ts";
import { Backend, type Outcome } from "./data.ts";
import { failureOf, tell } from "./failures.ts";
import { kept, type PaneMode } from "./kept.ts";
import type { Opening } from "./reviewChoose.ts";
import { Chooser } from "./reviewChooser.ts";
import { FROM_HISTORY, SOURCE_KEY, defaultBase, pickHref, readKept, readTarget, reviewHref, routeOf, sameTarget, type ReviewTarget } from "./reviewModel.ts";
import { applyPick, pairOf, sourceOf, withUncommitted, type Pair, type Side } from "./reviewPair.ts";
import { backButton, headNodes, pickerView, unlistedNode } from "./reviewPaneParts.ts";
import { RailReview } from "./reviewRail.ts";
import { readMarked, readShared, share, tagOf } from "./reviewShare.ts";
import { PaneSources } from "./reviewSources.ts";
import { MessageFold, shownCommit } from "./reviewTitle.ts";
import { words, type Words } from "./strings.ts";

/** Focus events closer than this refresh the review once. */
const FOCUS_DEBOUNCE_MS = 300;

export class ReviewPane {
  private w: Words;
  private backend: Backend;
  private pair: Pair = { base: "", compare: null };
  /** The conversation's base was not recorded: the base shown is a guess, and the pane says so. */
  private guessed = false;
  /** The branches, worktrees and pull requests listed (reviewSources.ts). */
  private readonly src: PaneSources;
  private size: ViewSize;
  private review: Outcome<Review> | "loading" | null = null;
  /** The last read of the review open failed: the list shows the one read before, said not refreshed. */
  private stale = false;
  private opened: ReviewTarget | null = null;
  private current: { target: ReviewTarget | null; path: string } = { target: null, path: "" };
  /** The pair came from the address (`adopt`): the kept choice does not replace it. */
  private adopted = false;
  /** The pair is a commit the History opened (`adopt` without keeping it): Open review keeps `from=history`. */
  private fromHistory = false;
  /** `start` reached its read of the review: from then on a pair taken from the address is read at once. */
  private started = false;
  /** Review something else: the chooser is shown over the review open; Compare two branches…: the two-sided picker in its place. */
  private choosing = false;
  private comparing = false;
  /** The list of the review open (reviewRail.ts), and whether the pane last drew it. */
  private readonly rail: RailReview;
  private railDrawn = false;
  /** The list for choosing (reviewChooser.ts), whether the pane last drew it, and with what by it (`unlistedShape`). */
  private readonly chooser: Chooser;
  private chooserDrawn = false;
  private chooserShape: "none" | "above" | "instead" = "none";
  /** Whether a commit's long message is unfolded, while the same commit stays. */
  private readonly fold = new MessageFold(kept().message);
  private root: ElementNode<"ui-stack"> | null = null;
  private asked = 0;
  private focusTimer: ReturnType<typeof setTimeout> | null = null;
  reading = 0;

  constructor(locale: string, size: ViewSize) {
    this.w = words(locale);
    this.size = size;
    this.backend = new Backend(this.w.t("answerUnreadable"));
    this.rail = new RailReview({
      words: () => this.w,
      backend: () => this.backend,
      state: () => this.reviewOk(),
      source: () => headNodes(this.w, { target: this.opened, review: this.review, pair: this.pair, sources: this.src, fromHistory: this.fromHistory, fold: this.fold, guessed: this.guessed }, (on) => this.setUncommitted(on)),
      commit: () => this.fromHistory || (this.opened !== null && this.review !== "loading" && shownCommit(this.review, this.opened) !== null),
      refresh: () => void this.refresh(),
      elsewhere: () => {
        this.choosing = true;
        this.comparing = false;
        this.render();
      },
      compact: () => this.size === "compact",
      review: () => this.current.target,
      open: (path) => this.openFile(path),
      stale: () => this.stale,
      reread: () => void this.load(true),
      rerender: () => this.render(),
      mark: (path, viewed, id) => {
        const target = this.opened;
        return target === null ? Promise.resolve({ ok: false as const, reason: "" }) : this.backend.reviewMark(target.source, target.folder, path, viewed, id);
      },
    });
    this.src = new PaneSources({ words: () => this.w, backend: () => this.backend, repaint: () => this.repaint() });
    this.chooser = new Chooser({ words: () => this.w, backend: () => this.backend, sources: this.src, open: (opening) => this.choose(opening), refresh: () => void this.refresh() });
  }

  setLocale(locale: string): void {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
    this.render();
  }

  setSize(size: ViewSize): void {
    if (size === this.size) return;
    this.size = size;
    if (this.railDrawn) this.rail.resized();
  }

  readonly fingerprint: string | null = null;

  /** Whether the pane is the list of the review the tab shows: its address names the pair read, and Review something else was not pressed. */
  private inReview(): boolean {
    return !this.choosing && this.current.target !== null && sameTarget(this.current.target, this.opened);
  }

  /** Whether the chooser is what the pane shows (or would, the branches read): no review named, or Review something else, and not the picker. */
  private showsChooser(): boolean {
    return !this.comparing && (this.current.target === null || this.choosing);
  }

  private reviewOk(): ReviewOk | null {
    const r = this.review;
    return r !== null && r !== "loading" && r.ok && r.value.state === "ok" ? r.value : null;
  }

  /** What the screen in the tab told (reviewShare.ts): its page for choosing asks for the started reviews' counts. */
  shared(data: unknown): void {
    const told = readShared(data);
    if (told?.kind === "askStarted") this.chooser.tell();
    else if (told !== null) this.rail.heard(told);
  }

  /** The backend kept a mark. */
  marked(data: unknown): void {
    const m = readMarked(data);
    if (m !== null) this.rail.marked(m);
  }

  /** `/` over the review or the chooser: its filter takes the focus. */
  keyFilter(): void {
    if (this.inReview() && this.railDrawn) this.rail.focusFilter();
    else if (this.chooserDrawn) this.chooser.focusFilter();
  }

  /** The kept source, then everything the pane shows (`readAll`). */
  async start(): Promise<void> {
    // The chooser or the picker as the person left it open (kept.ts, read before the view started).
    const mode = kept().paneMode.get();
    if (mode === "comparing") this.comparing = true;
    else if (mode === "choosing" && this.current.target !== null) this.choosing = true;
    this.mount();
    await Promise.all([this.restore(), this.rail.restore()]);
    // A pair left half filled in the picker is newer than the last full one (a full pick clears it).
    const half = kept().halfPair.get();
    if (half !== null && !this.adopted) this.pair = half;
    // A screen already open hears the list it walks; a screen started later asks for it.
    if (this.current.target !== null) this.rail.tell();
    await this.readAll(false);
  }

  /**
   * Everything the pane shows, cheapest first: the backend answers one call at a time, each with 15 s
   * from when it is sent. The started reviews while the chooser shows; the branches and the
   * worktrees; the review the pair names; the main checkout and the started reviews' counts while
   * the chooser shows; the pull requests last, as they ask GitHub, but first when the pair is one
   * and shown. `asked`: the person asked (Refresh), and a failure is told in a toast.
   */
  private async readAll(asked: boolean): Promise<void> {
    const choosing = this.showsChooser();
    const pullsFirst = !choosing && this.pair.compare?.kind === "pr";
    if (choosing) await this.chooser.readStarted();
    await Promise.all([pullsFirst ? this.src.loadPulls(asked) : Promise.resolve(), this.src.readLists()]);
    this.defaults();
    this.started = true;
    await this.load(asked);
    if (choosing) {
      await this.chooser.readMain();
      await this.chooser.fill();
    }
    if (!pullsFirst) await this.src.loadPulls(asked);
  }

  private async restore(): Promise<void> {
    try {
      const kept = readKept(await viewState.get(SOURCE_KEY));
      if (kept !== null && !this.adopted) this.pair = pairOf(kept.source);
    } catch (e) {
      // Without a store (no workspace) the choice lives as long as the view.
      console.warn("git: review source not read", e);
    }
  }

  /** The base a pair starts from, once the branches are known. */
  private defaults(): void {
    const branches = this.src.branches;
    if (branches !== null && this.pair.base === "" && this.pair.compare?.kind !== "pr") this.pair = { ...this.pair, base: defaultBase(branches) };
  }

  /** Draws what changed: the list of the review open in place (its tree keeps its scroll, its filter the focus), the chooser's parts in theirs, else the whole pane. */
  private repaint(): void {
    if (this.inReview() && this.railDrawn && this.reviewOk() !== null) this.rail.paint();
    else if (this.chooserDrawn && this.unlistedShape() === this.chooserShape) this.chooser.paint();
    else this.render();
  }

  /** What the pair names, or null while a side is missing. */
  private target(): ReviewTarget | null {
    const source = sourceOf(this.pair);
    return source === null ? null : { source, folder: null };
  }

  /**
   * Opens the review of the pair, asking the backend; a failure is told in a toast when the person
   * `asked` (a pick, Refresh, Retry), and always said in the pane. Not while only the chooser shows:
   * the review is read when it is shown again (Back to the review, an address naming it).
   */
  async load(asked = false): Promise<void> {
    const seq = ++this.asked;
    if (this.showsChooser()) {
      // No review named: none is open, and the address naming one again reads it.
      if (this.current.target === null) {
        this.opened = null;
        this.review = null;
        this.stale = false;
      }
      return;
    }
    const target = this.target();
    if (target === null) {
      const had = this.opened !== null || this.review !== null;
      this.opened = null;
      this.review = null;
      this.stale = false;
      if (had) this.render();
      else this.repaint();
      return;
    }
    // The tree stays while it is read again for the same source: rows do not blink away.
    const same = sameTarget(this.opened, target) && this.review !== null;
    if (!same) this.review = "loading";
    this.opened = target;
    if (!same) this.render();
    this.reading += 1;
    const read = await this.backend.reviewOpen(target.source, target.folder).finally(() => (this.reading -= 1));
    if (seq !== this.asked) return;
    const before = this.reviewOk();
    const why = failureOf(this.w, read);
    if (why !== null && asked) tell(this.w, "git-review", this.w.t("rv.failed", { reason: why }), () => void this.load(true));
    // The same review read again that failed keeps the list read before, said not refreshed, with Retry.
    this.stale = why !== null && same && before !== null;
    if (!this.stale) this.review = read;
    // The same review read again keeps its list drawn, its tree's scroll and its filter's focus.
    if (same && before !== null) this.repaint();
    else this.render();
  }

  /** The pane came back in front: the review is opened again, once for focuses closer than FOCUS_DEBOUNCE_MS. */
  refocus(): void {
    if (this.focusTimer !== null) clearTimeout(this.focusTimer);
    this.focusTimer = setTimeout(() => {
      this.focusTimer = null;
      if (this.opened !== null) void this.load();
    }, FOCUS_DEBOUNCE_MS);
  }

  private keep(target: ReviewTarget): void {
    viewState.set(SOURCE_KEY, target).catch((e: unknown) => { console.warn("git: review source not kept", e); });
  }

  /** The person picked something: keeps the source and reads its review, which the tab shows. */
  private picked(): void {
    const target = this.target();
    this.fromHistory = false;
    if (target !== null) {
      this.keep(target);
      // The tab shows the review: it is not "coming back" to it, so this does not read it twice.
      this.current = { target, path: "" };
      navigate(reviewHref(target));
    }
    void this.load(true);
  }

  private setUncommitted(on: boolean): void {
    this.pair = withUncommitted(this.pair, on);
    this.picked();
  }

  private pick(side: Side, value: string): void {
    const picked = applyPick(this.pair, side, value, this.src.lists());
    if (picked === null) return;
    this.pair = picked.pair;
    this.guessed = picked.guessed;
    // Half filled, it is kept as it is; whole, it is `review.source` (`picked`).
    kept().halfPair.set(this.target() === null ? this.pair : null);
    this.picked();
  }

  /** A row of the chooser: its review opens at once, or Compare two branches… shows the picker (the kept pair read for it). */
  private choose(opening: Opening): void {
    if (opening.kind === "compare") {
      this.comparing = true;
      if (this.opened === null && this.target() !== null) void this.load();
      else this.render();
      return;
    }
    this.pair = pairOf(opening.source);
    kept().halfPair.clear();
    this.guessed = opening.guessed;
    this.choosing = false;
    this.comparing = false;
    // The review the tab shows already is read again in place: the pane is its list from now.
    if (sameTarget(this.target(), this.opened)) this.render();
    this.picked();
  }

  /** The work area moved: the file it shows, a return to the review, another pair an address names (a card's See diff), taken. */
  setRoute(context: Record<string, unknown>): void {
    const { route, query } = routeOf(context);
    const inReview = route.tab === "git" && query.view === "review";
    const target = inReview ? readTarget(query) : null;
    const path = target !== null && Array.isArray(route.path) ? route.path.filter((s): s is string => typeof s === "string").join("/") : "";
    const returned = target !== null && this.current.target === null;
    const was = this.inReview();
    const before = this.current.target;
    this.current = { target, path };
    // No review named: the chooser shows anyway, and a review named next is the pane's list.
    if (target === null) this.choosing = false;
    // Another review in this window: its screen hears this pane's list (it may have asked before the pane moved).
    if (target !== null && !sameTarget(target, before)) this.rail.tell();
    this.rail.setCurrent(path === "" ? null : path);
    const fromHistory = query.from === FROM_HISTORY;
    if (target !== null && !sameTarget(target, this.target())) {
      this.adopt(target, !fromHistory);
      return;
    }
    // The same pair, its mark changed: a link without it makes the commit the person's pick.
    if (target !== null && fromHistory !== this.fromHistory) {
      this.fromHistory = fromHistory;
      if (!fromHistory) this.keep(target);
    }
    // Back to the kept pair (Continue, See diff, Back): its review is read, not read while the chooser showed.
    if (returned && this.started) void this.load();
    // Still no review: the chooser stays as drawn, its filter's focus kept.
    else if (target === null && before === null && this.chooserDrawn) return;
    // Another file of the review open: the list selected it already, nothing else is drawn.
    else if (!(was && this.inReview() && this.railDrawn)) this.render();
  }

  /** Shown while the tab is elsewhere in Git (the overview, a file's diff), the pane in use moves the tab to its page for choosing. */
  claim(context: Record<string, unknown>): void {
    const { route, query } = routeOf(context);
    if (route.tab === "git" && query.view !== "review") navigate({ route: pickHref(), replace: true });
  }

  /** Takes the pair the address names and reads its review; kept as the last choice unless `keep` is false (a commit the History opened). */
  private adopt(target: ReviewTarget, keep: boolean): void {
    this.pair = pairOf(target.source);
    if (keep) kept().halfPair.clear();
    this.guessed = false;
    this.adopted = true;
    this.choosing = false;
    this.comparing = false;
    this.fromHistory = !keep;
    if (keep) this.keep(target);
    if (this.started) void this.load();
    else this.render();
  }

  // Drawing ------------------------------------------------------------------------------------

  private mount(): void {
    this.root = this.rootNode();
    send(insert(ROOT_ID, 0, this.root));
  }

  /** Draws the whole pane; the chooser shown again reads its parts again (marks made since, a commit, another folder). */
  render(): void {
    if (this.root === null) return;
    const was = this.chooserDrawn;
    const out: MutationRecord[] = [remove(ROOT_ID, 0)];
    this.root = this.rootNode();
    out.push(insert(ROOT_ID, 0, this.root));
    send(...out);
    if (!was && this.chooserDrawn) void this.chooser.reread();
  }

  /** The pane: the review's list, the two-sided picker (Compare two branches…, or a review that could not be read), or the chooser. */
  private rootNode(): ElementNode<"ui-stack"> {
    const w = this.w;
    // Whether the chooser or the picker is open in place of the list: kept, to come back so.
    const mode: PaneMode = this.comparing ? "comparing" : this.choosing ? "choosing" : "none";
    if (kept().paneMode.get() !== mode) kept().paneMode.set(mode);
    this.rail.forget();
    this.chooser.forget();
    const state = this.inReview() ? this.reviewOk() : null;
    this.railDrawn = state !== null;
    this.chooserDrawn = false;
    if (state !== null) return el("ui-stack", { gap: 2, pad: 2, scope: "git.review" }, this.rail.draw(state));
    const named = this.current.target !== null && !this.choosing;
    // The review the address names, still being read (or not yet: the pane is starting).
    if (named && (this.review === "loading" || !this.inReview())) return el("ui-stack", { gap: 2, pad: 2 }, [el("ui-spinner", { label: w.t("rv.loading") })]);
    if (!named && !this.comparing) return this.chooserNode();
    return pickerView(w, { sources: this.src, pair: this.pair, guessed: this.guessed, review: this.review, above: this.backToReview() }, {
      back: () => {
        this.comparing = false;
        if (this.current.target !== null) this.choosing = true;
        this.render();
      },
      refresh: () => void this.refresh(),
      pick: (side, value) => this.pick(side, value),
      setUncommitted: (on) => this.setUncommitted(on),
      retry: () => void this.load(true),
      open: () => this.openTab(),
    });
  }

  /** What the branches' read puts by the chooser: nothing, Branches not loaded above it (Retry), or what the folder is, in its place. */
  private unlistedShape(): "none" | "above" | "instead" {
    const read = this.src.branchesRead;
    if (this.src.branches !== null || read === null) return "none";
    return read.ok && failureOf(this.w, read) === null ? "instead" : "above";
  }

  /** The chooser, with what the branches' read puts by it; a change of that draws the pane again (`repaint`). */
  private chooserNode(): ElementNode<"ui-stack"> {
    const read = this.src.branchesRead;
    this.chooserShape = this.unlistedShape();
    const unlisted = this.chooserShape === "none" || read === null ? [] : [unlistedNode(this.w, read, () => void this.refresh())];
    if (this.chooserShape === "instead") return el("ui-stack", { gap: 2, pad: 2 }, unlisted);
    this.chooserDrawn = true;
    return el("ui-stack", { gap: 2, pad: 2, ...(this.current.target === null ? { scope: "git.review" } : {}) }, [...this.backToReview(), ...unlisted, ...this.chooser.draw()]);
  }

  /** Review something else was pressed while the tab shows a review: the way back to its list, read again (no notice reads it while the chooser shows). */
  private backToReview(): ElementNode[] {
    if (!this.choosing || this.current.target === null) return [];
    return [backButton(this.w, "rv.backToReview", () => {
      this.choosing = false;
      this.comparing = false;
      this.render();
      void this.load();
    })];
  }

  /** Refresh: everything the pane shows, read again (`readAll`); the screen in this window's tab reads its review again too. */
  private async refresh(): Promise<void> {
    const shown = this.current.target;
    if (this.inReview() && shown !== null) share({ kind: "reload", review: tagOf(shown) });
    await this.readAll(true);
  }

  /**
   * The repository moved outside the pane (`whole`: its files, repoWatch.ts; else a notice of Git's
   * other views): the branches and worktrees are read again when its files moved or they were not
   * listed (not a repository yet, say), then the review open, then the chooser's rows when it shows.
   * Nothing that reaches GitHub: not the pull requests, nor a pull request's review, whose read
   * fetches its commits (and writes `FETCH_HEAD`, which the watch would hear again).
   */
  async follow(whole: boolean): Promise<void> {
    const listed = this.src.branchesRead?.ok === true && this.src.branchesRead.value.state === "ok";
    if (whole || !listed) {
      this.reading += 1;
      await this.src.readLists().finally(() => (this.reading -= 1));
      this.defaults();
    }
    if (this.showsChooser() || this.target()?.source.kind !== "pr") await this.load();
    else this.repaint();
    // The chooser is drawn again as its lists are now (the branches listed, say), then its rows read again.
    if (!this.showsChooser()) return;
    this.repaint();
    if (whole && this.chooserDrawn) await this.chooser.reread();
  }

  /** Another folder is looked at: the chooser drops what it read (its late answers too) and reads again, when shown; the review open is read again. */
  async moved(): Promise<void> {
    this.chooser.reset();
    await this.load();
    if (this.chooserDrawn) await this.chooser.reread();
  }

  /** A file opened in the list (a click, Enter): this window's address names it, and the screen beside shows it. No other window hears it. */
  private openFile(path: string): void {
    const shown = this.current.target;
    if (shown !== null) navigate({ route: reviewHref(shown, path, this.fromHistory), replace: true });
  }

  /** Shows the review in the tab, the pane being its list again. */
  private openTab(): void {
    if (this.opened === null) return;
    this.choosing = false;
    this.comparing = false;
    navigate(reviewHref(this.opened, "", this.fromHistory && sameTarget(this.opened, this.target())));
    this.render();
  }
}
