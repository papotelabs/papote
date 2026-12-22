// The branch switcher's drawing (wiki: Git plugin › The tab and the panes, decision 11; mockup
// papote/dev#dev-branch): the chip in the top bar and its dropdown, a `ui-popover` the shell
// portals above the bar. The filter and the new branch's name are fields the shell owns, so they
// are made once and kept; the parts around them are drawn again when what they show changes.
// The dropdown lists little at first: the starred branches and the five last used, then sections
// the person unfolds (branchLists.ts, branchSections.ts); a filter searches them all. With
// worktrees (wiki: Git plugin › Worktrees › The worktree selector; mockups git-worktrees 2 and 3),
// the Worktrees section picks the folder looked at (`navigate` with `worktree`); while a worktree
// is looked at the chip is accent with its branch (its conversation in the tooltip), the dropdown starts with Back
// to the main checkout, and Switch, Create and Track are off. Its reads are branchRead.ts's, its
// panels and Fetch row branchPanels.ts's, its right-click menu branchMenu.ts's, the quick Pull and
// Push buttons after the chip branchQuick.ts's. What a write came to, why git refused it and why
// the list was not read are toasts (branchTell.ts), never drawn in the dropdown.

import { ROOT_ID, call, el, insert, navigate, refill, remove, send, setProp, setText, text, type ElementNode, type ViewSize, type WireText } from "@papote/plugin/view";
import { asFetched, asPulled, asSwitched, type Branches, type BranchesOk, type Refusal } from "../shared/branches.ts";
import type { WorktreesOk } from "../shared/worktrees.ts";
import { BRANCH_ICON, CHIP_REM, CHIP_REM_COMPACT, chipFace, fetchRemote, fetchedWords, localValue, parseValue, type Action } from "./branchModel.ts";
import { ListsDrawer } from "./branchLists.ts";
import { chipMenu } from "./branchMenu.ts";
import { asPushedList, busyPanel, fetchRow, notReadPanel, pulledWords, pushedWords, small, type PullMode } from "./branchPanels.ts";
import { quickButtons, quickNodes } from "./branchQuick.ts";
import { Picks } from "./branchPicks.ts";
import { readBranches, readWorktrees } from "./branchRead.ts";
import { lists } from "./branchSections.ts";
import { tellNotRead, tellWrite } from "./branchTell.ts";
import { branchReviewHref } from "./reviewEntry.ts";
import { words, type Words } from "./strings.ts";
import { fallBack, goneFolder, lookAt, viewedFolder, withFolder } from "./folder.ts";
import { MAIN_VALUE, parseWorktreeValue, rowOf, worktreeFace, worktreeValue } from "./worktreeModel.ts";

type Box = ElementNode<"ui-stack">;

/** The dropdown's width in rem, the mockup's; the window's width at phone size. */
const POPOVER_REM = 23;

export class BranchSwitcher {
  private w: Words;
  /** The top bar's size class: at `compact` (a phone) the counts are hidden and the chip narrower. */
  private size: ViewSize;
  private list: Branches | null = null;
  /** Why the last read gave no branch list, in words; null when it gave one. */
  private failure: string | null = null;
  private asked = 0;
  /** A write under way: the lists and actions are off, Fetch says it is fetching. */
  private working: "write" | "fetch" | null = null;
  private open = false;
  private filter = "";
  private creating = false;
  private newName = "";
  private warning: string | null = null;
  private readonly sizes = new Map<string, number>();

  private readonly chip: ElementNode<"ui-chip">;
  /** Holds the chip and the quick buttons: a `ui-chip` sends no `contextmenu`, the row around it does. */
  private readonly holder: ElementNode<"ui-row">;
  /** The quick Pull and Push buttons after the chip, with their tooltips. */
  private readonly quick: ElementNode<"ui-row"> = el("ui-row", { gap: 1, align: "center" });
  /** The right-click menu is drawn, as the root's fourth node. */
  private menuShown = false;
  private readonly tooltip: ElementNode<"ui-tooltip">;
  private readonly popover: ElementNode<"ui-popover">;
  private readonly filterField: ElementNode<"ui-text-field">;
  private readonly notices: Box = el("ui-stack", { gap: 2 });
  /** The favourites and recent rows, then the sections (Local branches, Worktrees, Remote branches). */
  private readonly drawer = new ListsDrawer({ choose: (value) => this.choose(value), star: (value, on) => this.star(value, on) });
  private readonly picks = new Picks();
  /** Back to the main checkout, first in the dropdown while a worktree is looked at. */
  private readonly back: Box = el("ui-stack", { gap: 1 });
  /** The worktrees, read while the dropdown is open or a worktree is looked at. */
  private worktrees: WorktreesOk | null = null;
  /** The whole list, read once each time the dropdown opens: the reads while it stays open share it. */
  private allTrees: Promise<WorktreesOk | null> | null = null;
  private readonly createBox: Box = el("ui-stack", { gap: 2 });
  private readonly fetchBox: Box = el("ui-stack", { gap: 1 });
  private nameField: ElementNode<"ui-text-field"> | null = null;
  private createFrom: WireText | null = null;

