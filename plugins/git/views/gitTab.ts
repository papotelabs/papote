// The Git tab's work area (wiki: Git plugin › The tab and the panes): the overview, or one file's
// diff, which a row of the Changes pane opens (`/w/<ws>/git/<path>?side=…`). The diff is a
// `ui-diff` that reads its two sides itself through the backend's `side.open` and `side.read`;
// above it: the file's counts and letter, which of its changes (staged or not), Unified | Split,
// the whitespace option (the `whitespace` setting until the person picks one), Open in editor
// (Files' tab on that file) and Refresh. Binary, submodule, too large (`maxDiffKB`, with Load the
// diff) and whitespace-only are said in place of the diff. The overview's history, a file's
// blame and a conflict are `explore.ts`'s sections, the comparison of two refs (`?view=compare`)
// `compare.ts`'s; the pane does the writes. Each page has one `ui-page-header` (title, letter,
// counts, controls and actions) above its padded body.

import { ROOT_ID, el, insert, navigate, remove, send, setProp, type DiffLayout, type ElementNode, type MutationRecord, type ToolbarItem, type ViewSize } from "@papote/plugin/view";
import type { Changes, ChangesOk, DiffSideName, FileDiff } from "../shared/types.ts";
import { Backend, type Outcome } from "./data.ts";
import { CompareSection } from "./compare.ts";
import { diffControls } from "./diffControls.ts";
import { ReviewSection } from "./reviewDiff.ts";
import { BlameSection, ConflictSection, HistorySection, type SectionHost } from "./explore.ts";
import { failedState, failureOf, notLoaded, notLoadedPage, repositoryNotLoaded, tell } from "./failures.ts";
import { changesOf, defaultLayout, diffHref, diffSides, editorHref, isWhitespace, letterTone, onDisk, overviewHref, pickChange, samePage, viewHref, type Place } from "./model.ts";
import { branchFacts, letterMeaning, pageHead, shownLetter, stateNotice, worktreeBanner, type HeadBar, type Page } from "./parts.ts";
import { ReferencesDialog } from "./references.ts";
import type { ReviewKey } from "./reviewKeys.ts";
import { shortRef } from "./reviewModel.ts";
import type { MarkedFile, Shared } from "./reviewShare.ts";
import type { WorktreeRow } from "../shared/worktrees.ts";
import { fallBack, forgetGone, goneFolder, lookAt, viewedFolder } from "./folder.ts";
import { rowOf } from "./worktreeModel.ts";
import { words, type Words } from "./strings.ts";

export class GitTab {
  private w: Words;
  private backend: Backend;
  private size: ViewSize;
  private place: Place = { path: "", side: null };
  private changes: Changes | null = null;
  /** The last read of the changes failed (told in a toast): with none read before, the page says so. */
  private loadFailed = false;
  private file: Outcome<FileDiff> | null = null;
  /** The worktree looked at, as the list names it; null for the main checkout or before the list says. */
  private worktree: WorktreeRow | null = null;
  /** The row above is read: it names the folder, so it is read again only when the folder changes. */
  private worktreeRead = false;
  /** The next load follows a change of folder: it says the worktree was gone, if it was; a later one does not. */
  private folderMoved = false;
  /** The person's choices, kept across files; null: the default (the setting, the view's width). */
  private whitespace: string | null = null;
  private layout: DiffLayout | null = null;
  /** Files over `maxDiffKB` whose diff the person asked for anyway. */
  private readonly forced = new Set<string>();
  private root: ElementNode<"ui-stack"> | null = null;
  /** The index just past the root's last node of the page: the header and the body's nodes. */
  private rootEnd = 2;
  private diff: ElementNode<"ui-diff"> | null = null;
  /** The dialog of a diff's Find references answer, the last child of the root while it is open. */
  private readonly references = new ReferencesDialog();
  /** The address moved to a review or a comparison still being read: its header shows over a spinner, never the page left. */
  private pending = false;
  private asked = 0;
  /** Reads under way: a notice that comes meanwhile is about one of them, and is not followed. */
  reading = 0;

  private readonly history: HistorySection;
  private readonly blame: BlameSection;
  private readonly conflict: ConflictSection;
  private readonly compare: CompareSection;
  private readonly review: ReviewSection;

  constructor(locale: string, size: ViewSize) {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
    this.size = size;
    const host: SectionHost = { words: () => this.w, backend: () => this.backend, redraw: () => this.render(), reload: () => void this.load() };
    this.history = new HistorySection(host);
    this.blame = new BlameSection(host);
    this.conflict = new ConflictSection(host);
    this.compare = new CompareSection({ ...host, size: () => this.size });
    this.review = new ReviewSection({ ...host, size: () => this.size });
  }

