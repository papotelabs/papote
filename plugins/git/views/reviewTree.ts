// The Review pane's list of files, once a review is open (reviewRail.ts): the filter field and the
// options menu, the chips All / Unviewed / Edited, the virtual `ui-tree` of the changed files, and
// the line of keys under it. A row says what a file's state is by how it looks, with no checkbox: a
// viewed file has a green dot named Viewed (its text keeps its contrast), an edited one (changed
// since it was viewed) has an amber badge, a deleted one is red. The status letter is the row's
// decoration, whose tooltip names the status, the full path and a renamed file's old path (the row
// menu's heading and an announcement on a keyboard move say it too: `rowTip`), so the name keeps
// the room; the +/− counts are left out in a compact pane (the line under the tab's
// header shows the open file's). The pane owns the state (reviewRail.ts); this draws it and
// reports the gestures through `ListHooks`. The row's right-click menu and the options menu are
// the view's own `ui-menu`s, drawn in regions so that opening one never draws the tree again.

import { Region, announce, el, insert, refill, remove, send, setProp, fileIconOf, virtualRows, type ElementNode, type MutationRecord, type SelectPayload, type Tone, type VirtualRows } from "@papote/plugin/view";
import type { ReviewRow } from "../shared/review.ts";
import { keepName } from "./kept.ts";
import { letterMeaning } from "./parts.ts";
import { foldedBadge } from "./reviewFolded.ts";
import { REVIEW_KEYS, keyAction, type KeyAction } from "./reviewKeys.ts";
import { CHIPS, LIST_MODES, SORTS, VIEWED_PLACES, filterFiles, isEdited, isViewed, listRows, moveRow, type ListFilter, type ListRow, type ReviewOptions } from "./reviewTreeModel.ts";
import type { Words } from "./strings.ts";

/** What the list asks of the screen. */
export interface ListHooks {
  words(): Words;
  locale(): string;
  files(): readonly ReviewRow[];
  /** The path of the file the diff shows; null when none. */
  current(): string | null;
  options(): ReviewOptions;
  collapsed(): Set<string>;
  filter(): ListFilter;
  /** The pane is narrow (`compact`): the rows leave out their +/− counts. */
  compact(): boolean;
  /** A change of the filter or of an option: the screen keeps it, then draws the list again. */
  setFilter(filter: ListFilter): void;
  setOptions(patch: Partial<ReviewOptions>): void;
  foldAll(open: boolean): void;
  toggleFolder(key: string, open: boolean): void;
  open(path: string): void;
  mark(path: string, viewed: boolean): void;
  editor(path: string): void;
}

/** The tone of a status letter's badge: A green, D red, R blue, M and the rest neutral. */
export function reviewTone(letter: string): Tone {
  switch (letter.charAt(0)) {
    case "A":
      return "success";
    case "D":
      return "danger";
    case "R":
    case "C":
      return "primary";
    default:
      return "neutral";
  }
}

/**
 * What a row's letter means, its full path and a renamed file's old path ("Modified: src/a.ts",
 * "Renamed: src/b.ts, was src/a.ts"). The letter's tooltip says it to a mouse; a list row has no
 * description a screen reader reads, so the row menu's heading says it too, and a row reached by
 * the keyboard announces it.
 */
export function rowTip(w: Words, f: ReviewRow): string {
  // A review's letter is a diff's (`R100`: renamed, 100% alike): its first character says the status.
  const status = letterMeaning(w, f.letter.charAt(0));
  return f.from === undefined ? w.t("rv.row.tip", { status, path: f.path }) : w.t("rv.row.tipRenamed", { status, path: f.path, from: f.from });
}

export class ReviewList {
  private readonly hooks: ListHooks;
  private rows: ListRow[] = [];
  private tree: ElementNode<"ui-tree"> | null = null;
  private field: ElementNode<"ui-text-field"> | null = null;
  private virtual: VirtualRows | null = null;
  private chipsBox: ElementNode<"ui-stack"> | null = null;
  private foot: ElementNode<"ui-stack"> | null = null;
  private footCount = 0;
  private menus = new Region();
  private cursor: string | null = null;
  private menuCount = 0;
  private scrolls = 0;

