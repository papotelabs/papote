// The branch switcher's drawing (wiki: Git plugin › The tab and the panes, decision 11; mockup
// papote/dev#dev-branch): the chip in the top bar and its dropdown, a `ui-popover` the shell
// portals above the bar. The filter and the new branch's name are fields the shell owns, so they
// are made once and kept; the parts around them are drawn again when what they show changes.
// With worktrees (wiki: Git plugin › Worktrees › The worktree selector; mockups git-worktrees 2
// and 3), a Worktrees section above the branches picks the folder looked at (`navigate` with
// `worktree`); while a worktree is looked at the chip is accent with its branch and conversation,
// the dropdown starts with Back to the main checkout, and Switch, Create and Track are off.

import { ROOT_ID, call, el, insert, refill, remove, send, setProp, setText, text, toast, type ElementNode, type ViewSize, type WireText } from "@papote/plugin/view";
import { asBranches, asFetched, asPulled, asSwitched, type Branches, type BranchesOk, type Fetched, type Pulled, type Refusal } from "../shared/branches.ts";
import { asPushed, type Pushed } from "../shared/types.ts";
import { BRANCH_ICON, CHIP_REM, CHIP_REM_COMPACT, LOCAL_GROUP, REMOTE_GROUP, chipFace, fetchNote, fetchRemote, fetchedWords, localOption, localValue, matches, operationTitle, parseValue, refusalBox, remoteOption, type Action } from "./branchModel.ts";
import { words, type Words } from "./strings.ts";
import { asWorktrees, type WorktreesOk } from "../shared/worktrees.ts";
import { fallBack, goneFolder, lookAt, viewedFolder, withFolder } from "./folder.ts";
import { MAIN_VALUE, WORKTREE_GROUP, parseWorktreeValue, rowOf, worktreeFace, worktreeOptions, worktreeTrailing, worktreeValue } from "./worktreeModel.ts";

/** The worktrees, or null when the backend cannot list them (an older one, a refusal): the section is left out. */
async function readWorktrees(): Promise<WorktreesOk | null> {
  try {
    const list = asWorktrees(await call("worktrees"));
    return list?.state === "ok" ? list : null;
  } catch {
    return null;
  }
}

/** Where "Open them in Git › Changes" goes: the Git tab with its Changes pane. */
export const CHANGES_ROUTE = "papote:git?pane=git:changes";

type Box = ElementNode<"ui-stack">;

const small = (s: string, low = true): ElementNode => el("ui-text", low ? { size: "small", emphasis: "low" } : { size: "small" }, [s]);

/** The dropdown's width in rem, the mockup's; the window's width at phone size. */
const POPOVER_REM = 23;

/** How Pull joins the upstream's commits: the person picks it in the chip's menu. */
export const PULL_MODES = ["ff-only", "merge", "rebase"] as const;
export type PullMode = (typeof PULL_MODES)[number];

/** A push's answer with the branch list the backend adds to it, as `write` takes it. */
function asPushedList(v: unknown): (Pushed & { list: Branches | null }) | Refusal | null {
  const pushed = asPushed(v);
  if (pushed === null || !pushed.ok) return pushed as Refusal | null;
  return { ...pushed, list: asBranches((v as { list?: unknown }).list) };
}

/** What a pull that worked says in its toast. */
export function pulledWords(w: Words, p: Pulled): string {
  if (p.pulled === 0) return w.t("br.pulledNothing", { branch: p.branch, upstream: p.upstream });
  return w.plural("br.pulled", p.pulled, { upstream: p.upstream, how: w.t(`br.how.${p.made ?? "fast-forward"}`) });
}

/** What a push that worked says in its toast. */
export function pushedWords(w: Words, p: Pushed): string {
  if (p.upToDate) return w.t("br.pushedNothing", { branch: p.branch, remote: p.remote });
  return w.t(p.upstreamSet ? "br.published" : "br.pushed", { branch: p.branch, remote: p.remote });
}

export class BranchSwitcher {
  private w: Words;
  /** The top bar's size class: at `compact` (a phone) the counts are hidden and the chip narrower. */
  private size: ViewSize;
  private list: Branches | null = null;
  private failed = false;
  private asked = 0;
  /** A write under way: the lists and actions are off, Fetch says it is fetching. */
  private working: "write" | "fetch" | null = null;
  private open = false;
  private filter = "";
  private creating = false;
  private newName = "";
  private refusal: { action: Action; refusal: Refusal } | null = null;
  private fetched: string | null = null;
  private warning: string | null = null;
  private readonly sizes = new Map<string, number>();