  setLocale(locale: string): void {
    this.w = words(locale);
    this.backend = new Backend(this.w.t("answerUnreadable"));
    this.render();
  }

  setSize(size: ViewSize): void {
    this.size = size;
    if (this.layout === null && this.diff) send(setProp(this.diff, "layout", defaultLayout(size)));
    const mode = this.mode();
    if (mode === "compare") this.compare.resized();
  }

  /** What the Review pane told (reviewShare.ts), a mark the backend kept, a key of the review: the Review screen's. */
  reviewHeard(told: Shared | null): void {
    if (told !== null) this.review.heard(told);
  }

  reviewMarked(m: MarkedFile | null): void {
    if (m !== null) this.review.marked(m);
  }

  reviewKey(key: ReviewKey): void {
    if (this.mode() === "review" && !this.pending) this.review.key(key);
  }

  /**
   * Takes the address the shell told. False when nothing is to be read for it: the Review screen wrote
   * it itself, following the file it shows (reviewAddress.ts). The Review screen is told every address,
   * so that it knows when the tab left it.
   */
  setPlace(place: Place): boolean {
    const moved = !samePage(place, this.place);
    this.place = place;
    const read = this.review.told(place);
    if (moved && this.root !== null) this.enter();
    return read;
  }

  /**
   * The address moved to another page (a review, a commit, another file, back to the overview): it is
   * drawn at once, its header over a spinner line, while it is read (a review takes seconds), never
   * with the page left. The overview draws the history it holds. A read of the same page keeps what
   * it shows until it is done.
   */
  private enter(): void {
    this.file = null;
    this.blame.reset();
    this.conflict.reset();
    if (this.mode() === "overview") this.history.revisit();
    this.pending = true;
    this.render();
  }

  /**
   * The header of a review, a comparison or a file being read, over a spinner; null for the
   * overview, which draws the history it holds, and a blame, which draws its own. A file waits for
   * the status read again: the one held may not list it yet.
   */
  private pendingPage(): Page | null {
    const w = this.w;
    const target = this.place.review ?? null;
    const mode = this.mode();
    if (mode === "review" && target !== null) {
      const title = this.place.fromHistory === true && target.source.kind === "branches" ? w.t("rv.commit.title", { short: shortRef(target.source.head) }) : w.t("rv.diff.title");
      return { head: pageHead({ title }), body: [el("ui-spinner", { label: w.t("rv.loading") })] };
    }
    if (mode === "diff" || mode === "conflict") return { head: pageHead({ title: this.place.path, truncate: "middle" }), body: [el("ui-spinner", { label: w.t("loading") })] };
    if (mode !== "compare") return null;
    const head = pageHead(this.place.path === "" ? { title: w.t("cmp.title") } : { title: this.place.path, truncate: "middle" });
    return { head, body: [el("ui-spinner", { label: w.t("cmp.loading") })] };
  }

  get fingerprint(): string | null {
    return this.changes?.state === "ok" ? this.changes.fingerprint : null;
  }

  /** Another folder is looked at: drops what the old one showed (its conflict chooser acts on the folder looked at), then reads the new one. */
  async switchFolder(): Promise<void> {
    this.asked += 1;
    this.changes = null;
    this.loadFailed = false;
    this.file = null;
    this.worktree = null;
    this.worktreeRead = false;
    this.folderMoved = true;
    this.conflict.reset();
    this.history.reset();
    this.compare.reset();
    this.review.reset();
    this.render();
    await this.load();
  }

  /** Reads the repository's changes, then the file the address names, then draws. `asked`: the person asked (false for a notice): a failed re-read of the review shown is then not told. */
  async load(asked = true): Promise<void> {
    const seq = ++this.asked;
    this.reading += 1;
    // A worktree looked at is named in the banner by its row of the list.
    const slug = viewedFolder();
    if (!this.folderMoved) forgetGone();
    this.folderMoved = false;
    // The changes first: the backend answers one call at a time, and the deadline counts the wait.
    const reading = this.backend.changes().finally(() => (this.reading -= 1));
    const trees = slug === null || this.worktreeRead ? null : this.backend.worktree(slug);
    const read = await reading;
    const listed = trees === null ? null : await trees;
    if (seq !== this.asked) return;
    if (listed !== null) {
      this.worktree = listed.ok && listed.value.state === "ok" ? rowOf(listed.value, slug) : null;
      this.worktreeRead = listed.ok;
    }
    if (read.ok && read.value.state === "worktree-gone") fallBack();
    this.changes = read.ok ? read.value : this.changes;
    this.loadFailed = !read.ok;
    const why = failureOf(this.w, read);
    if (why !== null) tell(this.w, "git-tab-changes", this.w.t("loadFailed", { reason: why }), () => void this.load());
    await this.loadFile(seq, asked);
  }