  constructor(hooks: ListHooks) {
    this.hooks = hooks;
  }

  /** The page is drawn again: the nodes of the one drawn before are gone. */
  forget(): void {
    this.tree = null;
    this.field = null;
    this.virtual = null;
    this.chipsBox = null;
    this.foot = null;
  }

  /** The rows as last drawn. */
  get shownRows(): readonly ListRow[] {
    return this.rows;
  }

  /** The column: the filter row, the chips, the tree and the line of keys; only the chips, the tree's rows and the line change when the list is drawn again. */
  draw(): ElementNode<"ui-stack"> {
    const w = this.hooks.words();
    this.menus = new Region();
    this.field = el("ui-text-field", { label: w.t("rv.filter"), labelHidden: true, placeholder: w.t("rv.filter.placeholder"), value: this.hooks.filter().text, search: true }, [], {
      input: ({ value }) => this.hooks.setFilter({ ...this.hooks.filter(), text: value }),
    });
    const options: ElementNode<"ui-icon-button"> = el("ui-icon-button", { icon: "settings", label: w.t("rv.options"), size: "small" }, [], { press: () => this.openOptions(options) });
    const top = el("ui-row", { gap: 1, align: "center" }, [this.field, options, this.menus.node]);
    const shown = this.take();
    this.chipsBox = el("ui-stack", { gap: 0 }, [this.chips()]);
    const tree = this.treeNode();
    const foot = this.footNodes(shown.length === 0);
    this.footCount = foot.length;
    this.foot = el("ui-stack", { gap: 1 }, foot);
    return el("ui-stack", { gap: 2 }, [top, this.chipsBox, tree, this.foot]);
  }

  /** Draws the chips, the rows and the line under them again; the filter field and the tree node stay, so the tree keeps its focus. */
  redraw(): void {
    const { tree, virtual, chipsBox, foot } = this;
    if (tree === null || virtual === null || chipsBox === null || foot === null) return;
    const shown = this.take();
    const key = this.currentKey();
    const index = key === null ? -1 : this.rows.findIndex((r) => r.key === key);
    const lines = this.footNodes(shown.length === 0);
    const records: MutationRecord[] = [
      ...refill(chipsBox, 1, [this.chips()]),
      ...refill(foot, this.footCount, lines),
      setProp(tree, "count", this.rows.length),
      setProp(tree, "selected", key === null ? [] : [key]),
      ...virtual.refresh(),
    ];
    if (index >= 0) records.push(setProp(tree, "scrollTo", { index, align: "nearest" as const, seq: ++this.scrolls }));
    this.footCount = lines.length;
    send(...records);
  }

  /** Focuses the filter field, when the shell lets a view do so. */
  focusFilter(): void {
    if (this.field === null) return;
    send(setProp(this.field, "autoFocus", false));
    send(setProp(this.field, "autoFocus", true));
  }

  /** Moves the selection to the file `path` (null: none) with no redraw, and brings its row into view. */
  select(path: string | null): void {
    const key = path === null ? null : this.rows.find((r) => r.file?.path === path)?.key ?? null;
    this.cursor = key;
    if (this.tree === null) return;
    this.point(key);
  }

  private point(key: string | null): void {
    if (this.tree === null) return;
    const index = key === null ? -1 : this.rows.findIndex((r) => r.key === key);
    const records: MutationRecord[] = [setProp(this.tree, "selected", key === null ? [] : [key])];
    if (key !== null && index >= 0) records.push(setProp(this.tree, "focusKey", key), setProp(this.tree, "scrollTo", { index, align: "nearest" as const, seq: ++this.scrolls }));
    send(...records);
  }

  /** The files the filter shows, and their rows as they are now. */
  private take(): readonly ReviewRow[] {
    const shown = filterFiles(this.hooks.files(), this.hooks.filter(), this.hooks.options());
    this.rows = listRows(shown, this.hooks.options(), this.hooks.collapsed(), this.hooks.locale());
    return shown;
  }

  /** The key of the row of the file the diff shows; null when it has none. */
  private currentKey(): string | null {
    const current = this.hooks.current();
    const key = current === null ? null : this.rows.find((r) => r.file?.path === current)?.key ?? null;
    this.cursor = key;
    return key;
  }

