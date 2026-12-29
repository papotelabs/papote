// The Review panel (wiki: Git plugin › The tab and the panes), a pane in the Git tab's rail: pick
// what to compare with ONE compare picker, `base ← compare` (reviewPicker.ts): a conversation fills
// both sides, or each side is a worktree's branch, a branch, the uncommitted changes of a folder or
// an open pull request. The pick opens the review in the tab (`?view=review`, reviewDiff.ts), which
// draws the files, their diffs and the marks; the pane keeps the pair and says how far the viewing
// is. The review is read again on Refresh, when a notice says the repository moved, when the work
// area comes back from elsewhere to the review, and when the pane is in front again (`onFocus`,
// debounced). The last source picked is kept in the view's store (`viewState`), as the branch picks are.

import { ROOT_ID, el, insert, navigate, onContext, onEnvironmentChange, onFocus, onInit, remove, send, viewState, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { BranchesOk } from "../shared/branches.ts";
import type { PullsOk, Review, ReviewOk, ReviewRefused } from "../shared/review.ts";
import type { WorktreesOk } from "../shared/worktrees.ts";
import { Backend, type Outcome } from "./data.ts";
import { failureOf, notLoaded, tell } from "./failures.ts";
import { setViewedFolder, worktreeOf } from "./folder.ts";
import { readOnNotices } from "./parts.ts";
import { listNotes } from "./reviewHeader.ts";
import { FROM_HISTORY, SOURCE_KEY, defaultBase, progress, readKept, readTarget, reviewHref, sameTarget, type ReviewTarget } from "./reviewModel.ts";
import { applyPick, pairOf, sourceOf, withUncommitted, type Lists, type Pair, type Side } from "./reviewPair.ts";
import { comparePicker } from "./reviewPicker.ts";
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
  private trees: WorktreesOk | null = null;
  private review: Outcome<Review> | "loading" | null = null;
  private opened: ReviewTarget | null = null;
  private current: { target: ReviewTarget | null; path: string } = { target: null, path: "" };
  /** The pair came from the address (`adopt`): the kept choice does not replace it. */
  private adopted = false;
  /** The pair is a commit the History opened (`adopt` without keeping it): Open review keeps `from=history`. */
  private fromHistory = false;
  /** `start` reached its read of the review: from then on a pair taken from the address is read at once. */
  private started = false;
  private root: ElementNode<"ui-stack"> | null = null;
  private asked = 0;
  private focusTimer: ReturnType<typeof setTimeout> | null = null;
  reading = 0;

  constructor(locale: string) {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
  }

  setLocale(locale: string): void {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
    this.render();
  }

  get fingerprint(): string | null {
    return null;
  }

  /** The kept source and what the pickers list; then the review of the source, when there is one. */
  async start(): Promise<void> {
    this.mount();
    await this.restore();
    await this.readSources();
    this.defaults();
    this.started = true;
    await this.load();
    await this.readPullsLast();
  }

  /**
   * What the pickers list. The backend answers one call at a time and a call has 15 s from when it
   * is sent, so the order is the pane's: the pull requests first when the pair is one (the list it
   * shows), then the branches, then the worktrees, the slowest.
   */
  private async readSources(): Promise<void> {
    await Promise.all([this.pair.compare?.kind === "pr" ? this.loadPulls() : Promise.resolve(), this.readLists()]);
  }

  /** The pull requests of the compare picker's group, when the pair is not one (then they were read first): behind the lists and the review, so they delay neither. */
  private async readPullsLast(): Promise<void> {
    if (this.pair.compare?.kind !== "pr") await this.loadPulls();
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
    this.branches = branches.ok && branches.value.state === "ok" ? branches.value : this.branches;
    this.trees = trees.ok && trees.value.state === "ok" ? trees.value : this.trees;
  }

  /** The base a pair starts from, once the branches are known. */
  private defaults(): void {
    if (this.branches !== null && this.pair.base === "" && this.pair.compare?.kind !== "pr") this.pair = { ...this.pair, base: defaultBase(this.branches) };
  }

  private async loadPulls(): Promise<void> {
    this.pulls = "loading";
    this.render();
    const read = await this.backend.reviewPulls();
    this.pulls = read;
    const why = failureOf(this.w, read);
    if (why !== null) tell(this.w, "git-review-pulls", this.w.t("rv.pulls.failed", { reason: why }), () => void this.loadPulls());
    this.render();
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

  /** Opens the review of the target (`null`: none), asking the backend. */
  async load(): Promise<void> {
    const target = this.target();
    const seq = ++this.asked;
    if (target === null) {
      this.opened = null;
      this.review = null;
      this.render();
      return;
    }
    // The tree stays while it is read again for the same source: rows do not blink away.
    if (!sameTarget(this.opened, target) || this.review === null) this.review = "loading";
    this.opened = target;
    this.render();
    this.reading += 1;
    const read = await this.backend.reviewOpen(target.source, target.folder).finally(() => (this.reading -= 1));
    if (seq !== this.asked) return;
    this.review = read;
    const why = failureOf(this.w, read);
    if (why !== null) tell(this.w, "git-review", this.w.t("rv.failed", { reason: why }), () => void this.load());
    this.render();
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

  /** The person picked something: keeps the source, then reads its review. */
  private picked(): void {
    const target = this.target();
    this.fromHistory = false;
    if (target !== null) {
      this.keep(target);
      // The tab shows the review: it is not "coming back" to it, so this does not read it twice.
      this.current = { target, path: "" };
      navigate(reviewHref(target));
    }
    void this.load();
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
    this.current = { target, path };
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
    else this.render();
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
    this.fromHistory = !keep;
    if (keep) this.keep(target);
    if (this.started) void this.load();
    else this.render();
  }

  // Drawing ------------------------------------------------------------------------------------

  private mount(): void {
    this.root = el("ui-stack", { gap: 2, pad: 2 }, this.draw());
    send(insert(ROOT_ID, 0, this.root));
  }

  render(): void {
    if (this.root === null) return;
    const out: MutationRecord[] = [remove(ROOT_ID, 0)];
    this.root = el("ui-stack", { gap: 2, pad: 2 }, this.draw());
    out.push(insert(ROOT_ID, 0, this.root));
    send(...out);
  }

  private draw(): ElementNode[] {
    return [this.sourceBox(), ...this.pullStatus(), ...this.result()];
  }

  private sourceBox(): ElementNode {
    const w = this.w;
    const refresh = el("ui-icon-button", { icon: "refresh-cw", label: w.t("rv.refresh"), size: "small" }, [], { press: () => void this.refresh() });
    const picker = this.branches === null ? el("ui-spinner", { label: w.t("rv.branches.loading") }) : comparePicker(w, { pair: this.pair, lists: this.lists(), guessed: this.guessed }, {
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
    await this.readSources();
    await this.load();
    await this.readPullsLast();
  }

  /** Under the pickers, when the current source is a pull request that cannot be read: why (the failure itself was told in a toast), with Retry; when the list is cut, that. Nothing while they load or are all listed. */
  private pullStatus(): ElementNode[] {
    const w = this.w;
    if (this.pulls === null || this.pulls === "loading") return [];
    // The group in the picker says why it is empty; the pane says it only when the current source is a pull request.
    const current = this.pair.compare?.kind === "pr";
    if (!this.pulls.ok || failureOf(w, this.pulls) !== null) return current ? [notLoaded(w, "missing.pulls", () => void this.loadPulls())] : [];
    const answer = this.pulls.value;
    if (answer.state !== "ok") return !current ? [] : [el("ui-text", { tone: "warning", size: "small" }, [w.maybe(`rv.refused.${answer.reason ?? ""}`, answer.message)])];
    return answer.more ? [el("ui-text", { emphasis: "low", size: "small" }, [w.t("rv.pulls.more")])] : [];
  }

  /** Under the source: the counts and the tree, or why there is none. */
  private result(): ElementNode[] {
    const w = this.w;
    const review = this.review;
    // Nothing picked yet: the compare picker's own placeholder says what to do.
    if (review === null) return [];
    if (review === "loading") return [el("ui-spinner", { label: w.t("rv.loading") })];
    if (!review.ok || failureOf(w, review) !== null) return [notLoaded(w, "missing.review", () => void this.load())];
    const answer = review.value;
    if (answer.state !== "ok") return [el("ui-text", { tone: "warning", size: "small" }, [w.maybe(`rv.state.${answer.state}`, answer.message)]), el("ui-text", { emphasis: "low", size: "small" }, [answer.message])];
    return this.files(answer);
  }

  /** The counts, and the button that opens the review in the tab, where the files and their diffs are. */
  private files(r: ReviewOk): ElementNode[] {
    const w = this.w;
    const p = progress(r.counts);
    const facts: ElementNode[] = [el("ui-text", { emphasis: "high", size: "small" }, [w.t("rv.viewedOf", { viewed: p.reviewed, total: p.total })])];
    if (p.modified > 0) facts.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("rv.modified", { count: p.modified })]));
    const out: ElementNode[] = [el("ui-row", { gap: 2, align: "center", wrap: true }, facts)];
    if (r.files.length === 0) return [...out, el("ui-text", { emphasis: "low", size: "small" }, [w.t("rv.none")])];
    out.push(...listNotes(w, r), el("ui-row", {}, [el("ui-button", { size: "small", icon: "file-check" }, [w.t("rv.openReview")], { press: () => this.openTab() })]));
    return out;
  }

  /** Shows the review in the tab: the screen with its files and their diffs. */
  private openTab(): void {
    if (this.opened !== null) navigate(reviewHref(this.opened, "", this.fromHistory && sameTarget(this.opened, this.target())));
  }
}

let pane: ReviewPane | null = null;

onInit(async (context, init) => {
  setViewedFolder(worktreeOf(init));
  pane = new ReviewPane(init.locale);
  pane.setRoute(context);
  await pane.start();
});

onContext((context) => {
  pane?.setRoute(context);
});

onEnvironmentChange((env, changed) => {
  if (changed.includes("locale")) pane?.setLocale(env.locale);
  if (changed.includes("worktree") && setViewedFolder(worktreeOf(env))) void pane?.load();
});

onFocus(() => { pane?.refocus(); });

readOnNotices(() => pane);