  /** What the work area shows: the overview with the history, a file's blame, its conflict, or its diff. */
  private mode(): "overview" | "blame" | "conflict" | "diff" | "compare" | "review" {
    if (this.place.view === "compare") return "compare";
    if (this.place.view === "review") return "review";
    if (this.place.path === "") return "overview";
    if (this.place.view === "blame") return "blame";
    return this.current()?.side === "conflict" && this.place.view !== "diff" ? "conflict" : "diff";
  }

  private async loadFile(seq: number, asked = true): Promise<void> {
    const mode = this.mode();
    const path = this.place.path;
    const change = this.current();
    // The Review screen repainted what changed in place: the page is not drawn again.
    let inPlace = false;
    this.file = null;
    if (this.changes?.state !== "ok") {
      // Nothing to read: render says why.
    } else if (mode === "compare") {
      await this.compare.load(this.place);
    } else if (mode === "review") {
      inPlace = await this.review.load(this.place, asked);
    } else if (mode === "overview") {
      await this.history.load();
    } else if (mode === "blame") {
      await this.blame.load(path);
    } else if (mode === "conflict") {
      await this.conflict.load(path);
    } else if (change !== null) {
      const read = await this.backend.file(path, change.side, change.row.from, this.whitespace);
      if (seq !== this.asked) return;
      this.file = read;
      // Retry reads through `load`: the toast outlives the folder, and a read of its own would cancel the next folder's without replacing it.
      if (!read.ok) tell(this.w, "git-file", this.w.t("fileFailed", { path, reason: read.reason }), () => void this.load());
    }
    if (seq !== this.asked) return;
    if (inPlace && !this.pending) return;
    this.pending = false;
    this.render();
  }

  /** The change shown: the address's file, on the side asked if it has it. */
  private current() {
    if (this.place.path === "" || this.changes?.state !== "ok") return null;
    return pickChange(changesOf(this.changes, this.place.path), this.place.side);
  }

  render(): void {
    const out: MutationRecord[] = [];
    if (this.root) out.push(remove(ROOT_ID, 0));
    this.diff = null;
    this.references.forget();
    this.compare.forget();
    this.review.forget();
    const page = this.draw();
    // The Review screen's file reaches the page's edges, its diff filling the room; it is the focus scope of the review's keys.
    const body = page.flush === true ? page.body : [el("ui-stack", { gap: 3, pad: 3 }, page.body)];
    this.root = el("ui-stack", { gap: 0, ...(this.mode() === "review" ? { scope: "git.review" } : {}) }, [page.head, ...body]);
    this.rootEnd = 1 + body.length;
    page.placed?.(this.root, this.rootEnd);
    out.push(insert(ROOT_ID, 0, this.root));
    send(...out);
  }

  /** The page, under the banner of the worktree looked at, or the note that it was gone. */
  private draw(): Page {
    const page = this.drawPage();
    const notes = this.folderNotes();
    // A flush page pads its notes itself, in a row: a stack there would share the diff's room.
    if (page.flush === true && notes.length > 0) return { ...page, body: [el("ui-row", { padInline: 3, padBlock: 2 }, notes), ...page.body] };
    return { ...page, body: [...notes, ...page.body] };
  }

  private folderNotes(): ElementNode[] {
    const slug = viewedFolder();
    if (slug !== null) return this.changes?.state === "ok" ? [worktreeBanner(this.w, slug, this.worktree, () => lookAt(null))] : [];
    const gone = goneFolder();
    return gone === null ? [] : [el("ui-text", { size: "small", tone: "warning" }, [this.w.t("wt.wentBack", { slug: gone })])];
  }