  private chips(): ElementNode<"ui-row"> {
    const w = this.hooks.words();
    const filter = this.hooks.filter();
    return el(
      "ui-row",
      { gap: 1, align: "center", wrap: true },
      CHIPS.map((c) => el("ui-chip", { label: w.t(`rv.chip.${c}`), selected: filter.chip === c, size: "small" }, [], { press: () => this.hooks.setFilter({ ...this.hooks.filter(), chip: c }) })),
    );
  }

  /** What stands under the tree: that no file matches, when so, and the line of keys. */
  private footNodes(none: boolean): ElementNode<"ui-text">[] {
    const w = this.hooks.words();
    const hint = el("ui-text", { size: "small", emphasis: "low" }, [w.t("rv.hint")]);
    return none ? [el("ui-text", { emphasis: "low", size: "small" }, [w.t("rv.noMatch")]), hint] : [hint];
  }

  private treeNode(): ElementNode<"ui-tree"> {
    const w = this.hooks.words();
    const rows = this.rows;
    const currentKey = this.currentKey();
    const virtual = virtualRows({ insert, remove }, () => this.rows.length, (i) => this.rowNode(this.rows[i], i), { margin: 20 });
    const index = currentKey === null ? -1 : rows.findIndex((r) => r.key === currentKey);
    const node = el(
      "ui-tree",
      {
        keep: keepName("review-list"),
        count: rows.length,
        label: w.t("rv.tree.label"),
        density: "compact",
        selected: currentKey === null ? [] : [currentKey],
        keys: REVIEW_KEYS,
        ...(currentKey === null ? {} : { focusKey: currentKey }),
        ...(index < 0 ? {} : { scrollTo: { index, align: "nearest" as const, seq: ++this.scrolls } }),
      },
      [],
      {
        range: ({ from, to }) => send(...virtual.range(from, to)),
        toggle: ({ key, expanded }) => this.hooks.toggleFolder(key, expanded),
        select: (p) => this.selected(p),
        activate: ({ key }) => this.activate(key),
        key: (p) => this.key(keyAction(p.name, p.mods), p.key),
        contextmenu: ({ key, x, y }) => this.openRowMenu(key, { x, y }),
      },
    );
    virtual.attach(node);
    this.virtual = virtual;
    this.tree = node;
    return node;
  }

  private rowNode(row: ListRow | undefined, index: number): ElementNode<"ui-list-item"> | null {
    if (!row) return null;
    const w = this.hooks.words();
    const f = row.file;
    if (f === undefined) {
      const open = row.expanded === true;
      const count = el("ui-text", { size: "small", emphasis: "low" }, [w.t("rv.folderCount", { viewed: row.viewed ?? 0, total: row.total ?? 0 })]);
      return el("ui-list-item", { index, key: row.key, depth: row.depth, label: row.label, icon: open ? "folder-open" : "folder", expandable: true, expanded: open }, [count]);
    }
    const children: ElementNode[] = [];
    if (f.folded !== undefined) children.push(foldedBadge(w));
    if (isEdited(f)) children.push(el("ui-badge", { tone: "warning" }, [w.t("rv.edited")]));
    // Named, so a screen reader says it; the row's text is not faded, so it keeps its contrast.
    if (isViewed(f)) children.push(el("ui-status-dot", { label: w.t("rv.viewedHint"), tone: "success" }));
    if (!this.hooks.compact()) children.push(...this.counts(f));
    const decoration = { letter: f.letter.charAt(0), tone: reviewTone(f.letter), title: rowTip(w, f) };
    const deleted = f.letter.startsWith("D");
    return el("ui-list-item", { index, key: row.key, depth: row.depth, label: row.label, icon: fileIconOf(f.path), decoration, ...(deleted ? { tone: "danger" as const } : {}) }, children);
  }

  /** The file's +/−, each only when it is not 0. */
  private counts(f: ReviewRow): ElementNode[] {
    const w = this.hooks.words();
    const out: ElementNode[] = [];
    if (f.added) out.push(el("ui-text", { size: "small", tone: "success" }, [w.t("rv.plus", { count: f.added })]));
    if (f.removed) out.push(el("ui-text", { size: "small", tone: "danger" }, [w.t("rv.minus", { count: f.removed })]));
    return out;
  }

