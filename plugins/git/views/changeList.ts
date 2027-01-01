// The Changes pane's list (wiki: Git plugin › The tab and the panes): a virtual `ui-tree` of the
// groups Conflicts, Staged, Changes and Untracked, each with its folders and files (changeTree.ts).
// A file's row has its status letter and counts, and Stage or Unstage; a folder's and a group's
// row stage or unstage what is beneath. A click or Enter on a file opens its diff in the tab; on a
// group or a folder it opens or closes it.
//
// Several files can be selected (selection.ts): Ctrl- and Shift-click, Shift-arrows, Ctrl+Space,
// Ctrl+A for every file shown, Escape back to the focused row. A click on a file opens its diff
// whatever the modifiers, unless it took the file out of the selection: the diff shown is the last
// file clicked. A right-click, the Menu key or Shift+F10 opens the view's own menu (menu.ts), of
// the row or of the selection the row is in; off the rows, the list's own. The file the work area
// shows is selected when the work area moves to it, unless the selection holds it already.

import { Region, el, insert, navigate, remove, send, setProp, viewState, virtualRows, type ElementNode, type MutationRecord, type SelectPayload, type VirtualRows } from "@papote/plugin/view";
import type { ChangesOk } from "../shared/types.ts";
import { everyChange, groupTarget, treeRows, type TreeRow } from "./changeTree.ts";
import type { EditTarget } from "./data.ts";
import { COLLAPSED_MAX, keepName, kept, ofRoot, rootId } from "./kept.ts";
import { fileMenu, listMenu } from "./menu.ts";
import { diffHref, editorHref, letterTone, viewHref } from "./model.ts";
import { letterBadge } from "./parts.ts";
import { afterSelect, allFiles, collapseTo, prune, sameKeys, targetsOf, type Selection } from "./selection.ts";
import type { Words } from "./strings.ts";

/** The keys the tree hands to the view: select every file, and fall back to the focused row. */
const SELECT_ALL = "Mod+A";
const ESCAPE = "Escape";
/** The `viewState` key of the Compact folders choice. */
const COMPACT_KEY = "changes.compactFolders";

type Point = { x: number; y: number };

export interface ListHooks {
  words(): Words;
  /** A write is running: Stage and Unstage wait. */
  busy(): boolean;
  /** The list is filtered: a group is then not all there is to act on. */
  filtered(): boolean;
  /** Stages or unstages `target`, then reads the repository again. */
  edit(stage: boolean, target: EditTarget): void;
  /** Reads the repository again. */
  reload(): void;
}

/** The catalogue key of a row's Stage or Unstage button label. */
function actionKey(kind: TreeRow["kind"], stage: boolean) {
  if (kind === "file") return stage ? "stageFile" : "unstageFile";
  return stage ? "stageIn" : "unstageIn";
}

/** The icon prop of a row: a file's, or a folder's open or closed; a group has none. */
function rowIcon(r: TreeRow): { icon?: string } {
  if (r.kind === "file") return { icon: "file" };
  if (r.kind === "folder") return { icon: r.expanded ? "folder-open" : "folder" };
  return {};
}

export class ChangeList {
  private readonly hooks: ListHooks;
  private changes: ChangesOk | null = null;
  /** The tree's visible rows; the groups and folders the person closed are kept per folder (`collapsed`). */
  private rows: TreeRow[] = [];
  private sel: Selection = { keys: [], anchor: null };
  /** The selection the shell shows, as far as this view knows: its last `select`, or what this set. */
  private shown: string[] = [];
  /** The row of the file the work area shows, as last told. */
  private placeKey: string | null = null;
  private tree: { node: ElementNode<"ui-tree">; rows: VirtualRows } | null = null;
  /** Where the menu is drawn; the menu open: the rows it acts on (none: the list's own) and where. */
  private region = new Region();
  private menu: { keys: string[]; at: Point; id: number } | null = null;
  private menuCount = 0;

