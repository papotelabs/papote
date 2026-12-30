// The Review panel (wiki: Git plugin › The tab and the panes), a pane in the Git tab's rail: pick
// what to compare with ONE compare picker, `base ← compare` (reviewPicker.ts): a conversation fills
// both sides, or each side is a worktree's branch, a branch, the uncommitted changes of a folder or
// an open pull request. The pick opens the review in the tab (`?view=review`, reviewDiff.ts), which
// shows one file at a time. Once a review is open the pane is its list (reviewRail.ts): the source,
// the progress and the tree of the changed files, until Review something else brings the picker
// back. The review is read again on Refresh, when a notice says the repository moved, when the work
// area comes back from elsewhere to the review, and when the pane is in front again (`onFocus`,
// debounced). The last source picked is kept in the view's store (`viewState`), as the branch picks are.

import { ROOT_ID, el, insert, navigate, onContext, onEnvironmentChange, onFocus, onInit, onViewEvent, remove, send, viewState, type ElementNode, type MutationRecord, type ViewSize } from "@papote/plugin/view";
import type { Branches, BranchesOk } from "../shared/branches.ts";
import type { PullsOk, Review, ReviewOk, ReviewRefused } from "../shared/review.ts";
import type { WorktreesOk } from "../shared/worktrees.ts";
import { Backend, type Outcome } from "./data.ts";
import { failureOf, tell } from "./failures.ts";
import { setViewedFolder, worktreeOf } from "./folder.ts";
import { readOnNotices } from "./parts.ts";
import { KEY_EVENTS } from "./reviewKeys.ts";
import { FROM_HISTORY, SOURCE_KEY, defaultBase, readKept, readTarget, reviewHref, sameTarget, type ReviewTarget } from "./reviewModel.ts";
import { applyPick, conversationOf, pairOf, sourceOf, withUncommitted, type Lists, type Pair, type Side } from "./reviewPair.ts";
import { pullStatusNodes, resultNodes, unlistedNode } from "./reviewPaneParts.ts";
import { comparePicker } from "./reviewPicker.ts";
import { RailReview } from "./reviewRail.ts";
import { MARKED, SHARED, readMarked, readShared, share, tagOf } from "./reviewShare.ts";
import { MessageFold, shownCommit, sourceLines } from "./reviewTitle.ts";
import { words, type Words } from "./strings.ts";

/** Focus events closer than this refresh the review once. */
const FOCUS_DEBOUNCE_MS = 300;