  constructor(locale: string, size: ViewSize) {
    this.w = words(locale);
    this.size = size;
    this.chip = el("ui-chip", { caret: true, size: "small", icon: BRANCH_ICON, label: "", mono: true }, [], { press: () => this.toggle() });
    this.holder = el("ui-row", { align: "center", gap: 1 }, [this.chip, this.quick], { contextmenu: ({ x, y }) => this.openMenu({ x, y }) });
    this.tooltip = el("ui-tooltip", { for: this.chip.id, text: "" });
    // Escape with text in it sends an empty `input`: the filter resets the same way.
    this.filterField = el("ui-text-field", { label: this.w.t("filterBranches"), labelHidden: true, placeholder: this.w.t("filterBranches"), search: true, keyHint: this.w.t("br.escKey") }, [], {
      input: ({ value }) => {
        this.filter = value;
        this.drawLists();
      },
    });
    this.popover = el("ui-popover", { open: false, anchor: this.chip.id, placement: "bottom-start", label: this.w.t("br.switch"), width: POPOVER_REM, compactWidth: "fill" }, [
      el("ui-stack", { gap: 2 }, [this.back, this.filterField, this.notices, this.drawer.box, el("ui-divider"), this.createBox, this.fetchBox]),
    ], { close: () => this.close() });
  }

  /** Draws the chip and its closed popover; call once. */
  mount(): void {
    send(insert(ROOT_ID, 0, this.holder), insert(ROOT_ID, 1, this.tooltip), insert(ROOT_ID, 2, this.popover));
    this.drawChip();
    void this.picks.load().then(() => { this.drawLists(); });
  }

  setLocale(locale: string): void {
    this.w = words(locale);
    const filter = this.w.t("filterBranches");
    send(setProp(this.filterField, "label", filter), setProp(this.filterField, "placeholder", filter), setProp(this.filterField, "keyHint", this.w.t("br.escKey")), setProp(this.popover, "label", this.w.t("br.switch")));
    this.nameField = null;
    this.drawAll();
  }

  setSize(size: ViewSize): void {
    this.size = size;
    this.drawChip();
  }

  /** Another folder is looked at: drops what the old one showed, then reads the new one. */
  async switchFolder(): Promise<void> {
    this.asked += 1;
    this.list = null;
    this.worktrees = null;
    this.allTrees = null;
    this.failure = null;
    this.drawAll();
    await this.load();
  }

  /** Whether a write is under way: its answer carries the list, so a notice meanwhile is not followed. */
  get busy(): boolean {
    return this.working !== null;
  }

  /**
   * Reads the branches of the folder looked at again, and the worktrees while the dropdown is
   * open or a worktree is looked at; a later read wins over an earlier one. A worktree found gone
   * sends the address back to the main checkout, and the chip keeps what it showed meanwhile.
   * `branches` is sent first: the backend answers one call at a time (branchRead.ts).
   */
  async load(): Promise<void> {
    const ask = ++this.asked;
    const read = readBranches(this.w);
    const trees = this.readTrees();
    const { answer: got, failure } = await read;
    let answer = got;
    const worktrees = await trees;
    if (ask !== this.asked) return;
    if (answer?.state === "worktree-gone") {
      fallBack();
      answer = null;
    }
    if (answer || !this.list) this.list = answer;
    this.failure = failure;
    this.worktrees = worktrees;
    if (failure !== null) tellNotRead(this.w, failure, () => this.refresh());
    this.drawAll();
  }

  /** The worktrees: the whole list for the open dropdown, once per opening; else the row of the worktree looked at, for the chip. */
  private readTrees(): Promise<WorktreesOk | null> {
    if (this.open) return (this.allTrees ??= readWorktrees(null));
    const slug = viewedFolder();
    return slug === null ? Promise.resolve(null) : readWorktrees(slug);
  }