  /** Compact folders: a chain of single folders is one row. On until the person turns it off. */
  private compact = true;
  private optionsCount = 0;

  constructor(hooks: ListHooks) {
    this.hooks = hooks;
  }

  /** The keys of the groups and folders closed in the folder looked at, as kept (kept.ts). */
  private collapsed(): Set<string> {
    return new Set(ofRoot(kept().collapsed));
  }

  /** Opens (`open`) or closes the rows `keys`, and keeps what is closed; whether anything changed. */
  private fold(keys: readonly string[], open: boolean): boolean {
    const closed = this.collapsed();
    const before = closed.size;
    for (const key of keys) {
      if (open) closed.delete(key);
      else closed.add(key);
    }
    if (closed.size === before) return false;
    const list = [...closed].slice(-COLLAPSED_MAX);
    if (list.length === 0) kept().collapsed.delete(rootId());
    else kept().collapsed.set(rootId(), list);
    return true;
  }

  /** Reads the kept Compact folders choice, once the list is made; a read after the person's own toggle is dropped. Never rejects. */
  async start(): Promise<void> {
    const before = this.compact;
    try {
      const kept = await viewState.get(COMPACT_KEY);
      if (typeof kept === "boolean" && before === this.compact && kept !== this.compact) this.setCompact(kept, false);
    } catch (e) {
      // Without a store (no workspace) the choice lives as long as the view.
      console.warn("git: compact folders not read", e);
    }
  }

  /** Sets Compact folders: redraws the rows and the menu's check, and keeps the choice when `keep`. */
  private setCompact(on: boolean, keep: boolean): void {
    this.compact = on;
    if (keep) viewState.set(COMPACT_KEY, on).catch((e: unknown) => { console.warn("git: compact folders not kept", e); });
    if (this.tree === null) return;
    this.rebuild();
    this.sync(true);
  }

  /** The tree's header: the cog, and under it the options menu (drawn only while open), with Compact folders. */
  private header(): ElementNode<"ui-row"> {
    const w = this.hooks.words();
    const region = new Region();
    const shut = (): void => send(...region.show([0], () => null));
    const open = (button: ElementNode): void => {
      this.optionsCount += 1;
      const item = el("ui-menu-item", { label: w.t("tree.compact"), checked: this.compact }, [], {
        select: () => {
          shut();
          this.setCompact(!this.compact, true);
        },
      });
      send(...region.show([this.optionsCount], () => el("ui-menu", { open: true, anchor: button.id, label: w.t("tree.options") }, [item], { close: shut })));
    };
    const button: ElementNode<"ui-icon-button"> = el("ui-icon-button", { icon: "settings", label: w.t("tree.options"), size: "small" }, [], { press: () => open(button) });
    return el("ui-row", { justify: "end", align: "center" }, [button, region.node]);
  }

  /** A new box for the menu, to place once in the pane: an open menu is forgotten with the old one. */
  overlay(): ElementNode {
    this.menu = null;
    this.region = new Region();
    return this.region.node;
  }

  /** The tree is not drawn any more (the repository cannot be read): its menu goes with the next `update`. */
  leave(): void {
    this.tree = null;
    this.changes = null;
    this.menu = null;
  }

  /** A new tree of `changes` under its header (the options cog), the row `placeKey` being the file the work area shows. */
  draw(changes: ChangesOk, placeKey: string | null): ElementNode<"ui-stack"> {
    this.take(changes, placeKey);
    const rows = virtualRows({ insert, remove }, () => this.rows.length, (i) => this.rowNode(i), { margin: 20 });
    this.shown = this.display();
    const node = el(
      "ui-tree",
      { keep: keepName("changes-tree"), count: this.rows.length, label: this.hooks.words().t("treeLabel"), density: "compact", typeahead: true, multiselect: true, keys: [SELECT_ALL, ESCAPE], selected: this.shown },
      [],
      {
        range: ({ from, to }) => send(...rows.range(from, to)),
        toggle: ({ key, expanded }) => this.setOpen(key, expanded),
        select: (p) => this.onSelect(p),
        activate: ({ key }) => this.go(key),
        contextmenu: ({ key, x, y, via }) => this.openMenu(key, { x, y }, via),
        key: ({ name, key }) => {
          if (name === SELECT_ALL) this.sel = { keys: allFiles(this.rows), anchor: this.sel.anchor };
          else if (name === ESCAPE) this.sel = collapseTo(this.sel, key, this.rows);
          this.sync(false);
        },
      },
    );
    rows.attach(node);
    this.tree = { node, rows };
    return el("ui-stack", { gap: 0 }, [this.header(), node]);
  }

