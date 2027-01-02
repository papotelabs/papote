// The branch selector's drawing (wiki: Git plugin › The tab and the panes, decision 11; mockup
// papote/dev#dev-branch): the chip in the top bar and its dropdown, a `ui-popover` the shell
// portals above the bar. Beside it stands the folder selector (folderView.ts): which folder the
// Git views look at (the main checkout or a conversation's worktree) and which branch that folder
// is on are two controls, so a row of one never does the other's work.
//
// The dropdown lists little at first: the starred branches and the five last used, then sections
// the person unfolds (branchLists.ts, branchSections.ts); a filter searches them all. Under them,
// Create branch from here… (branchCreate.ts) and Fetch, Pull and Push (branchSync.ts). While a
// conversation's worktree is looked at (wiki: Git plugin › Worktrees) the branch is locked: it is
// the conversation's, and git refuses a branch checked out in another worktree. The chip then
// carries a lock, its tooltip and the top of the dropdown say why, the rows are drawn disabled and
// Create is off; Fetch, Pull and Push still work there, since they switch nothing.
// Its reads are branchRead.ts's, its right-click menu branchMenu.ts's, the quick Pull and Push
// buttons after the chip branchQuick.ts's. What a write came to, why git refused it and why the
// list was not read are toasts (branchTell.ts), never drawn in the dropdown.

import { ROOT_ID, call, el, insert, navigate, refill, remove, send, setProp, type ElementNode, type ViewSize } from "@papote/plugin/view";
import { asFetched, asPulled, asSwitched, type Branches, type BranchesOk, type Refusal } from "../shared/branches.ts";
import type { WorktreeRow } from "../shared/worktrees.ts";
import { CreateBox } from "./branchCreate.ts";
import { BRANCH_ICON, chipFace, chipWidths, fetchRemote, fetchedWords, localValue, parseValue, type Action } from "./branchModel.ts";
import { ListsDrawer } from "./branchLists.ts";
import { chipMenu } from "./branchMenu.ts";
import { asPushedList, busyPanel, folderRow, lockedPanel, notReadPanel, pulledWords, pushedWords, type PullMode } from "./branchPanels.ts";
import { quickButtons, quickNodes } from "./branchQuick.ts";
import { Picks } from "./branchPicks.ts";
import { readBranches, readWorktrees } from "./branchRead.ts";
import { lists, type Lists } from "./branchSections.ts";
import { SyncBar } from "./branchSync.ts";
import { tellNotRead, tellWrite } from "./branchTell.ts";
import { checkLeft, fallBack, goneFolder, lookAt, viewedFolder, withFolder } from "./folder.ts";
import { hasWorktrees } from "./folderModel.ts";
import { FolderPicker } from "./folderView.ts";
import { chipReview } from "./reviewEntry.ts";
import { words, type Words } from "./strings.ts";
import { lockedFace, rowOf } from "./worktreeModel.ts";

type Box = ElementNode<"ui-stack">;

/** The dropdown's width in rem, the mockup's; the window's width at phone size. */
const POPOVER_REM = 23;
/** Where the right-click menu goes among the root's nodes: after the chips' row, the tooltip and the two dropdowns. */
const MENU_AT = 4;

export class BranchSwitcher {
  private w: Words;
  /** The top bar's size class: at `compact` (a phone) the counts are hidden and the chips narrower. */
  private size: ViewSize;
  private list: Branches | null = null;
  /** Why the last read gave no branch list, in words; null when it gave one. */
  private failure: string | null = null;
  private asked = 0;
  /** A write under way: the lists and actions are off, Fetch says it is fetching. */
  private working: "write" | "fetch" | null = null;
  private open = false;
  private filter = "";
  private warning: string | null = null;
  private readonly sizes = new Map<string, number>();