  /** Refresh: the branches and, in the open dropdown, the whole list of worktrees again. */
  private refresh(): void {
    this.allTrees = null;
    void this.load();
  }

  private ok(): BranchesOk | null {
    return this.list?.state === "ok" ? this.list : null;
  }

  private toggle(): void {
    if (this.open) return this.close();
    this.open = true;
    send(setProp(this.popover, "open", true));
    this.drawAll();
    void this.load();
  }

  private close(): void {
    this.open = false;
    this.allTrees = null;
    this.creating = false;
    this.warning = null;
    send(setProp(this.popover, "open", false));
    this.drawAll();
  }

  private drawAll(): void {
    this.drawChip();
    this.drawBack();
    this.drawNotices();
    this.drawLists();
    this.drawCreate();
    this.drawFetch();
  }

  /** Branch writes but Fetch are off: an operation, a write under way, or a worktree looked at (its branch is its conversation's). */
  private off(b: BranchesOk): boolean {
    return this.working !== null || b.operation !== null || viewedFolder() !== null;
  }

  private drawBack(): void {
    if (!this.open || viewedFolder() === null) return this.fill(this.back, []);
    this.fill(this.back, [
      el("ui-row", {}, [el("ui-button", { emphasis: "low", icon: "arrow-left" }, [this.w.t("wt.back")], { press: () => this.lookAt(MAIN_VALUE) })]),
    ]);
  }

  /** A worktree's row chosen: the shell looks at that folder, and every view is told. */
  private lookAt(value: string): void {
    const slug = parseWorktreeValue(value);
    if (slug === undefined) return this.drawLists();
    if (slug !== null) this.picks.use(worktreeValue(slug));
    this.close();
    if (slug !== viewedFolder()) lookAt(slug);
  }

  /** A row's star pressed: the favourites change, and the lists with them. */
  private star(value: string, on: boolean): void {
    this.picks.star(value, on);
    this.drawLists();
  }

  private fill(box: ElementNode, nodes: ElementNode[]): void {
    send(...refill(box, this.sizes.get(box.id) ?? 0, nodes));
    this.sizes.set(box.id, nodes.length);
  }

  private drawChip(): void {
    const slug = viewedFolder();
    const plain = chipFace(this.w, this.list, this.failure ?? false);
    const face = slug !== null && this.ok() ? worktreeFace(this.w, plain, slug, rowOf(this.worktrees, slug)) : plain;
    const compact = this.size === "compact";
    const quick = quickButtons(this.w, { b: this.ok(), compact, worktree: slug !== null });
    // The name is the label, the one part the shell cuts; the children keep the chip's colour.
    const children: ElementNode[] = [];
    // At phone width the chip has the room the bar leaves: an operation shows as its warning icon
    // and the branch, the step in the tooltip, rather than a name cut to one letter. On the main
    // checkout the quick buttons carry the counts (↑ ahead, ↓ behind): the chip leaves them out.
    // A worktree's counts are its commits ahead of its base, which no button says: they stay.
    if (face.op && !compact) children.push(el("ui-text", { size: "small", emphasis: "high" }, [face.op]));
    else if (face.counts && !compact && (quick.length === 0 || slug !== null)) children.push(el("ui-text", { size: "small" }, [face.counts]));
    this.fill(this.chip, children);
    this.fill(this.quick, quickNodes(quick, this.working === null, { pull: () => void this.pull("ff-only"), push: (publish) => void this.push(publish) }));
    send(
      setProp(this.chip, "label", face.name),
      setProp(this.chip, "mono", face.mono),
      setProp(this.chip, "dashed", face.dashed),
      setProp(this.chip, "maxWidth", compact ? CHIP_REM_COMPACT : CHIP_REM),
      setProp(this.chip, "icon", face.icon),
      setProp(this.chip, "tone", face.tone),
      setProp(this.tooltip, "text", face.tooltip),
    );
  }