  // Gestures -----------------------------------------------------------------------------------

  private selected(p: SelectPayload): void {
    this.cursor = p.key;
    if (p.via === "click") this.activate(p.key);
    else if (p.via === "key") this.say(p.key);
  }

  /** A file's row reached by the keyboard: its status and old path are announced, since the row's name holds only its letter. */
  private say(key: string | null): void {
    const f = this.rows.find((r) => r.key === key)?.file;
    if (f !== undefined) announce(rowTip(this.hooks.words(), f));
  }

  private activate(key: string): void {
    const row = this.rows.find((r) => r.key === key);
    if (row === undefined) return;
    if (row.file !== undefined) this.hooks.open(row.file.path);
    else this.hooks.toggleFolder(row.key, !row.expanded);
  }

  private key(action: KeyAction | null, focused: string | undefined): void {
    if (action === null) return;
    const key = moveRow(this.rows, focused ?? this.cursor, action === "down" ? 1 : -1);
    this.cursor = key;
    this.point(key);
    this.say(key);
  }

  // Menus --------------------------------------------------------------------------------------

  private openRowMenu(key: string | undefined, at: { x: number; y: number }): void {
    const row = this.rows.find((r) => r.key === key);
    const f = row?.file;
    if (f === undefined) return;
    const w = this.hooks.words();
    const viewed = isViewed(f);
    const shut = (): void => send(...this.menus.fill(null));
    const item = (label: string, icon: string, act: () => void, extra: { copyText?: string; disabled?: boolean } = {}): ElementNode =>
      el("ui-menu-item", { label, icon, ...extra }, [], { select: () => { shut(); act(); } });
    this.menuCount += 1;
    send(
      ...this.menus.show([this.menuCount], () =>
        el("ui-menu", { open: true, at, label: w.t("rv.row.menu") }, [
          el("ui-menu-heading", { label: rowTip(w, f) }, []),
          item(w.t(viewed ? "rv.row.unmark" : "rv.row.mark"), viewed ? "circle" : "circle-check", () => this.hooks.mark(f.path, !viewed)),
          item(w.t("openInEditor"), "file-pen", () => this.hooks.editor(f.path), { disabled: f.letter.startsWith("D") }),
          item(w.t("rv.row.copy"), "copy", () => undefined, { copyText: f.path }),
        ], { close: shut }),
      ),
    );
  }

  private openOptions(anchor: ElementNode): void {
    const w = this.hooks.words();
    const o = this.hooks.options();
    const shut = (): void => send(...this.menus.fill(null));
    const item = (label: string, checked: boolean, act: () => void): ElementNode => el("ui-menu-item", { label, checked }, [], { select: () => { shut(); act(); } });
    const action = (label: string, act: () => void): ElementNode => el("ui-menu-item", { label }, [], { select: () => { shut(); act(); } });
    this.menuCount += 1;
    send(
      ...this.menus.show([this.menuCount], () =>
        el("ui-menu", { open: true, anchor: anchor.id, label: w.t("rv.options") }, [
          el("ui-menu-heading", { label: w.t("rv.opt.view") }, []),
          ...LIST_MODES.map((m) => item(w.t(`rv.opt.${m}`), o.list === m, () => this.hooks.setOptions({ list: m }))),
          el("ui-menu-heading", { label: w.t("rv.opt.sort") }, []),
          ...SORTS.map((s) => item(w.t(`rv.sort.${s}`), o.sort === s, () => this.hooks.setOptions({ sort: s }))),
          el("ui-menu-heading", { label: w.t("rv.opt.viewed") }, []),
          ...VIEWED_PLACES.map((v) => item(w.t(`rv.viewed.${v}`), o.viewed === v, () => this.hooks.setOptions({ viewed: v }))),
          el("ui-divider", {}, []),
          item(w.t("rv.opt.compact"), o.compact, () => this.hooks.setOptions({ compact: !o.compact })),
          action(w.t("rv.opt.expand"), () => this.hooks.foldAll(true)),
          action(w.t("rv.opt.collapse"), () => this.hooks.foldAll(false)),
        ], { close: shut }),
      ),
    );
  }
}
