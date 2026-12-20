// The Review panel (wiki: Git plugin › The tab and the panes), a pane in the Git tab's rail: pick
// what to review (an open pull request, two branches, or a folder against a base branch), then go
// through its changed files, ticking each one Reviewed. A file's row opens its diff in the tab
// (`?view=review`, reviewDiff.ts). The marks live in the backend (`review.mark`): a file changed
// after it was ticked shows Modified. The review is read again on Refresh, when a notice says the
// repository moved, when the work area comes back from elsewhere to the review, and when the pane is in front again (`onFocus`, debounced). The last
// source picked is kept in the view's store (`viewState`), as the branch picks are.

import { ROOT_ID, el, insert, navigate, onContext, onEnvironmentChange, onFocus, onInit, remove, send, viewState, virtualRows, type ElementNode, type MutationRecord, type SelectPayload } from "@papote/plugin/view";
import type { BranchesOk } from "../shared/branches.ts";
import type { PullsOk, Review, ReviewOk, ReviewRefused, ReviewRow } from "../shared/review.ts";
import type { WorktreesOk } from "../shared/worktrees.ts";
import { fileKey, type TreeRow } from "./changeTree.ts";
import { Backend, type Outcome } from "./data.ts";
import { failureOf, notLoaded, tell } from "./failures.ts";
import { setViewedFolder, worktreeOf } from "./folder.ts";
import { letterTone } from "./model.ts";
import { letterBadge, readOnNotices } from "./parts.ts";
import { SOURCE_KEY, branchOptions, defaultBase, folderChoices, progress, readKept, readTarget, recount, reviewHref, reviewRows, sameTarget, type ReviewMode, type ReviewTarget } from "./reviewModel.ts";
import { words, type Words } from "./strings.ts";

/** Focus events closer than this refresh the review once. */
const FOCUS_DEBOUNCE_MS = 300;

const MODES: readonly ReviewMode[] = ["pr", "branches", "folder"];

/** What each mode has picked: kept apart, so switching modes loses none. */
interface Picks {
  number: number | null;
  base: string;
  head: string;
  folderBase: string;
  folder: string | null;
}

class ReviewPane {
  private w: Words;
  private backend: Backend;
  private mode: ReviewMode = "pr";
  private picks: Picks = { number: null, base: "", head: "", folderBase: "", folder: null };
  private pulls: Outcome<PullsOk | ReviewRefused> | "loading" | null = null;
  private branches: BranchesOk | null = null;
  private trees: WorktreesOk | null = null;
  private review: Outcome<Review> | "loading" | null = null;
  private opened: ReviewTarget | null = null;
  private current: { target: ReviewTarget | null; path: string } = { target: null, path: "" };
  private readonly collapsed = new Set<string>();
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

  /** The kept source and what its mode picks from; then the review of the source, when there is one. */
  async start(): Promise<void> {
    this.mount();
    await this.restore();
    await this.readSources();
    this.defaults();
    await this.load();
  }

  /**
   * What the mode picks from. The backend answers one call at a time and a call has 15 s from when it
   * is sent, so the order is the pane's: the pull requests first in that mode (the list it shows),
   * then the branches, then the worktrees, the slowest, which only the Folder picker reads.
   */
  private async readSources(): Promise<void> {
    await Promise.all([this.mode === "pr" ? this.loadPulls() : Promise.resolve(), this.readLists()]);
  }

  private async restore(): Promise<void> {
    try {
      const kept = readKept(await viewState.get(SOURCE_KEY));
      if (kept !== null) this.take(kept);
    } catch (e) {
      // Without a store (no workspace) the choice lives as long as the view.
      console.warn("git: review source not read", e);
    }
  }

  private take({ source, folder }: ReviewTarget): void {
    this.mode = source.kind;
    if (source.kind === "pr") this.picks.number = source.number;
    else if (source.kind === "branches") this.picks = { ...this.picks, base: source.base, head: source.head };
    else this.picks = { ...this.picks, folderBase: source.base, folder };
  }

  private async readLists(): Promise<void> {
    const [branches] = await Promise.all([this.backend.branches(), this.mode === "folder" ? this.readTrees() : Promise.resolve()]);
    this.branches = branches.ok && branches.value.state === "ok" ? branches.value : this.branches;
  }