  private drawNotices(): void {
    const nodes: ElementNode[] = [];
    const b = this.ok();
    if (b?.operation) nodes.push(busyPanel(this.w, b));
    // Not read (why is a toast): what is missing, with Retry. Else what the folder is, as a state.
    else if (this.failure !== null) nodes.push(notReadPanel(this.w, () => this.refresh()));
    else if (this.list && this.list.state !== "ok") {
      const state = this.w.maybe(`state.${this.list.state}`, this.list.state);
      nodes.push(el("ui-text", { emphasis: "low" }, [`${state}: ${this.list.message}`]));
    }
    if (this.warning) nodes.push(el("ui-text", { size: "small", tone: "warning" }, [this.warning]));
    const gone = goneFolder();
    if (viewedFolder() === null && gone !== null) nodes.push(el("ui-text", { size: "small", tone: "warning" }, [this.w.t("wt.wentBack", { slug: gone })]));
    if (this.open && viewedFolder() !== null) nodes.push(small(this.w.t("wt.branchesOff")));
    this.fill(this.notices, nodes);
  }

  /** The lists, drawn while the dropdown is open: the top list and the sections, or the filter's matches. */
  private drawLists(): void {
    const b = this.ok();
    if (!b || !this.open) return this.drawer.draw(this.w, null);
    const { favorites, history } = this.picks;
    this.drawer.draw(this.w, lists({ w: this.w, b, trees: this.worktrees, favorites, history, off: this.off(b), now: Date.now(), viewed: viewedFolder(), filter: this.filter }));
  }

  /**
   * A row chosen: a local branch is switched to, a remote one checked out as a new local one, a
   * worktree looked at.
   */
  private choose(value: string): void {
    const picked = parseValue(value);
    if (picked) {
      void (picked.kind === "local" ? this.switchTo(picked.name) : this.track(picked.name));
      return;
    }
    this.lookAt(value);
  }

  private drawCreate(): void {
    const b = this.ok();
    if (!b || !this.open) {
      this.nameField = null;
      return this.fill(this.createBox, []);
    }
    const from = this.w.t("br.createFrom", { branch: b.detached ? "HEAD" : (b.branch ?? "HEAD"), head: b.head ?? "—" });
    const off = this.off(b);
    if (!this.creating) {
      this.nameField = null;
      return this.fill(this.createBox, [
        el("ui-row", { gap: 2, align: "center", justify: "between" }, [
          el("ui-button", { emphasis: "low", icon: "plus", disabled: off }, [this.w.t("br.create")], { press: () => this.startCreate() }),
          small(from),
        ]),
      ]);
    }
    if (this.nameField && this.createFrom) {
      // Kept while the person types: only what it says around it changes.
      send(setText(this.createFrom, this.w.t("br.createTitle", { from })), setProp(this.nameField, "disabled", off));
      return;
    }
    this.createFrom = text(this.w.t("br.createTitle", { from }));
    // The title above names it on screen, as the mockup's label does; this is its accessible name.
    this.nameField = el("ui-text-field", { label: this.w.t("br.createName"), labelHidden: true, value: this.newName, disabled: off }, [], {
      input: ({ value }) => { this.newName = value; },
      submit: ({ value }) => { this.newName = value; void this.create(); },
    });
    // The mockup's `.br-create`: the accent's soft box, its own padding.
    this.fill(this.createBox, [
      el("ui-panel", { label: this.w.t("br.createName"), tone: "primary" }, [
        el("ui-text", { size: "small", emphasis: "high" }, [this.createFrom]),
        this.nameField,
        small(this.w.t("br.createHint")),
        el("ui-row", { gap: 2, justify: "end" }, [
          el("ui-button", { emphasis: "low", size: "small" }, [this.w.t("br.cancel")], { press: () => { this.creating = false; this.drawCreate(); } }),
          el("ui-button", { tone: "primary", size: "small" }, [this.w.t("br.createGo")], { press: () => void this.create() }),
        ]),
      ]),
    ]);
  }

  private drawFetch(): void {
    const b = this.ok();
    this.fill(this.fetchBox, b && this.open ? [fetchRow(this.w, b, this.working, () => void this.fetch())] : []);
  }

  private startCreate(): void {
    this.creating = true;
    this.newName = "";
    this.nameField = null;
    this.drawCreate();
  }

  /**
   * Runs a write; its answer replaces the list. Its start, then `said` of its answer or why git
   * refused it, are toasts (branchTell.ts): the dropdown draws neither.
   */
  private async write<T extends { ok: true; list: Branches | null }>(
    kind: "write" | "fetch",
    action: Action,
    handler: string,
    args: Record<string, unknown>,
    check: (v: unknown) => T | Refusal | null,
    said: (done: T) => string,
  ): Promise<T | null> {
    this.working = kind;
    this.warning = null;
    this.drawAll();
    const telling = tellWrite(this.w, action);
    let answer: T | Refusal | null = null;
    try {
      answer = check(await call(handler, withFolder(args)));
    } catch (e) {
      answer = { ok: false, reason: "failed", message: e instanceof Error ? e.message : String(e) };
    }
    this.working = null;
    answer ??= { ok: false, reason: "failed", message: this.w.t("answerUnreadable") };
    if (answer.ok) {
      if (answer.list) this.list = answer.list;
      this.asked++;
      telling.done(said(answer));
    } else {
      telling.refused(answer);
    }
    this.drawAll();
    return answer.ok ? answer : null;
  }