  private readonly chip: ElementNode<"ui-chip">;
  /** Holds the branch chip, the quick buttons and the folder chip: a `ui-chip` sends no `contextmenu`, the row around it does. */
  private readonly holder: ElementNode<"ui-row">;
  /** The branch chip and, when drawn, the folder chip: one joined block. */
  private readonly group: ElementNode<"ui-row">;
  /** The quick Pull and Push buttons after the chip, with their tooltips. */
  private readonly quick: ElementNode<"ui-row"> = el("ui-row", { gap: 1, align: "center" });
  /** The right-click menu is drawn, as the root's last node. */
  private menuShown = false;
  private readonly tooltip: ElementNode<"ui-tooltip">;
  private readonly popover: ElementNode<"ui-popover">;
  /** The dropdown's parts, in order: `topBox`, the filter, `notices`, the lists, a divider, Create, Fetch Pull Push. */
  private readonly body: Box;
  /** Drawn while there may be branches to filter (not in a folder Git cannot read): built again each time it comes back. */
  private filterField: ElementNode<"ui-text-field">;
  private filterShown = true;
  /**
   * First in the dropdown: at phone width the folder looked at, as a button (the bar has no room
   * there for the folder chip); while a worktree is looked at, why the branch is locked.
   */
  private readonly topBox: Box = el("ui-stack", { gap: 2 });
  /** What `topBox` holds now (`drawTop`), or null to draw it again. */
  private topShown: string | null = null;
  private readonly notices: Box = el("ui-stack", { gap: 2 });
  /** The favourites and recent rows, then the sections (Local branches, In worktrees, Remote branches). */
  private readonly drawer = new ListsDrawer({ choose: (value) => this.choose(value), star: (value, on) => this.star(value, on) });
  private readonly picks = new Picks();
  private readonly creator = new CreateBox((name) => void this.create(name));
  /** Fetch, Pull and Push, last in the dropdown. */
  private readonly sync = new SyncBar({ fetch: () => void this.fetch(), pull: () => void this.pull("ff-only"), push: (publish) => void this.push(publish) });
  /** The folder selector, after the chip: the main checkout or a conversation's worktree. */
  private readonly folder: FolderPicker;
  /** The row of the worktree looked at, read alone for the chips' faces and the Review entry. */
  private row: WorktreeRow | null = null;

  constructor(locale: string, size: ViewSize) {
    this.w = words(locale);
    this.size = size;
    // Its width set from the first frame: "Branch…" and then the name take the same room.
    this.chip = el("ui-chip", { caret: true, size: "small", icon: BRANCH_ICON, label: "", mono: true, ...chipWidths(size) }, [], { press: () => this.toggle() });
    this.group = el("ui-row", { align: "center", gap: 0 }, [this.chip]);
    this.holder = el("ui-row", { align: "center", gap: 1 }, [this.group, this.quick], { contextmenu: ({ x, y }) => this.openMenu({ x, y }) });
    // The folder chip comes right after the branch chip in the group, when there is a folder to
    // choose: the two are one block (`join`), the quick buttons stand after it.
    const place = { row: this.group, at: 1, beside: this.chip.id, joined: (on: boolean) => { send(setProp(this.chip, "join", on ? "start" : null)); } };
    this.folder = new FolderPicker(this.w, size, this.picks, place, () => this.yieldTo());
    this.tooltip = el("ui-tooltip", { for: this.chip.id, text: "" });
    this.filterField = this.newFilter();
    this.body = el("ui-stack", { gap: 2 }, [this.topBox, this.filterField, this.notices, this.drawer.box, el("ui-divider"), this.creator.box, this.sync.box]);
    this.popover = el("ui-popover", { open: false, anchor: this.chip.id, placement: "bottom-start", label: this.w.t("br.switch"), width: POPOVER_REM, compactWidth: "fill" }, [this.body], { close: () => this.close() });
  }

  /** The branch filter. Escape with text in it sends an empty `input`: the filter resets the same way. Enter takes the one branch it leaves. */
  private newFilter(): ElementNode<"ui-text-field"> {
    const filter = this.w.t("filterBranches");
    return el("ui-text-field", { label: filter, labelHidden: true, placeholder: filter, search: true, keyHint: this.w.t("br.escKey") }, [], {
      input: ({ value }) => {
        this.filter = value;
        this.drawLists();
      },
      submit: () => this.pickOnly(),
    });
  }

  /**
   * The filter and the divider above Create, drawn while there may be branches: not in a folder
   * Git cannot read (no repository, a linked worktree), nor after a read that gave no list, where
   * nothing is listed to filter or to divide.
   */
  private drawFilter(): void {
    const want = this.list === null ? this.failure === null : this.list.state === "ok";
    if (want === this.filterShown) return;
    this.filterShown = want;
    if (want) {
      this.filterField = this.newFilter();
      send(insert(this.body, 1, this.filterField), insert(this.body, 4, el("ui-divider")));
      return;
    }
    this.filter = "";
    // The divider first: its index is counted with the filter still there.
    send(remove(this.body, 4), remove(this.body, 1));
  }

  /** Draws the two chips and their closed popovers; call once. */
  mount(): void {
    send(insert(ROOT_ID, 0, this.holder), insert(ROOT_ID, 1, this.tooltip), insert(ROOT_ID, 2, this.popover), insert(ROOT_ID, 3, this.folder.popover));
    this.drawChip();
    void this.picks.load().then(() => { this.drawLists(); });
  }