  /** The worktrees the Folder picker offers; the list read before stays when this read fails. */
  private async readTrees(): Promise<void> {
    const trees = await this.backend.worktrees();
    this.trees = trees.ok && trees.value.state === "ok" ? trees.value : this.trees;
  }

  /** The bases a mode starts from, once the branches are known. */
  private defaults(): void {
    if (this.branches === null) return;
    const base = defaultBase(this.branches);
    if (this.picks.base === "") this.picks.base = base;
    if (this.picks.folderBase === "") this.picks.folderBase = base;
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

  /** What the mode and the picks name, or null while one is missing. */
  private target(): ReviewTarget | null {
    const p = this.picks;
    if (this.mode === "pr") return p.number === null ? null : { source: { kind: "pr", number: p.number }, folder: null };
    if (this.mode === "branches") return p.base === "" || p.head === "" ? null : { source: { kind: "branches", base: p.base, head: p.head }, folder: null };
    return p.folderBase === "" ? null : { source: { kind: "folder", base: p.folderBase }, folder: p.folder };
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

  /** The person picked something: keeps the source, then reads its review. */
  private picked(): void {
    const target = this.target();
    if (target !== null) viewState.set(SOURCE_KEY, target).catch((e: unknown) => { console.warn("git: review source not kept", e); });
    void this.load();
  }

  /** The work area moved: which file it shows, and whether it came back to the review from elsewhere. */
  setRoute(context: Record<string, unknown>): void {
    const route = typeof context.route === "object" && context.route !== null ? (context.route as Record<string, unknown>) : {};
    const query = typeof route.query === "object" && route.query !== null ? (route.query as Record<string, unknown>) : {};
    const inReview = route.tab === "git" && query.view === "review";
    const target = inReview ? readTarget(query) : null;
    const path = target !== null && Array.isArray(route.path) ? route.path.filter((s): s is string => typeof s === "string").join("/") : "";
    const returned = target !== null && this.current.target === null;
    this.current = { target, path };
    if (returned && this.opened !== null) void this.load();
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
    return [this.sourceBox(), ...this.result()];
  }

  private sourceBox(): ElementNode {
    const w = this.w;
    const modes = el("ui-segmented", { label: w.t("rv.sourceLabel"), value: this.mode, options: MODES.map((m) => ({ value: m, label: w.t(`rv.mode.${m}`) })) }, [], {
      change: ({ value }) => {
        const mode = MODES.find((m) => m === value);
        if (mode === undefined || mode === this.mode) return;
        this.mode = mode;
        if (mode === "pr" && this.pulls === null) void this.loadPulls();
        this.picked();
        // After the review's own read: the picker's list is the slower one.
        if (mode === "folder" && this.trees === null) void this.readTrees().then(() => { this.render(); });
      },
    });
    const refresh = el("ui-icon-button", { icon: "refresh-cw", label: w.t("rv.refresh"), size: "small" }, [], { press: () => void this.refresh() });
    return el("ui-stack", { gap: 1 }, [el("ui-row", { gap: 1, align: "center", justify: "between" }, [modes, refresh]), this.picker()]);
  }

  /** Refresh: what the mode picks from (the pull requests, the branches, the worktrees), then the review. */
  private async refresh(): Promise<void> {
    await this.readSources();
    await this.load();
  }

  private picker(): ElementNode {
    if (this.mode === "pr") return this.pullPicker();
    if (this.branches === null) return el("ui-spinner", { label: this.w.t("rv.branches.loading") });
    if (this.mode === "branches") return el("ui-stack", { gap: 1 }, [this.branchSelect("rv.base", this.picks.base, (v) => (this.picks.base = v)), this.branchSelect("rv.head", this.picks.head, (v) => (this.picks.head = v))]);
    return el("ui-stack", { gap: 1 }, [this.folderSelect(), this.branchSelect("rv.against", this.picks.folderBase, (v) => (this.picks.folderBase = v))]);
  }

  private branchSelect(label: "rv.base" | "rv.head" | "rv.against", value: string, set: (v: string) => void): ElementNode {
    const options = this.branches === null ? [] : branchOptions(this.branches);
    return el("ui-select", { label: this.w.t(label), value, options, placeholder: this.w.t("rv.pick") }, [], {
      change: ({ value: picked }) => {
        set(picked);
        this.picked();
      },
    });
  }

  private folderSelect(): ElementNode {
    const w = this.w;
    const choices = folderChoices(this.trees, w.t("rv.folder.main"));
    const options = choices.map((c) => ({ value: c.slug ?? "", label: c.label }));
    return el("ui-select", { label: w.t("rv.folder"), value: this.picks.folder ?? "", options }, [], {
      change: ({ value }) => {
        this.picks.folder = value === "" ? null : value;
        this.picked();
      },
    });
  }

  private pullPicker(): ElementNode {
    const w = this.w;
    const refresh = el("ui-icon-button", { icon: "refresh-cw", label: w.t("rv.pulls.refresh"), size: "small" }, [], { press: () => void this.loadPulls() });
    const head = el("ui-row", { gap: 1, align: "center", justify: "between" }, [el("ui-text", { emphasis: "high", size: "small" }, [w.t("rv.pulls.label")]), refresh]);
    return el("ui-stack", { gap: 1 }, [head, ...this.pullList()]);
  }

  private pullList(): ElementNode[] {
    const w = this.w;
    if (this.pulls === null || this.pulls === "loading") return [el("ui-spinner", { label: w.t("rv.pulls.loading") })];
    // The failure was told in a toast (loadPulls): here, what is missing.
    if (!this.pulls.ok || failureOf(w, this.pulls) !== null) return [notLoaded(w, "missing.pulls", () => void this.loadPulls())];
    const answer = this.pulls.value;
    if (answer.state !== "ok") return [el("ui-text", { tone: "warning", size: "small" }, [w.maybe(`rv.refused.${answer.reason ?? ""}`, answer.message)])];
    if (answer.pulls.length === 0) return [el("ui-text", { emphasis: "low", size: "small" }, [w.t("rv.pulls.none")])];
    const options = answer.pulls.map((p) => ({
      value: String(p.number),
      label: w.t("rv.pulls.row", { number: p.number, title: p.title }),
      detail: w.t("rv.pulls.author", { author: p.author, head: p.head, base: p.base }),
      ...(p.draft ? { badge: w.t("rv.pulls.draft") } : {}),
    }));
    const list = el("ui-listbox", { label: w.t("rv.pulls.label"), value: this.picks.number === null ? undefined : String(this.picks.number), options }, [], {
      change: ({ value }) => {
        this.picks.number = Number(value);
        this.picked();
      },
    });
    return [list, ...(answer.more ? [el("ui-text", { emphasis: "low", size: "small" }, [w.t("rv.pulls.more")])] : [])];
  }

  /** Under the source: the counts and the tree, or why there is none. */
  private result(): ElementNode[] {
    const w = this.w;
    const review = this.review;
    if (review === null) return [el("ui-text", { emphasis: "low", size: "small" }, [w.t("rv.pick")])];
    if (review === "loading") return [el("ui-spinner", { label: w.t("rv.loading") })];
    if (!review.ok || failureOf(w, review) !== null) return [notLoaded(w, "missing.review", () => void this.load())];
    const answer = review.value;
    if (answer.state !== "ok") return [el("ui-text", { tone: "warning", size: "small" }, [w.maybe(`rv.state.${answer.state}`, answer.message)]), el("ui-text", { emphasis: "low", size: "small" }, [answer.message])];
    return this.files(answer);
  }

  private files(r: ReviewOk): ElementNode[] {
    const w = this.w;
    const p = progress(r.counts);
    const facts: ElementNode[] = [el("ui-text", { emphasis: "high", size: "small" }, [w.t("rv.progress", { reviewed: p.reviewed, total: p.total })])];
    if (p.modified > 0) facts.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("rv.modified", { count: p.modified })]));
    const out: ElementNode[] = [el("ui-row", { gap: 2, align: "center", wrap: true }, facts)];
    if (r.files.length === 0) return [...out, el("ui-text", { emphasis: "low", size: "small" }, [w.t("rv.none")])];
    if (r.truncated) out.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("rv.truncated", { listed: r.files.length, total: r.total })]));
    out.push(this.tree(r));
    return out;
  }

  private tree(r: ReviewOk): ElementNode {
    const w = this.w;
    const byPath = new Map(r.files.map((f) => [f.path, f]));
    const rows = reviewRows(r.files, this.collapsed, w.locale, true);
    const shown = this.current.target !== null && this.current.path !== "" ? [fileKey("unstaged", this.current.path)] : [];
    const virtual = virtualRows({ insert, remove }, () => rows.length, (i) => this.rowNode(rows[i], i, byPath), { margin: 20 });
    const node = el("ui-tree", { count: rows.length, label: w.t("rv.title"), density: "compact", typeahead: true, selected: shown }, [], {
      range: ({ from, to }) => send(...virtual.range(from, to)),
      toggle: ({ key, expanded }) => this.toggle(key, expanded),
      select: (p) => this.selected(p, rows),
      activate: ({ key }) => this.activate(key, rows),
    });
    virtual.attach(node);
    return node;
  }

  private rowNode(row: TreeRow | undefined, index: number, byPath: Map<string, ReviewRow>): ElementNode<"ui-list-item"> | null {
    if (!row) return null;
    const file = row.kind === "file" ? byPath.get(row.paths[0] ?? "") : undefined;
    const props = { index, key: row.key, depth: row.depth, label: row.label, icon: row.kind === "file" ? "file" : row.expanded ? "folder-open" : "folder", ...(row.kind === "folder" ? { expandable: true, expanded: row.expanded } : {}) };
    return el("ui-list-item", props, file === undefined ? [] : this.fileParts(file));
  }

  /** A file's trailing parts: its letter, its state's badge, and the Reviewed toggle. A row takes
   *  no checkbox (componentSpecs: `ui-list-item` children), so the toggle is an icon button. */
  private fileParts(f: ReviewRow): ElementNode[] {
    const w = this.w;
    const reviewed = f.review === "reviewed";
    const parts: ElementNode[] = [letterBadge(f.letter, letterTone(f.letter, "staged"))];
    if (reviewed) parts.push(el("ui-badge", { tone: "success", icon: "check" }, []));
    if (f.review === "modified") parts.push(el("ui-badge", { tone: "warning" }, [w.t("rv.badge.modified")]));
    parts.push(
      el("ui-icon-button", { icon: reviewed ? "circle-check" : "circle", label: w.t("rv.reviewed"), size: "small", tone: reviewed ? "success" : undefined }, [], {
        press: () => void this.mark(f.path, !reviewed),
      }),
    );
    return parts;
  }

  // Gestures -----------------------------------------------------------------------------------

  private toggle(key: string, open: boolean): void {
    if (open) this.collapsed.delete(key);
    else this.collapsed.add(key);
    this.render();
  }

  private selected(p: SelectPayload, rows: readonly TreeRow[]): void {
    if (p.via !== "click") return;
    const row = rows.find((r) => r.key === p.key);
    if (row?.kind === "file") this.open(row.paths[0] ?? "");
    else if (row) this.toggle(row.key, !row.expanded);
  }

  private activate(key: string, rows: readonly TreeRow[]): void {
    const row = rows.find((r) => r.key === key);
    if (row?.kind === "file") this.open(row.paths[0] ?? "");
    else if (row) this.toggle(row.key, !row.expanded);
  }

  private open(path: string): void {
    if (this.opened !== null && path !== "") navigate(reviewHref(this.opened, path));
  }

  /** Ticks or unticks a file: the backend keeps the mark, then the counts and the row follow its answer. */
  private async mark(path: string, reviewed: boolean): Promise<void> {
    const target = this.opened;
    const review = this.review;
    if (target === null || review === null || review === "loading" || !review.ok || review.value.state !== "ok") return;
    const seq = this.asked;
    const shown = review.value.files.find((f) => f.path === path)?.id ?? "";
    const done = await this.backend.reviewMark(target.source, target.folder, path, reviewed, shown);
    // Another source opened meanwhile: the answer is about the old one.
    if (seq !== this.asked || this.review !== review) return;
    const state = review.value;
    // The mark not kept is told in a toast; the row stays as the backend last said it.
    if (!done.ok) tell(this.w, "git-review-mark", this.w.t("rv.markFailed", { path, reason: done.reason }));
    else if (done.value.state !== "ok") tell(this.w, "git-review-mark", this.w.t("rv.markFailed", { path, reason: done.value.message }));
    else {
      const next = done.value.review;
      const row = state.files.find((f) => f.path === path);
      if (row !== undefined) {
        state.counts = recount(state.counts, row.review, next);
        row.review = next;
      }
    }
    this.render();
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