  private readonly switched = (done: { branch: string }): string => this.w.t("br.switched", { branch: done.branch });

  private async switchTo(branch: string): Promise<void> {
    const b = this.ok();
    if (!b || this.working) return;
    if (branch === b.branch) return this.close();
    const done = await this.write("write", { kind: "switch", target: branch }, "branch.switch", { branch }, asSwitched, this.switched);
    this.finish(done);
  }

  private async track(ref: string): Promise<void> {
    if (this.working) return;
    const done = await this.write("write", { kind: "track", target: ref }, "branch.track", { ref }, asSwitched, this.switched);
    this.finish(done);
  }

  private async create(): Promise<void> {
    const name = this.newName.trim();
    if (this.working || name === "") return;
    const done = await this.write("write", { kind: "create", target: name }, "branch.create", { name }, asSwitched, this.switched);
    this.finish(done);
  }

  /** A switch that worked is a use (Recent), and closes the dropdown unless git warned of something. */
  private finish(done: { branch: string; warning?: string } | null): void {
    if (!done) {
      // The listbox showed the choice at once: put the current branch back.
      this.drawLists();
      return;
    }
    this.picks.use(localValue(done.branch));
    if (done.warning) {
      this.warning = this.w.t("br.warning", { branch: done.branch, warning: done.warning });
      this.creating = false;
      this.drawAll();
      return;
    }
    this.close();
  }

  private async fetch(): Promise<void> {
    const b = this.ok();
    const remote = b ? fetchRemote(b) : null;
    if (this.working || !remote) return;
    await this.write("fetch", { kind: "fetch", target: remote.name }, "fetch", {}, asFetched, (done) => fetchedWords(this.w, done));
  }

  /** The chip's right-click menu (one at a time), at `at` in the view. */
  private openMenu(at: { x: number; y: number }): void {
    if (this.open) this.close();
    this.closeMenu();
    this.menuShown = true;
    const b = this.ok();
    const review = this.reviewHref();
    send(insert(ROOT_ID, 3, chipMenu(this.w, at, { b, idle: this.working === null, canCreate: b !== null && !this.off(b), review: review?.branch ?? null }, {
      review: () => { if (review) navigate(review.href); },
      close: () => this.closeMenu(),
      fetch: () => void this.fetch(),
      pull: (mode) => void this.pull(mode),
      push: (publish) => void this.push(publish),
      create: () => this.openCreate(),
      refresh: () => this.refresh(),
    })));
  }

  /** The Review of the branch looked at (a worktree's, with its folder), its address; null when there is nothing to compare. */
  private reviewHref(): { branch: string; href: string } | null {
    const b = this.ok();
    const slug = viewedFolder();
    const row = slug === null ? null : rowOf(this.worktrees, slug);
    const branch = slug === null ? (b?.detached === true ? null : (b?.branch ?? null)) : (row?.branch ?? null);
    const href = branch === null ? null : branchReviewHref(branch, b, row);
    return branch === null || href === null ? null : { branch, href };
  }

  private closeMenu(): void {
    if (!this.menuShown) return;
    this.menuShown = false;
    send(remove(ROOT_ID, 3));
  }

  private async pull(mode: PullMode): Promise<void> {
    const b = this.ok();
    if (!b || this.working) return;
    await this.write("write", { kind: "pull", target: b.branch ?? "HEAD" }, "pull", { mode }, asPulled, (done) => pulledWords(this.w, done));
  }

  private async push(publish: boolean): Promise<void> {
    const b = this.ok();
    if (!b || this.working) return;
    await this.write("write", { kind: "push", target: b.branch ?? "HEAD" }, "push", publish ? { setUpstream: true } : {}, asPushedList, (done) => pushedWords(this.w, done));
  }

  /** New branch… of the menu: the dropdown, open on its name field. */
  private openCreate(): void {
    if (!this.open) this.toggle();
    this.startCreate();
  }
}