  private readonly chip: ElementNode<"ui-chip">;
  /** Holds the chip: a `ui-chip` sends no `contextmenu`, the row around it does. */
  private readonly holder: ElementNode<"ui-row">;
  /** The right-click menu is drawn, as the root's fourth node. */
  private menuShown = false;
  private readonly tooltip: ElementNode<"ui-tooltip">;
  private readonly popover: ElementNode<"ui-popover">;
  private readonly filterField: ElementNode<"ui-text-field">;
  private readonly notices: Box = el("ui-stack", { gap: 2 });
  private readonly lists: Box = el("ui-stack", { gap: 1 });
  /** Back to the main checkout, first in the dropdown while a worktree is looked at. */
  private readonly back: Box = el("ui-stack", { gap: 1 });
  /** The Worktrees section, above the branches, when the repository has a worktree. */
  private readonly trees: Box = el("ui-stack", { gap: 2 });
  /** The worktrees, read while the dropdown is open or a worktree is looked at. */
  private worktrees: WorktreesOk | null = null;
  private readonly createBox: Box = el("ui-stack", { gap: 2 });
  private readonly fetchBox: Box = el("ui-stack", { gap: 1 });
  private nameField: ElementNode<"ui-text-field"> | null = null;
  private createFrom: WireText | null = null;

  constructor(locale: string, size: ViewSize) {
    this.w = words(locale);
    this.size = size;
    this.chip = el("ui-chip", { caret: true, size: "small", icon: BRANCH_ICON, label: "", mono: true }, [], { press: () => this.toggle() });
    this.holder = el("ui-row", { align: "center" }, [this.chip], { contextmenu: ({ x, y }) => this.openMenu({ x, y }) });
    this.tooltip = el("ui-tooltip", { for: this.chip.id, text: "" });
    // Escape with text in it sends an empty `input`: the filter resets the same way.
    this.filterField = el("ui-text-field", { label: this.w.t("filterBranches"), labelHidden: true, placeholder: this.w.t("filterBranches"), search: true, keyHint: this.w.t("br.escKey") }, [], {
      input: ({ value }) => {
        this.filter = value;
        this.drawLists();
      },
    });
    this.popover = el("ui-popover", { open: false, anchor: this.chip.id, placement: "bottom-start", label: this.w.t("br.switch"), width: POPOVER_REM, compactWidth: "fill" }, [
      el("ui-stack", { gap: 2 }, [this.back, this.filterField, this.notices, this.trees, this.lists, el("ui-divider"), this.createBox, this.fetchBox]),
    ], { close: () => this.close() });
  }

  /** Draws the chip and its closed popover; call once. */
  mount(): void {
    send(insert(ROOT_ID, 0, this.holder), insert(ROOT_ID, 1, this.tooltip), insert(ROOT_ID, 2, this.popover));
    this.drawChip();
  }