  setLocale(locale: string): void {
    this.w = words(locale);
    const filter = this.w.t("filterBranches");
    // A filter not drawn is built in the new locale when it comes back.
    if (this.filterShown) send(setProp(this.filterField, "label", filter), setProp(this.filterField, "placeholder", filter), setProp(this.filterField, "keyHint", this.w.t("br.escKey")));
    this.creator.forget();
    // The lock's words and the folder's row are drawn again in the new locale.
    this.topShown = null;
    this.folder.setLocale(this.w);
    this.drawAll();
  }

  setSize(size: ViewSize): void {
    this.size = size;
    this.folder.setSize(size);
    this.drawAll();
  }

  /** Another folder is looked at: drops what the old one showed, then reads the new one. */
  async switchFolder(): Promise<void> {
    this.asked += 1;
    this.list = null;
    this.row = null;
    this.failure = null;
    this.folder.close();
    this.drawAll();
    // Left by itself (its conversation ended): the dropdowns say it was gone.
    await checkLeft();
    await this.load();
  }

  /** Whether a write is under way: its answer carries the list, so a notice meanwhile is not followed. */
  get busy(): boolean {
    return this.working !== null;
  }

  /**
   * Reads the branches of the folder looked at again, and the row of the worktree looked at; a
   * later read wins over an earlier one. A worktree found gone sends the address back to the main
   * checkout, and the chip keeps what it showed meanwhile. `branches` is sent first: the backend
   * answers one call at a time (branchRead.ts). The whole list of worktrees is the folder
   * selector's, read when its dropdown opens.
   */
  async load(): Promise<void> {
    const ask = ++this.asked;
    const slug = viewedFolder();
    const read = readBranches(this.w);
    const tree = slug === null ? Promise.resolve(null) : readWorktrees(slug);
    const { answer: got, failure } = await read;
    let answer = got;
    const row = rowOf(await tree, slug);
    if (ask !== this.asked) return;
    if (answer?.state === "worktree-gone") {
      fallBack();
      answer = null;
    }
    if (answer || !this.list) this.list = answer;
    this.failure = failure;
    this.row = row;
    if (failure !== null) tellNotRead(this.w, failure, () => this.refresh());
    this.drawAll();
  }

  private refresh(): void {
    void this.load();
  }

  private ok(): BranchesOk | null {
    return this.list?.state === "ok" ? this.list : null;
  }

  private toggle(): void {
    if (this.open) return this.close();
    this.folder.close();
    this.open = true;
    send(setProp(this.popover, "open", true));
    this.drawAll();
    void this.load();
  }

  private close(): void {
    this.open = false;
    this.creator.reset();
    this.warning = null;
    send(setProp(this.popover, "open", false));
    this.drawAll();
  }

  /** The folder selector's dropdown opens: one dropdown or menu at a time. */
  private yieldTo(): void {
    if (this.open) this.close();
    this.closeMenu();
  }

  private drawAll(): void {
    this.drawChip();
    this.drawTop();
    this.drawFilter();
    this.drawNotices();
    this.drawLists();
    const b = this.ok();
    this.creator.draw({ w: this.w, b: this.open ? b : null, off: b === null || this.off(b) });
    this.sync.draw(this.w, this.open ? b : null, this.working);
  }

  /** Branch writes but Fetch, Pull and Push are off: an operation, a write under way, or a worktree looked at (its branch is its conversation's). */
  private off(b: BranchesOk): boolean {
    return this.working !== null || b.operation !== null || viewedFolder() !== null;
  }

  /**
   * The top of the dropdown. At phone width, the folder looked at: its press opens the folder
   * selector's dropdown in this one's place. In a conversation's worktree, why the branch is
   * locked, and the way back to the main checkout. Drawn when what it says changes and kept
   * meanwhile: the dropdown opens with the focus on its first button, which a part drawn again at
   * each read would lose.
   */
  private drawTop(): void {
    const face = this.open && this.size === "compact" ? this.folder.face() : null;
    const locked = this.open && viewedFolder() !== null;
    const says = [face?.icon ?? "", face?.name ?? "", locked ? "locked" : ""].join("|");
    if (says === this.topShown) return;
    this.topShown = says;
    const nodes: ElementNode[] = [];
    if (face) nodes.push(folderRow(this.w, face, () => this.folder.toggle()));
    if (locked) nodes.push(lockedPanel(this.w, () => this.backToMain()));
    this.fill(this.topBox, nodes);
  }