  /** The records that show `changes` in the tree already drawn, and the menu as it now is. */
  update(changes: ChangesOk | null, placeKey: string | null): MutationRecord[] {
    if (!this.tree || changes === null) return this.menuRecords();
    this.take(changes, placeKey);
    return this.records(true);
  }

  // The state ----------------------------------------------------------------------------------

  /** Takes a new answer: the rows, and the selection, which follows the work area's file when it moves. */
  private take(changes: ChangesOk, placeKey: string | null): void {
    this.changes = changes;
    if (placeKey !== this.placeKey) {
      const was = this.placeKey;
      this.placeKey = placeKey;
      if (placeKey !== null && !this.sel.keys.includes(placeKey)) this.sel = { keys: [placeKey], anchor: placeKey };
      // The work area left the file: its mark goes, a selection of the person's stays.
      else if (placeKey === null && sameKeys(this.sel.keys, was === null ? [] : [was])) this.sel = { keys: [], anchor: this.sel.anchor };
    }
    this.rebuild();
  }

  /** The rows as the groups and folders are open now; a selected file that no longer shows is dropped. */
  private rebuild(): void {
    const changes = this.changes;
    if (changes === null) return;
    const w = this.hooks.words();
    const labels = { conflict: w.t("group.conflict"), staged: w.t("group.staged"), unstaged: w.t("group.unstaged"), untracked: w.t("group.untracked") };
    this.rows = treeRows(changes, this.collapsed(), labels, w.locale, this.compact);
    this.sel = { keys: prune(this.sel.keys, this.rows), anchor: this.sel.anchor };
  }

  /** The rows the menu acts on, as they are now. */
  private menuTargets(): TreeRow[] {
    const keys = new Set(this.menu?.keys);
    return this.rows.filter((r) => keys.has(r.key));
  }

  /** What the tree shows selected: the files selected, or the group or folder whose menu is open. */
  private display(): string[] {
    const targets = this.menuTargets();
    const [only] = targets;
    return targets.length === 1 && only && only.kind !== "file" ? [only.key] : this.sel.keys;
  }

  // What is sent -------------------------------------------------------------------------------

  /** The tree's records: its rows when they changed, the selection when it is not what the shell shows, the menu. */
  private records(rowsChanged: boolean): MutationRecord[] {
    if (!this.tree) return this.menuRecords();
    const out: MutationRecord[] = [];
    // The menu first: one whose rows are gone closes, and no longer marks a row.
    const menu = this.menuRecords();
    if (rowsChanged) out.push(setProp(this.tree.node, "count", this.rows.length));
    const wanted = this.display();
    if (!sameKeys(wanted, this.shown)) {
      this.shown = [...wanted];
      out.push(setProp(this.tree.node, "selected", this.shown));
    }
    if (rowsChanged) out.push(...this.tree.rows.refresh());
    return [...out, ...menu];
  }

  private sync(rowsChanged: boolean): void {
    const out = this.records(rowsChanged);
    if (out.length > 0) send(...out);
  }

  // The rows -----------------------------------------------------------------------------------

  private rowNode(index: number): ElementNode<"ui-list-item"> | null {
    const r = this.rows[index];
    if (!r) return null;
    const props = {
      index,
      key: r.key,
      depth: r.depth,
      label: r.label,
      ...rowIcon(r),
      ...(r.kind !== "file" ? { expandable: true, expanded: r.expanded } : {}),
    };
    return el("ui-list-item", props, this.trailing(r));
  }