  setLocale(locale: string): void {
    this.w = words(locale);
    send(
      setProp(this.filterField, "label", this.w.t("filterBranches")),
      setProp(this.filterField, "placeholder", this.w.t("filterBranches")),
      setProp(this.filterField, "keyHint", this.w.t("br.escKey")),
      setProp(this.popover, "label", this.w.t("br.switch")),
    );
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
    this.failed = false;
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
   */
  async load(): Promise<void> {
    const ask = ++this.asked;
    const trees = this.open || viewedFolder() !== null ? readWorktrees() : Promise.resolve(null);
    let answer: Branches | null = null;
    let failed = false;
    try {
      answer = asBranches(await call("branches", withFolder({})));
      failed = answer === null;
    } catch (e) {
      failed = true;
      console.error("git: branches", e);
    }
    const worktrees = await trees;
    if (ask !== this.asked) return;
    if (answer?.state === "worktree-gone") {
      fallBack();
      answer = null;
    }
    if (answer || !this.list) this.list = answer;
    this.failed = failed;
    this.worktrees = worktrees;
    this.drawAll();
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
    this.creating = false;
    this.refusal = null;
    this.fetched = null;
    this.warning = null;
    send(setProp(this.popover, "open", false));
    this.drawAll();
  }

  private drawAll(): void {
    this.drawChip();
    this.drawBack();
    this.drawNotices();
    this.drawTrees();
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

  private drawTrees(): void {
    const list = this.worktrees;
    const slug = viewedFolder();
    if (!this.open || list === null || (list.total === 0 && slug === null)) return this.fill(this.trees, []);
    this.fill(this.trees, [
      el("ui-listbox", {
        label: this.w.t("wt.listLabel"),
        value: slug === null ? MAIN_VALUE : worktreeValue(slug),
        check: "start",
        groups: [{ key: WORKTREE_GROUP, label: this.w.t("wt.section"), trailing: worktreeTrailing(this.w, list) }],
        options: worktreeOptions(this.w, list, this.filter),
      }, [], { change: ({ value }) => this.lookAt(value) }),
      el("ui-divider"),
    ]);
  }

  /** A row of the Worktrees section chosen: the shell looks at that folder, and every view is told. */
  private lookAt(value: string): void {
    const slug = parseWorktreeValue(value);
    if (slug === undefined) return this.drawTrees();
    this.close();
    if (slug !== viewedFolder()) lookAt(slug);
  }

  private fill(box: ElementNode, nodes: ElementNode[]): void {
    send(...refill(box, this.sizes.get(box.id) ?? 0, nodes));
    this.sizes.set(box.id, nodes.length);
  }

  private drawChip(): void {
    const slug = viewedFolder();
    const plain = chipFace(this.w, this.list, this.failed);
    const face = slug !== null && this.ok() ? worktreeFace(this.w, plain, slug, rowOf(this.worktrees, slug)) : plain;
    const compact = this.size === "compact";
    // The name is the label, the one part the shell cuts; the children keep the chip's colour.
    const children: ElementNode[] = [];
    // At phone width the chip has the room the bar leaves: an operation shows as its warning icon
    // and the branch, the step in the tooltip, rather than a name cut to one letter.
    if (face.op && !compact) children.push(el("ui-text", { size: "small", emphasis: "high" }, [face.op]));
    else if (face.counts && !compact) children.push(el("ui-text", { size: "small" }, [face.counts]));
    this.fill(this.chip, children);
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
    if (b?.operation) nodes.push(this.busyPanel(b));
    else if (this.list && this.list.state !== "ok") {
      const state = this.w.maybe(`state.${this.list.state}`, this.list.state);
      nodes.push(el("ui-text", { tone: "danger" }, [`${state}: ${this.list.message}`]));
    }
    else if (this.failed) nodes.push(el("ui-text", { tone: "danger" }, [this.w.t("answerUnreadable")]));
    if (this.refusal) nodes.push(this.refusalPanel(this.refusal.action, this.refusal.refusal));
    if (this.fetched) nodes.push(el("ui-text", { size: "small", tone: "success" }, [this.fetched]));
    if (this.warning) nodes.push(el("ui-text", { size: "small", tone: "warning" }, [this.warning]));
    const gone = goneFolder();
    if (viewedFolder() === null && gone !== null) nodes.push(el("ui-text", { size: "small", tone: "warning" }, [this.w.t("wt.wentBack", { slug: gone })]));
    if (this.open && viewedFolder() !== null) nodes.push(small(this.w.t("wt.branchesOff")));
    this.fill(this.notices, nodes);
  }

  private busyPanel(b: BranchesOk): ElementNode {
    const op = b.operation;
    const kind = op?.kind ?? "";
    const title = operationTitle(this.w, b);
    const parts: ElementNode[] = [];
    if (op?.step != null && op.total != null) parts.push(small(this.w.t("br.busy.steps", { step: op.step, total: op.total }), false));
    parts.push(small(this.w.t("br.busy.text", { operation: kind }), false), el("ui-row", {}, [this.changesButton("br.busy.open")]));
    return el("ui-callout", { tone: "warning", title }, [el("ui-stack", { gap: 1 }, parts)]);
  }

  /**
   * A link, as the mockup's: the shell follows it and closes the dropdown on the way (`close`
   * with `reason: "navigate"`). In a small text, so it takes the small size beside it.
   */
  private changesButton(key: "br.busy.open" | "br.openChanges"): ElementNode {
    return el("ui-text", { size: "small" }, [el("ui-link", { href: CHANGES_ROUTE, tone: "primary" }, [this.w.t(key)])]);
  }

  private refusalPanel(action: Action, refusal: Refusal): ElementNode {
    const box = refusalBox(this.w, action, refusal);
    const parts: ElementNode[] = [small(box.text, false)];
    for (const file of box.files) parts.push(el("ui-code", {}, [file]));
    if (box.more > 0) parts.push(small(this.w.t("br.moreFiles", { count: box.more })));
    if (box.end) parts.push(small(box.end, false));
    if (box.detail) parts.push(small(box.detail));
    if (box.changes) parts.push(this.changesButton("br.openChanges"));
    return el("ui-callout", { tone: "danger", title: box.title, dismissible: true, dismissLabel: this.w.t("br.dismiss") }, [el("ui-stack", { gap: 1 }, parts)], {
      dismiss: () => {
        this.refusal = null;
        this.drawNotices();
      },
    });
  }

  private drawLists(): void {
    const b = this.ok();
    if (!b || !this.open) return this.fill(this.lists, []);
    const off = this.off(b);
    const now = Date.now();
    const locals = b.local.filter((l) => matches(this.filter, l.name));
    const remotes = b.remote.filter((r) => matches(this.filter, r.ref));
    const filtering = this.filter.trim() !== "";
    const nodes: ElementNode[] = [];
    if (locals.length + remotes.length === 0) {
      nodes.push(small(filtering ? this.w.t("br.noMatch", { filter: this.filter }) : this.w.t("br.none")));
    } else {
      const count = locals.length < b.localTotal ? this.w.t("br.shown", { shown: locals.length, total: b.localTotal }) : this.w.t("br.count", { count: b.localTotal });
      // A group without a row draws no heading: Local is said empty in words, under the filter.
      if (locals.length === 0) nodes.push(small(filtering ? this.w.t("br.noMatch", { filter: this.filter }) : this.w.t("br.none")));
      nodes.push(el("ui-listbox", {
        label: this.w.t("br.listLabel"),
        value: b.branch !== null && !b.detached ? localValue(b.branch) : "",
        mono: true,
        check: "start",
        groups: [
          { key: LOCAL_GROUP, label: this.w.t("br.local"), trailing: count },
          { key: REMOTE_GROUP, label: this.w.t("br.remote"), trailing: this.w.t("br.remoteNote") },
        ],
        options: [...locals.map((l) => localOption(this.w, l, off)), ...remotes.map((r) => remoteOption(this.w, r, off, now))],
      }, [], { change: ({ value }) => this.choose(value) }));
    }
    this.fill(this.lists, nodes);
  }

  /** A row chosen: a local branch is switched to, a remote one checked out as a new local one. */
  private choose(value: string): void {
    const picked = parseValue(value);
    if (!picked) return this.drawLists();
    void (picked.kind === "local" ? this.switchTo(picked.name) : this.track(picked.name));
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
    if (!b || !this.open) return this.fill(this.fetchBox, []);
    const remote = fetchRemote(b);
    const fetching = this.working === "fetch";
    const note = fetching ? this.w.t("br.fetching", { remote: remote?.name ?? "" }) : fetchNote(this.w, b, Date.now());
    // Fetch stays on while an operation is in progress: it moves no branch of this folder.
    this.fill(this.fetchBox, [
      el("ui-row", { gap: 2, align: "center", justify: "between" }, [
        el("ui-button", { emphasis: "low", icon: "refresh-cw", disabled: this.working !== null || remote === null }, [this.w.t("fetch")], { press: () => void this.fetch() }),
        small(note),
      ]),
    ]);
  }

  private startCreate(): void {
    this.creating = true;
    this.newName = "";
    this.nameField = null;
    this.drawCreate();
  }

  /** Runs a write; its answer replaces the list, a refusal shows in the box. */
  private async write<T extends { ok: true; list: Branches | null }>(
    kind: "write" | "fetch",
    action: Action,
    handler: string,
    args: Record<string, unknown>,
    check: (v: unknown) => T | Refusal | null,
  ): Promise<T | null> {
    this.working = kind;
    this.refusal = null;
    this.fetched = null;
    this.warning = null;
    this.drawAll();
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
    } else {
      this.refusal = { action, refusal: answer };
    }
    this.drawAll();
    return answer.ok ? answer : null;
  }

  private async switchTo(branch: string): Promise<void> {
    const b = this.ok();
    if (!b || this.working) return;
    if (branch === b.branch) return this.close();
    const done = await this.write("write", { kind: "switch", target: branch }, "branch.switch", { branch }, asSwitched);
    this.finish(done);
  }

  private async track(ref: string): Promise<void> {
    if (this.working) return;
    const done = await this.write("write", { kind: "track", target: ref }, "branch.track", { ref }, asSwitched);
    this.finish(done);
  }

  private async create(): Promise<void> {
    const name = this.newName.trim();
    if (this.working || name === "") return;
    const done = await this.write("write", { kind: "create", target: name }, "branch.create", { name }, asSwitched);
    this.finish(done);
  }

  /** A switch that worked closes the dropdown, unless git warned of something. */
  private finish(done: { branch: string; warning?: string } | null): void {
    if (!done) {
      // The listbox showed the choice at once: put the current branch back.
      this.drawLists();
      return;
    }
    if (done.warning) {
      this.warning = this.w.t("br.warning", { branch: done.branch, warning: done.warning });
      this.creating = false;
      this.drawAll();
      return;
    }
    this.close();
  }

  /** `fromMenu`: the dropdown is closed, so what came of it is a toast, or the dropdown opens on its refusal. */
  private async fetch(fromMenu = false): Promise<void> {
    const b = this.ok();
    const remote = b ? fetchRemote(b) : null;
    if (this.working || !remote) return;
    const done: Fetched | null = await this.write("fetch", { kind: "fetch", target: remote.name }, "fetch", {}, asFetched);
    if (fromMenu) return this.report(done ? fetchedWords(this.w, done) : null);
    if (done) {
      this.fetched = fetchedWords(this.w, done);
      this.drawNotices();
    }
  }

  /** The chip's right-click menu (one at a time), at `at` in the view. */
  private openMenu(at: { x: number; y: number }): void {
    if (this.open) this.close();
    this.closeMenu();
    this.menuShown = true;
    send(insert(ROOT_ID, 3, this.menu(at)));
  }

  private closeMenu(): void {
    if (!this.menuShown) return;
    this.menuShown = false;
    send(remove(ROOT_ID, 3));
  }

  /**
   * Fetch, Pull (the person picks how: fast-forward only, merge or rebase), Push (Publish for a
   * branch with no upstream), New branch… and Refresh. An entry that cannot run now is greyed:
   * a write under way, an operation in progress, a detached HEAD, no upstream to pull from.
   */
  private menu(at: { x: number; y: number }): ElementNode {
    const b = this.ok();
    const idle = this.working === null;
    const onBranch = b !== null && b.operation === null && !b.detached && !b.unborn && b.branch !== null;
    const remote = b ? fetchRemote(b) : null;
    const item = (label: string, icon: string, act: (() => void) | null, children: ElementNode[] = []): ElementNode =>
      el("ui-menu-item", { label, icon, disabled: act === null && children.length === 0 }, children, {
        select: () => {
          this.closeMenu();
          act?.();
        },
      });
    const canPull = idle && onBranch && b.upstream !== null;
    const pulls = PULL_MODES.map((mode) => item(this.w.t(`br.pull.${mode}`), mode === "rebase" ? "git-branch" : "arrow-down", () => void this.pull(mode)));
    const pull = canPull
      ? item(b.behind ? this.w.t("br.pullBehind", { count: b.behind }) : this.w.t("br.pull"), "arrow-down", null, pulls)
      : item(this.w.t("br.pull"), "arrow-down", null);
    const publish = b?.upstream === null;
    const pushLabel = publish ? this.w.t("br.publish") : b?.ahead ? this.w.t("br.pushAhead", { count: b.ahead }) : this.w.t("br.push");
    const canPush = idle && onBranch && (b.upstream !== null || remote !== null);
    return el("ui-menu", { open: true, at, label: this.w.t("br.menu") }, [
      item(this.w.t("fetch"), "refresh-cw", idle && remote !== null ? () => void this.fetch(true) : null),
      pull,
      item(pushLabel, "arrow-up", canPush ? () => void this.push(publish) : null),
      el("ui-divider", {}),
      item(this.w.t("br.newBranch"), "plus", b !== null && !this.off(b) ? () => this.openCreate() : null),
      item(this.w.t("refresh"), "rotate-cw", () => void this.load()),
    ], { close: () => this.closeMenu() });
  }

  private async pull(mode: PullMode): Promise<void> {
    const b = this.ok();
    if (!b || this.working) return;
    const done = await this.write("write", { kind: "pull", target: b.branch ?? "HEAD" }, "pull", { mode }, asPulled);
    this.report(done ? pulledWords(this.w, done) : null);
  }

  private async push(publish: boolean): Promise<void> {
    const b = this.ok();
    if (!b || this.working) return;
    const done = await this.write("write", { kind: "push", target: b.branch ?? "HEAD" }, "push", publish ? { setUpstream: true } : {}, asPushedList);
    this.report(done ? pushedWords(this.w, done) : null);
  }

  /** What a menu action came to: a toast when it worked; else the dropdown opens on its refusal. */
  private report(done: string | null): void {
    if (done !== null) {
      toast(done);
      return;
    }
    if (this.open) return;
    this.open = true;
    send(setProp(this.popover, "open", true));
    this.drawAll();
  }

  /** New branch… of the menu: the dropdown, open on its name field. */
  private openCreate(): void {
    if (!this.open) this.toggle();
    this.startCreate();
  }
}