  private backToMain(): void {
    this.close();
    lookAt(null);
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
    const b = this.ok();
    const plain = chipFace(this.w, this.list, this.failure ?? false);
    const face = slug !== null && b ? lockedFace(this.w, plain, this.row) : plain;
    const compact = this.size === "compact";
    const widths = chipWidths(this.size);
    const quick = quickButtons(this.w, { b, compact, worktree: slug !== null });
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
      setProp(this.chip, "maxWidth", widths.maxWidth),
      setProp(this.chip, "minWidth", widths.minWidth),
      setProp(this.chip, "icon", face.icon),
      // At phone width no folder chip stands beside it: the accent says a worktree is looked at.
      setProp(this.chip, "tone", compact && slug !== null && face.tone === "neutral" ? "primary" : face.tone),
      setProp(this.tooltip, "text", face.tooltip),
      setProp(this.popover, "label", this.w.t(slug === null ? "br.switch" : "br.locked.label")),
    );
    this.folder.update({ some: hasWorktrees(b), row: this.row, branch: b && !b.detached ? b.branch : null });
  }

  private drawNotices(): void {
    const nodes: ElementNode[] = [];
    const b = this.ok();
    if (b?.operation) nodes.push(busyPanel(this.w, b));
    // Not read (why is a toast): what is missing, with Retry. Else what the folder is, as a state.
    else if (this.failure !== null) nodes.push(notReadPanel(this.w, () => this.refresh()));
    else if (this.list?.state === "not-repository") {
      // The backend's message says the folder is no repository too: one short line, with the way out.
      nodes.push(el("ui-text", { emphasis: "low" }, [this.w.t("br.noRepoHere")]), el("ui-button", { size: "small" }, [this.w.t("refresh")], { press: () => this.refresh() }));
    } else if (this.list && this.list.state !== "ok") {
      const state = this.w.maybe(`state.${this.list.state}`, this.list.state);
      nodes.push(el("ui-text", { emphasis: "low" }, [`${state}: ${this.list.message}`]));
    }
    if (this.warning) nodes.push(el("ui-text", { size: "small", tone: "warning" }, [this.warning]));
    const gone = goneFolder();
    if (viewedFolder() === null && gone !== null) nodes.push(el("ui-text", { size: "small", tone: "warning" }, [this.w.t("wt.wentBack", { slug: gone })]));
    this.fill(this.notices, nodes);
  }

  /** The lists, drawn while the dropdown is open: the top list and the sections, or the filter's matches. */
  private drawLists(): void {
    this.drawer.draw(this.lists());
  }

  private lists(): Lists | null {
    const b = this.ok();
    if (!b || !this.open) return null;
    const { favorites, history } = this.picks;
    return lists({ w: this.w, b, favorites, history, off: this.off(b), locked: viewedFolder() !== null, now: Date.now(), filter: this.filter });
  }

  /** Enter in the filter: the one branch it leaves that can be chosen is chosen. Among several, nothing is highlighted to take: Tab reaches the list. */
  private pickOnly(): void {
    const shown = this.filter.trim() === "" ? null : this.lists();
    const can = shown?.kind === "flat" ? shown.options.filter((o) => o.disabled !== true) : [];
    if (can.length === 1 && can[0]) this.choose(can[0].value);
  }

  /** A row chosen: a local branch is switched to, a remote one checked out as a new local one. */
  private choose(value: string): void {
    const picked = parseValue(value);
    // In a worktree the rows are drawn disabled and send nothing; one that came all the same is put back.
    if (!picked || viewedFolder() !== null) return this.drawLists();
    void (picked.kind === "local" ? this.switchTo(picked.name) : this.track(picked.name));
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

  private async create(name: string): Promise<void> {
    if (this.working) return;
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
      this.creator.reset();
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

  /** The chips' right-click menu (one at a time), at `at` in the view. */
  private openMenu(at: { x: number; y: number }): void {
    if (this.open) this.close();
    this.folder.close();
    this.closeMenu();
    this.menuShown = true;
    const b = this.ok();
    const review = chipReview(b, this.row, viewedFolder() !== null);
    send(insert(ROOT_ID, MENU_AT, chipMenu(this.w, at, { b, idle: this.working === null, canCreate: b !== null && !this.off(b), review }, {
      review: () => { if (review.href !== null) navigate(review.href); },
      close: () => this.closeMenu(),
      fetch: () => void this.fetch(),
      pull: (mode) => void this.pull(mode),
      push: (publish) => void this.push(publish),
      create: () => this.openCreate(),
      refresh: () => this.refresh(),
    })));
  }

  private closeMenu(): void {
    if (!this.menuShown) return;
    this.menuShown = false;
    send(remove(ROOT_ID, MENU_AT));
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
    this.creator.start();
  }
}