  private drawPage(): Page {
    const w = this.w;
    if (this.changes === null) {
      // A review or a comparison draws its own header and spinner from the first frame (a reload of its address).
      const own = this.loadFailed ? null : this.pendingPage();
      if (own !== null) return own;
      const head = pageHead({ title: w.t("overviewTitle") });
      if (!this.loadFailed) return { head, body: [el("ui-spinner", { label: w.t("loading") })] };
      return { head, body: [notLoadedPage(w, "missing.repository", () => void this.load())] };
    }
    if (this.changes.state !== "ok") {
      // git itself failed (told in a toast): what is missing; else what the folder is.
      const body = failedState(this.changes.state) ? [repositoryNotLoaded(w, this.changes.state, () => void this.load())] : stateNotice(w, this.changes);
      return { head: this.repoHead(), body };
    }
    const pending = this.pending ? this.pendingPage() : null;
    if (pending !== null) return pending;
    // A later read that failed leaves the changes read before on the page: its toast said so.
    const notes: ElementNode[] = [];
    if (this.mode() === "compare") {
      const page = this.compare.draw();
      return { head: page.head, body: [...notes, ...page.body] };
    }
    if (this.mode() === "review") return this.review.draw();
    if (this.changes.operation) notes.push(el("ui-text", { tone: "warning" }, [w.t("operation", { operation: this.changes.operation })]));
    if (this.place.path === "") {
      const page = this.overview(this.changes);
      return { head: page.head, body: [...page.body, ...notes] };
    }
    const page = this.fileView(this.changes);
    return { head: page.head, body: [...notes, ...page.body] };
  }

  /** The overview's header: Git, the branch line when there is one, and Refresh. */
  private repoHead(facts: ElementNode[] = []): ElementNode<"ui-page-header"> {
    const w = this.w;
    const refresh: ToolbarItem = { key: "refresh", label: w.t("refresh"), icon: "refresh-cw" };
    return pageHead({ title: w.t("overviewTitle") }, facts, { label: w.t("repoActions"), overflowLabel: w.t("moreActions"), items: [refresh], press: () => void this.load() });
  }

  private overview(changes: ChangesOk): Page {
    const w = this.w;
    return {
      head: this.repoHead(branchFacts(w, changes)),
      body: [
        el("ui-text", {}, [changes.files === 0 ? w.t("overviewClean") : `${w.plural("files", changes.files)}. ${w.t("overviewHint")}`]),
        el("ui-text", { emphasis: "low", size: "small" }, [w.t("readOnlyNote")]),
        ...this.history.draw(),
      ],
    };
  }

  private fileView(changes: ChangesOk): Page {
    const w = this.w;
    const path = this.place.path;
    const found = changesOf(changes, path);
    const change = pickChange(found, this.place.side);
    const mode = this.mode();
    const title = { title: path, truncate: "middle" as const };
    if (mode === "blame") {
      const items: ToolbarItem[] = change === null ? [] : [{ key: "diff", label: w.t("showDiff"), icon: "file-code", show: "auto" }];
      return { head: pageHead({ ...title, meta: w.t("blameTitle") }, [], this.fileBar([...items, ...this.editorItem(), this.refreshItem()])), body: this.blame.draw(path) };
    }
    if (change === null) {
      return { head: pageHead(title), body: [el("ui-text", { emphasis: "low" }, [w.t("noSuchChange", { path })]), el("ui-row", {}, [el("ui-link", { href: overviewHref() }, [w.t("backToOverview")])])] };
    }
    const letter = change.row.letter;
    const head = { ...title, badge: { label: shownLetter(letter), tone: letterTone(letter, change.side) }, meta: letterMeaning(w, letter) };
    const facts: ElementNode[] = [];
    if (this.file?.ok) {
      const f = this.file.value;
      if (!f.binary && f.added > 0) facts.push(el("ui-text", { tone: "success" }, [w.t("added", { count: f.added })]));
      if (!f.binary && f.removed > 0) facts.push(el("ui-text", { tone: "danger" }, [w.t("removed", { count: f.removed })]));
    }
    if (change.row.from !== undefined) facts.push(el("ui-text", { emphasis: "low" }, [w.t("renamedFrom", { from: change.row.from })]));
    if (mode === "conflict") {
      const items: ToolbarItem[] = [{ key: "diff", label: w.t("showDiff"), icon: "file-code", show: "auto" }, ...this.editorItem(), this.refreshItem()];
      return { head: pageHead(head, facts, this.fileBar(items)), body: this.conflict.draw(path) };
    }
    const bar = this.fileBar(this.diffActions(change.side), this.controls(found.map((f) => f.side), change.side));
    return { head: pageHead(head, facts, bar), body: this.body() };
  }

  /** Open in editor, for a file that is there (a diff says when it is not). */
  private editorItem(): ToolbarItem[] {
    return [{ key: "editor", label: this.w.t("openInEditor"), icon: "file-pen", show: "auto" }];
  }