  /** What follows a row's name: a group's count, a file's rename, counts and letter; then Stage or Unstage. */
  private trailing(r: TreeRow): ElementNode[] {
    const out: ElementNode[] = [];
    if (r.kind === "group") out.push(el("ui-text", { emphasis: "low", size: "small" }, [new Intl.NumberFormat(this.hooks.words().locale).format(r.paths.length)]));
    if (r.change !== undefined) out.push(...this.changeParts(r.change, r.side));
    const action = this.action(r);
    if (action !== null) out.push(action);
    return out;
  }

  /** A changed file's rename, counts and status letter. */
  private changeParts(change: NonNullable<TreeRow["change"]>, side: TreeRow["side"]): ElementNode[] {
    const w = this.hooks.words();
    const out: ElementNode[] = [];
    if (change.from !== undefined) out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("renamedFrom", { from: change.from })]));
    if (change.binary) out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("binary")]));
    else if (change.submodule) out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("submodule")]));
    else out.push(...this.countParts(change));
    out.push(letterBadge(change.letter, letterTone(change.letter, side)));
    return out;
  }

  /** The lines added and removed, each shown only when above zero. */
  private countParts(change: NonNullable<TreeRow["change"]>): ElementNode[] {
    const w = this.hooks.words();
    const out: ElementNode[] = [];
    if (change.added !== undefined && change.added > 0) out.push(el("ui-text", { tone: "success", size: "small" }, [w.t("added", { count: change.added })]));
    if (change.removed !== undefined && change.removed > 0) out.push(el("ui-text", { tone: "danger", size: "small" }, [w.t("removed", { count: change.removed })]));
    return out;
  }

  /** Stage (Unstage in the Staged group) for a file, a folder or a group; none for the Conflicts group. */
  private action(r: TreeRow): ElementNode<"ui-icon-button"> | null {
    const stage = r.side !== "staged";
    // In Conflicts, staging marks a file resolved: only one file at a time, never a folder's or the group's.
    if (r.side === "conflict" && r.kind !== "file") return null;
    const label = this.hooks.words().t(actionKey(r.kind, stage), { name: r.label });
    return el("ui-icon-button", { icon: stage ? "plus" : "minus", label, size: "small", disabled: this.hooks.busy() }, [], { press: () => this.hooks.edit(stage, this.targetOf(r)) });
  }

  private targetOf(r: TreeRow): EditTarget {
    if (r.kind === "group" && this.changes !== null) return groupTarget(this.changes, r.side, this.hooks.filtered());
    return { paths: r.paths };
  }

  // The gestures -------------------------------------------------------------------------------

  /** A click or a key selected a row: a click on a file opens its diff, on a group or a folder opens or closes it. */
  private onSelect(p: SelectPayload): void {
    this.shown = [...p.selected];
    const row = this.rows.find((r) => r.key === p.key);
    const next = afterSelect(this.sel, p, this.rows);
    let rowsChanged = false;
    rowsChanged = this.fold(next.show, true) || rowsChanged;
    this.sel = { keys: next.keys, anchor: next.anchor };
    // A click acts at once, as the links did; the arrows only move, Enter acts.
    if (p.via === "click" && row && this.clicked(row, p, next.keys)) rowsChanged = true;
    // Rows that did not change still hold every file selected: only their order is set.
    if (rowsChanged) this.rebuild();
    else this.sel = { keys: prune(this.sel.keys, this.rows), anchor: this.sel.anchor };
    // A right-click's `contextmenu` follows at once, and says what is shown selected.
    if (p.via !== "menu") this.sync(rowsChanged);
  }

  /** A click on `row`, `keys` selected after it: opens the file's diff, or toggles the group or folder; true when the rows changed. */
  private clicked(row: TreeRow, p: SelectPayload, keys: readonly string[]): boolean {
    if (row.kind === "file") {
      // The diff shown is the last file clicked, unless the click took it out of the selection.
      if (keys.includes(row.key)) this.open(row);
      return false;
    }
    if (p.mods.ctrl || p.mods.shift) return false;
    this.fold([row.key], !row.expanded);
    return true;
  }

  private open(row: TreeRow): void {
    navigate(diffHref(row.paths[0] ?? "", row.side));
  }

  /** Enter or a double-click: a file opens its diff in the work area; a group or a folder opens or closes. */
  private go(key: string): void {
    const r = this.rows.find((row) => row.key === key);
    if (!r) return;
    if (r.kind === "file") this.open(r);
    else this.setOpen(key, !r.expanded);
  }

  private setOpen(key: string, open: boolean): void {
    this.fold([key], open);
    this.rebuild();
    this.sync(true);
  }

  // The menu -----------------------------------------------------------------------------------

  /** A right-click (`mouse`) or the Menu key (`key`), on the row `key` or off the rows. */
  private openMenu(key: string | undefined, at: Point, via: "mouse" | "key"): void {
    const targets = targetsOf(this.sel.keys, key, via, this.rows);
    // What the menu acts on is drawn selected: its files, or the group or folder alone (display).
    if (targets.length > 0) this.sel = { keys: targets.filter((r) => r.kind === "file").map((r) => r.key), anchor: this.sel.anchor };
    this.menuCount += 1;
    this.menu = { keys: targets.map((r) => r.key), at, id: this.menuCount };
    this.sync(false);
  }

  private closeMenu(): void {
    this.menu = null;
    this.sync(false);
  }

  /** The records that draw the menu open now, once: it is not drawn again while it stays the same one. */
  private menuRecords(): MutationRecord[] {
    const open = this.menu;
    const changes = this.changes;
    const none = (): MutationRecord[] => this.region.show([0], () => null);
    if (open === null || changes === null) return none();
    const w = this.hooks.words();
    const close = (): void => this.closeMenu();
    if (open.keys.length === 0) return this.region.show([open.id], () => this.ownMenu(changes, open.at, close, w));
    const targets = this.menuTargets();
    if (targets.length === 0) {
      // Its rows are gone (a new answer, a folder closed): the menu has nothing left to act on.
      this.menu = null;
      return none();
    }
    return this.region.show([open.id], () =>
      fileMenu(targets, open.at, this.hooks.busy(), {
        open: (row) => this.open(row),
        editor: (path) => navigate(editorHref(path)),
        blame: (path) => navigate(viewHref(path, null, "blame")),
        stage: (paths) => this.hooks.edit(true, this.editTarget(targets, paths)),
        unstage: (paths) => this.hooks.edit(false, this.editTarget(targets, paths)),
        close,
      }, w),
    );
  }

  /** What Stage or Unstage of the menu acts on: a group's own target (all of it when it can be), else the paths. */
  private editTarget(targets: readonly TreeRow[], paths: string[]): EditTarget {
    const [only] = targets;
    return targets.length === 1 && only?.kind === "group" ? this.targetOf(only) : { paths };
  }

  /** The list's own menu, off the rows. */
  private ownMenu(changes: ChangesOk, at: Point, close: () => void, w: Words): ElementNode {
    const filtered = this.hooks.filtered();
    const idle = !this.hooks.busy();
    const every = everyChange(changes, filtered);
    return listMenu(at, { files: allFiles(this.rows).length > 0, stage: idle && every !== null, unstage: idle && changes.staged.length > 0 }, {
      selectAll: () => {
        this.sel = { keys: allFiles(this.rows), anchor: this.sel.anchor };
        this.sync(false);
      },
      stageAll: () => {
        if (every !== null) this.hooks.edit(true, every);
      },
      unstageAll: () => this.hooks.edit(false, groupTarget(changes, "staged", filtered)),
      refresh: () => this.hooks.reload(),
      close,
    }, w);
  }
}