class ReviewPane {
  private w: Words;
  private backend: Backend;
  private pair: Pair = { base: "", compare: null };
  /** The conversation's base was not recorded: the base shown is a guess, and the pane says so. */
  private guessed = false;
  private pulls: Outcome<PullsOk | ReviewRefused> | "loading" | null = null;
  private branches: BranchesOk | null = null;
  /** The last answer about the branches: while none is listed, what the pane says in the pickers' place (still reading, not loaded, or what the folder is). */
  private branchesRead: Outcome<Branches> | null = null;
  private trees: WorktreesOk | null = null;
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
  /** Review something else: the picker is shown while the tab still shows the review open. */
  private choosing = false;
  /** The list of the review open (reviewRail.ts), and whether the pane last drew it. */
  private readonly rail: RailReview;
  private railDrawn = false;
  /** Whether a commit's long message is unfolded, while the same commit stays. */
  private readonly fold = new MessageFold();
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
      source: () => this.sourceNodes(),
      commit: () => this.fromHistory || (this.opened !== null && this.review !== "loading" && shownCommit(this.review, this.opened) !== null),
      refresh: () => void this.refresh(),
      elsewhere: () => {
        this.choosing = true;
        this.render();
      },
      compact: () => this.size === "compact",
      review: () => this.current.target,
      open: (path) => this.openFile(path),
      stale: () => this.stale,
      reread: () => void this.load(true),
      mark: (path, viewed, id) => {
        const target = this.opened;
        return target === null ? Promise.resolve({ ok: false as const, reason: "" }) : this.backend.reviewMark(target.source, target.folder, path, viewed, id);
      },
    });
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

  get fingerprint(): string | null {
    return null;
  }

  /** Whether the pane is the list of the review the tab shows: its address names the pair read, and Review something else was not pressed. */
  private inReview(): boolean {
    return !this.choosing && this.current.target !== null && sameTarget(this.current.target, this.opened);
  }

  private reviewOk(): ReviewOk | null {
    const r = this.review;
    return r !== null && r !== "loading" && r.ok && r.value.state === "ok" ? r.value : null;
  }

  /** The source's lines in the list's head, and Include uncommitted changes when a conversation filled the pair. */
  private sourceNodes(): ElementNode[] {
    const w = this.w;
    const target = this.opened;
    if (target === null) return [];
    const conversation = conversationOf(this.pair, this.lists());
    const out = sourceLines(w, target, this.review === "loading" ? null : this.review, { fromHistory: this.fromHistory, title: conversation?.title ?? null, fold: this.fold });
    if (conversation !== null) {
      const c = this.pair.compare;
      const changed = c?.kind === "branch" ? (this.trees?.worktrees.find((r) => r.slug === c.folder)?.changed ?? 0) : 0;
      const switcher = el("ui-switch", { label: w.t("rv.cmp.uncommitted"), checked: conversation.uncommitted }, [], {
        change: ({ checked }) => {
          this.pair = withUncommitted(this.pair, checked);
          this.picked();
        },
      });
      out.push(el("ui-row", { gap: 2, align: "center", wrap: true }, [switcher, ...(changed > 0 ? [el("ui-text", { size: "small", emphasis: "low" }, [w.plural("rv.uncommittedFiles", changed)])] : [])]));
    }
    return out;
  }

  /** What the screen in the tab told (reviewShare.ts). */
  shared(data: unknown): void {
    const told = readShared(data);
    if (told !== null) this.rail.heard(told);
  }

  /** The backend kept a mark. */
  marked(data: unknown): void {
    const m = readMarked(data);
    if (m !== null) this.rail.marked(m);
  }

  /** `/` over the review: the filter takes the focus. */
  keyFilter(): void {
    if (this.inReview() && this.railDrawn) this.rail.focusFilter();
  }

  /** The kept source and what the pickers list; then the review of the source, when there is one. */
  async start(): Promise<void> {
    this.mount();
    await Promise.all([this.restore(), this.rail.restore()]);
    // A screen already open hears the list it walks; a screen started later asks for it.
    if (this.current.target !== null) this.rail.tell();
    await this.readSources();
    this.defaults();
    this.started = true;
    await this.load();
    await this.readPullsLast();
  }

  /**
   * What the pickers list. The backend answers one call at a time and a call has 15 s from when it
   * is sent, so the order is the pane's: the pull requests first when the pair is one (the list it
   * shows), then the branches, then the worktrees, the slowest. `asked`: the person asked for the
   * read (Refresh, Retry), and a failure is told in a toast; a read of the pane's own is not.
   */
  private async readSources(asked = false): Promise<void> {
    await Promise.all([this.pair.compare?.kind === "pr" ? this.loadPulls(asked) : Promise.resolve(), this.readLists()]);
  }

  /** The pull requests of the compare picker's group, when the pair is not one (then they were read first): behind the lists and the review, so they delay neither. */
  private async readPullsLast(asked = false): Promise<void> {
    if (this.pair.compare?.kind !== "pr") await this.loadPulls(asked);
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

  private async readLists(): Promise<void> {
    const [branches, trees] = await Promise.all([this.backend.branches(), this.backend.worktrees()]);
    this.branchesRead = branches;
    this.branches = branches.ok && branches.value.state === "ok" ? branches.value : this.branches;
    this.trees = trees.ok && trees.value.state === "ok" ? trees.value : this.trees;
  }

  /** The base a pair starts from, once the branches are known. */
  private defaults(): void {
    if (this.branches !== null && this.pair.base === "" && this.pair.compare?.kind !== "pr") this.pair = { ...this.pair, base: defaultBase(this.branches) };
  }

  /** The pull requests; a failure is told in a toast only when the person asked for the read (the picker's group says it anyway). */
  private async loadPulls(asked: boolean): Promise<void> {
    this.pulls = "loading";
    this.repaint();
    const read = await this.backend.reviewPulls();
    this.pulls = read;
    const why = failureOf(this.w, read);
    if (why !== null && asked) tell(this.w, "git-review-pulls", this.w.t("rv.pulls.failed", { reason: why }), () => void this.loadPulls(true));
    this.repaint();
  }

  /** Draws what changed: the list of the review open in place (its tree keeps its scroll, its filter the focus), else the whole pane. */
  private repaint(): void {
    if (this.inReview() && this.railDrawn && this.reviewOk() !== null) this.rail.paint();
    else this.render();
  }

  private lists(): Lists {
    const pulls = this.pulls !== null && this.pulls !== "loading" && this.pulls.ok && this.pulls.value.state === "ok" ? this.pulls.value.pulls : [];
    const note = this.pullsNote();
    return { trees: this.trees, branches: this.branches, pulls, ...(note === null ? {} : { pullsNote: note }) };
  }

  /** Why the compare picker's Pull requests group has no pull request, in a word or two; null while they load or are listed. */
  private pullsNote(): string | null {
    const w = this.w;
    if (this.pulls === null || this.pulls === "loading") return null;
    if (!this.pulls.ok || failureOf(w, this.pulls) !== null) return w.t("rv.pulls.note.failed");
    const answer = this.pulls.value;
    if (answer.state === "ok") return null;
    return answer.reason === "not-github" ? w.t("rv.pulls.note.not-github") : answer.message;
  }

  /** What the pair names, or null while a side is missing. */
  private target(): ReviewTarget | null {
    const source = sourceOf(this.pair);
    return source === null ? null : { source, folder: null };
  }

  /** Opens the review of the target (`null`: none), asking the backend; a failure is told in a toast when the person `asked` (a pick, Refresh, Retry), and always said in the pane. */
  async load(asked = false): Promise<void> {
    const target = this.target();
    const seq = ++this.asked;
    if (target === null) {
      this.opened = null;
      this.review = null;
      this.stale = false;
      this.render();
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

  /**
   * The person picked something: keeps the source, then reads its review, which the tab shows. The
   * pane becomes its list, unless the person is choosing (Review something else): the pickers stay
   * for the other side, Back to the review then shows the list.
   */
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

  private pick(side: Side, value: string): void {
    const picked = applyPick(this.pair, side, value, this.lists());
    if (picked === null) return;
    this.pair = picked.pair;
    this.guessed = picked.guessed;
    this.picked();
  }

  /**
   * The work area moved: which file it shows, and whether it came back to the review from elsewhere.
   * An address that names another pair than the pickers hold (a link: a card's See diff, See diff in
   * a conversation's menu) is taken; the pane's own pick already holds what its address names, so
   * its review is not read a second time.
   */
  setRoute(context: Record<string, unknown>): void {
    const route = typeof context.route === "object" && context.route !== null ? (context.route as Record<string, unknown>) : {};
    const query = typeof route.query === "object" && route.query !== null ? (route.query as Record<string, unknown>) : {};
    const inReview = route.tab === "git" && query.view === "review";
    const target = inReview ? readTarget(query) : null;
    const path = target !== null && Array.isArray(route.path) ? route.path.filter((s): s is string => typeof s === "string").join("/") : "";
    const returned = target !== null && this.current.target === null;
    const was = this.inReview();
    const before = this.current.target;
    this.current = { target, path };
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
    if (returned && this.opened !== null) void this.load();
    // Another file of the review open: the list selected it already, nothing else is drawn.
    else if (!(was && this.inReview() && this.railDrawn)) this.render();
  }

  /**
   * Takes the pair the address names: the pickers show it, its review is read (by `start` when the
   * pane has not started), and it is kept as the last choice unless `keep` is false (a commit the
   * History opened: the person's own pick stays the one kept).
   */
  private adopt(target: ReviewTarget, keep: boolean): void {
    this.pair = pairOf(target.source);
    this.guessed = false;
    this.adopted = true;
    this.choosing = false;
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

  render(): void {
    if (this.root === null) return;
    const out: MutationRecord[] = [remove(ROOT_ID, 0)];
    this.root = this.rootNode();
    out.push(insert(ROOT_ID, 0, this.root));
    send(...out);
  }

  /** The pane; the list of a review open is the focus scope of the review's keys, as the screen is. */
  private rootNode(): ElementNode<"ui-stack"> {
    this.rail.forget();
    const state = this.inReview() ? this.reviewOk() : null;
    this.railDrawn = state !== null;
    if (state !== null) return el("ui-stack", { gap: 2, pad: 2, scope: "git.review" }, this.rail.draw(state));
    if (this.inReview() && this.review === "loading") return el("ui-stack", { gap: 2, pad: 2 }, [el("ui-spinner", { label: this.w.t("rv.loading") })]);
    const pulls = pullStatusNodes(this.w, this.pulls, this.pair.compare?.kind === "pr", () => void this.loadPulls(true));
    const result = resultNodes(this.w, this.review, { retry: () => void this.load(true), open: () => this.openTab() });
    return el("ui-stack", { gap: 2, pad: 2 }, [...this.backToReview(), this.sourceBox(), ...pulls, ...result]);
  }

  /** Review something else was pressed while the tab shows a review: the way back to its list. */
  private backToReview(): ElementNode[] {
    if (!this.choosing || this.current.target === null) return [];
    const back = (): void => {
      this.choosing = false;
      this.render();
    };
    return [el("ui-row", {}, [el("ui-button", { size: "small", emphasis: "low", icon: "arrow-left" }, [this.w.t("rv.backToReview")], { press: back })])];
  }

  private sourceBox(): ElementNode {
    const w = this.w;
    const refresh = el("ui-icon-button", { icon: "refresh-cw", label: w.t("rv.refresh"), size: "small" }, [], { press: () => void this.refresh() });
    const picker = this.branches === null ? unlistedNode(w, this.branchesRead, () => void this.refresh()) : comparePicker(w, { pair: this.pair, lists: this.lists(), guessed: this.guessed }, {
      pick: (side, value) => this.pick(side, value),
      setUncommitted: (on) => {
        this.pair = withUncommitted(this.pair, on);
        this.picked();
      },
    });
    return el("ui-stack", { gap: 1 }, [el("ui-row", { gap: 1, align: "center", justify: "between" }, [el("ui-text", { emphasis: "high", size: "small" }, [w.t("rv.cmp.label")]), refresh]), picker]);
  }

  /** Refresh: what the pickers list (the pull requests, the branches, the worktrees), then the review. */
  private async refresh(): Promise<void> {
    // The screen in this window's tab reads the review again too.
    const shown = this.current.target;
    if (this.inReview() && shown !== null) share({ kind: "reload", review: tagOf(shown) });
    await this.readSources(true);
    await this.load(true);
    await this.readPullsLast(true);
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
    navigate(reviewHref(this.opened, "", this.fromHistory && sameTarget(this.opened, this.target())));
    this.render();
  }
}

let pane: ReviewPane | null = null;

onInit(async (context, init) => {
  setViewedFolder(worktreeOf(init));
  pane = new ReviewPane(init.locale, init.size);
  pane.setRoute(context);
  await pane.start();
});

onContext((context) => {
  pane?.setRoute(context);
});

onEnvironmentChange((env, changed) => {
  if (changed.includes("locale")) pane?.setLocale(env.locale);
  if (changed.includes("size")) pane?.setSize(env.size);
  if (changed.includes("worktree") && setViewedFolder(worktreeOf(env))) void pane?.load();
});

onFocus(() => { pane?.refocus(); });

onViewEvent(SHARED, (data) => { pane?.shared(data); });
onViewEvent(MARKED, (data) => { pane?.marked(data); });
onViewEvent(KEY_EVENTS.filter, () => { pane?.keyFilter(); });

readOnNotices(() => pane);