  private refreshItem(): ToolbarItem {
    return { key: "refresh", label: this.w.t("refreshLabel"), icon: "refresh-cw", iconOnly: true };
  }

  /** A file's toolbar: its controls, and actions that open its diff, its blame or the editor, or read the repository again. */
  private fileBar(items: ToolbarItem[], controls: ElementNode[] = []): HeadBar {
    const w = this.w;
    return {
      label: w.t("actionsLabel"),
      overflowLabel: w.t("moreActions"),
      items,
      controls,
      press: (key) => {
        const path = this.place.path;
        if (key === "editor") navigate({ route: editorHref(path) });
        else if (key === "blame") navigate({ route: viewHref(path, null, "blame") });
        else if (key === "resolve") navigate({ route: diffHref(path, "conflict") });
        else if (key === "diff") navigate({ route: viewHref(path, this.current()?.side ?? this.place.side, "diff") });
        else void this.load();
      },
    };
  }

  /** The diff's controls: which of the file's changes, Unified | Split, and the whitespace option. */
  private controls(sides: DiffSideName[], side: DiffSideName): ElementNode[] {
    return diffControls(this.w, {
      sides,
      side,
      layout: this.layout ?? defaultLayout(this.size),
      whitespace: this.whitespace ?? (this.file?.ok ? this.file.value.whitespace : "all"),
      setSide: (picked) => {
        this.place = { ...this.place, side: picked };
        void this.loadFile(++this.asked);
      },
      setLayout: (layout) => {
        this.layout = layout;
        if (this.diff) send(setProp(this.diff, "layout", layout));
      },
      setWhitespace: (option) => {
        this.whitespace = option;
        void this.loadFile(++this.asked);
      },
    });
  }

  /** The diff's actions: Open in editor, Resolve conflicts, Blame, Refresh. */
  private diffActions(side: DiffSideName): ToolbarItem[] {
    const w = this.w;
    const actions: ToolbarItem[] = [];
    if (this.file?.ok && onDisk(this.file.value)) actions.push(...this.editorItem());
    if (side === "conflict") actions.push({ key: "resolve", label: w.t("resolve"), icon: "git-branch", show: "auto" });
    if (side !== "untracked") actions.push({ key: "blame", label: w.t("blame"), icon: "clock", show: "auto" });
    actions.push(this.refreshItem());
    return actions;
  }

  private body(): ElementNode[] {
    const w = this.w;
    const path = this.place.path;
    if (this.file === null) return [el("ui-spinner", { label: w.t("loading") })];
    if (!this.file.ok) return [notLoaded(w, "missing.diff", () => void this.load())];
    const f = this.file.value;
    const option = w.t(`ws.${isWhitespace(f.whitespace) ? f.whitespace : "all"}`);
    if (f.submodule) return [el("ui-text", { emphasis: "low" }, [w.t("submoduleFile", { path })])];
    if (f.binary) return [el("ui-text", { emphasis: "low" }, [w.t("binaryFile", { path })])];
    if (f.noChange) {
      return [
        el("ui-text", {}, [w.t("noChangeWs", { path, option })]),
        el("ui-row", {}, [
          el("ui-button", { size: "small" }, [w.t("showAll")], {
            press: () => {
              this.whitespace = "all";
              void this.loadFile(++this.asked);
            },
          }),
        ]),
      ];
    }
    if (f.tooLarge && !this.forced.has(path)) {
      return [
        el("ui-text", {}, [w.t("tooLarge", { path, limit: f.maxDiffKB })]),
        el("ui-row", {}, [
          el("ui-button", { size: "small" }, [w.t("loadDiff")], {
            press: () => {
              this.forced.add(path);
              this.render();
            },
          }),
        ]),
      ];
    }
    return [this.diffNode(f)];
  }

  /** The diff: ui-diff draws its own count of changes, their previous and next, and its failures. */
  private diffNode(f: FileDiff): ElementNode<"ui-diff"> {
    const w = this.w;
    const { a, b } = diffSides(f, { a: w.t(`label.${f.a.ref}`), b: w.t(`label.${f.b.ref}`) });
    this.diff = el("ui-diff", { path: f.path, layout: this.layout ?? defaultLayout(this.size), a, b, mode: "view", whitespace: isWhitespace(f.whitespace) ? f.whitespace : "all" }, [], {
      // The IDE layer of the working copy found a place: Files' tab opens it, as the editor's own does.
      navigate: ({ path, line }) => { navigate({ route: editorHref(path, line) }); },
      references: (found) => { this.references.show(this.w, this.root, this.rootEnd, found); },
    });
    return this.diff;
  }
}
