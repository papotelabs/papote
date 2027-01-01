// The grid of one dashboard (wiki: Dashboard plugin › Layout): a `ui-grid` of four columns with
// fixed rows, each panel a keyed `ui-grid-cell` placed where the layout says, and each run of empty
// cells one big **Add a panel** button. Its children are kept in reading order (the one-column
// layout draws them in that order) and kept across redraws: a frame whose shape holds is updated
// in place, so a lent panel's worker is not restarted by a move or a resize.
//
// Dragging: the grid is `editable` but in the one-column layout; the shell's grid moves a cell by
// its title (the cell's `ui-grid-handle`) and resizes it by its corner grip, and sends one `move`
// or `resize` at the drop, which the page places (views/drop.ts). A redraw keeps the panel just
// moved, and as many others as it can, where they are in the tree: a frame built again would lose
// the keyboard's focus and restart a lent panel's worker.

import { el, insert, remove, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { COLUMNS, MAX_ROWS, type EmptySlot, type Placed } from "../shared/layout.ts";
import type { PanelData } from "../shared/types.ts";
import { Frame, shapeOf, type PanelHost, type Twin } from "./frame.ts";
import { slotWords, type PanelState } from "./model.ts";

export interface GridHost extends PanelHost {
  /** Opens the chooser on an empty slot, anchored on its button. */
  openChooser(slot: EmptySlot, anchor: string): void;
  /** The shell's grid dropped a cell on a new place, or with a new size (untrusted payloads). */
  moved(payload: unknown): void;
  resized(payload: unknown): void;
}

interface Entry {
  key: string;
  shape: string;
  node: ElementNode;
  frame?: Frame;
}

/** What one redraw shows. */
export interface GridView {
  name: string;
  panels: readonly Placed<PanelData>[];
  states: ReadonlyMap<string, PanelState>;
  slots: readonly EmptySlot[];
  /** A Note just added, to open on its text. */
  open: string | null;
  /** Whether the person can drag panels: not in the one-column layout, nor on a read-only file. */
  editable: boolean;
  /** Whether the grid is drawn as one column: as the page is narrow, never by the grid's own width. */
  fold: boolean;
  /** The panel just moved, kept in the tree even when its place in the reading order changed. */
  keep: string | null;
}

export class Grid {
  readonly node: ElementNode<"ui-grid">;
  private readonly entries: Entry[] = [];
  /** The empty slots' buttons, by slot key, for the chooser's anchor. */
  readonly buttons = new Map<string, ElementNode<"ui-button">>();

  private readonly host: GridHost;
  private editable = false;
  private fold = false;
  private name: string;

  constructor(host: GridHost, name: string) {
    this.host = host;
    this.name = name;
    this.node = el(
      "ui-grid",
      { columns: COLUMNS, gap: 3, fixedRows: true, fold: false, editable: false, maxRows: MAX_ROWS, label: host.w.t("gridLabel", { name }) },
      [],
      { move: (p) => host.moved(p), resize: (p) => host.resized(p) },
    );
  }

  /** The frame of panel `id`, if shown. */
  frame(id: string): Frame | undefined {
    return this.entries.find((e) => e.key === id)?.frame;
  }

  /** The grid leaves the tree: every frame stops watching, so an answer that comes later touches nothing. */
  dispose(): void {
    for (const e of this.entries) e.frame?.dispose();
    this.entries.length = 0;
    this.buttons.clear();
  }

  render(view: GridView): MutationRecord[] {
    const targets = [
      ...view.panels.map((p) => ({ key: p.id, row: p.row, column: p.column, panel: p })),
      ...view.slots.map((s) => ({ key: slotKey(s), row: s.row, column: s.column, slot: s })),
    ].sort((a, b) => a.row - b.row || a.column - b.column);
    const out: MutationRecord[] = [];
    if (view.name !== this.name) {
      this.name = view.name;
      out.push(setProp(this.node, "label", this.host.w.t("gridLabel", { name: view.name })));
    }
    if (view.editable !== this.editable) {
      this.editable = view.editable;
      out.push(setProp(this.node, "editable", view.editable));
    }
    if (view.fold !== this.fold) {
      this.fold = view.fold;
      out.push(setProp(this.node, "fold", view.fold));
    }
    // Keep what holds its shape and its order among the others; drop the rest, from the end so
    // indexes hold. What is dropped is built again where it now reads.
    const shapeOfTarget = (t: (typeof targets)[number]) => ("panel" in t && t.panel ? shapeOf(stateOf(view, t.panel)) : "slot");
    const wanted = new Map(targets.map((t) => [t.key, shapeOfTarget(t)]));
    const same = this.entries.filter((e) => wanted.get(e.key) === e.shape).map((e) => e.key);
    const kept = keptInOrder(same, targets.map((t) => t.key).filter((k) => same.includes(k)), view.keep);
    for (let i = this.entries.length - 1; i >= 0; i -= 1) {
      const e = this.entries[i] as Entry;
      if (!kept.has(e.key)) {
        out.push(remove(this.node, i));
        this.entries.splice(i, 1);
        e.frame?.dispose();
        if (e.key.startsWith("slot:")) this.buttons.delete(e.key);
      }
    }
    const twins = twinsOf(targets.flatMap((t) => ("panel" in t && t.panel ? [t.panel] : [])));
    targets.forEach((t, i) => {
      if (this.entries[i]?.key === t.key) {
        const e = this.entries[i] as Entry;
        if (e.frame && "panel" in t && t.panel) out.push(...e.frame.retwin(twins.get(t.key) ?? null), ...e.frame.update(t.panel));
        return;
      }
      const entry = "panel" in t && t.panel ? this.panelEntry(view, t.panel, twins.get(t.key) ?? null) : this.slotEntry((t as { slot: EmptySlot }).slot);
      out.push(insert(this.node, i, entry.node));
      this.entries.splice(i, 0, entry);
    });
    return out;
  }

  private panelEntry(view: GridView, p: Placed<PanelData>, twin: Twin | null): Entry {
    const state = stateOf(view, p);
    const frame = new Frame(this.host, p, state, view.open === p.id, twin);
    return { key: p.id, shape: frame.shape, node: frame.cell, frame };
  }

  private slotEntry(s: EmptySlot): Entry {
    const w = this.host.w;
    const key = slotKey(s);
    const button: ElementNode<"ui-button"> = el("ui-button", { icon: "plus", emphasis: "low" }, [w.t("addPanel")], {
      press: () => this.host.openChooser(s, button.id),
    });
    this.buttons.set(key, button);
    const node = el("ui-grid-cell", { column: s.column, row: s.row, columns: s.columns, rows: s.rows }, [
      el("ui-stack", { gap: 1, align: "center", pad: 3 }, [button, el("ui-text", { size: "small", emphasis: "low" }, [slotWords(w, s)])]),
    ]);
    return { key, shape: "slot", node };
  }
}

/**
 * Which of the keys drawn in `old` order can stay where they are when `next` (the same keys, in
 * their new order) is drawn: the longest run of them in the same order in both, holding `pin` when
 * it is one of them.
 */
export function keptInOrder(old: readonly string[], next: readonly string[], pin: string | null): Set<string> {
  const at = new Map(old.map((k, i) => [k, i]));
  const pinAt = pin === null ? -1 : next.indexOf(pin);
  if (pin === null || pinAt < 0) return new Set(longestInOrder(next, at));
  const p = at.get(pin) as number;
  const before = next.slice(0, pinAt).filter((k) => (at.get(k) as number) < p);
  const after = next.slice(pinAt + 1).filter((k) => (at.get(k) as number) > p);
  return new Set([...longestInOrder(before, at), pin, ...longestInOrder(after, at)]);
}

/** The longest subsequence of `keys` whose places in `at` rise. */
function longestInOrder(keys: readonly string[], at: ReadonlyMap<string, number>): string[] {
  const length = keys.map(() => 1);
  const prev = keys.map(() => -1);
  keys.forEach((k, i) => {
    for (let j = 0; j < i; j += 1) {
      if ((at.get(keys[j] as string) as number) < (at.get(k) as number) && (length[j] as number) + 1 > (length[i] as number)) {
        length[i] = (length[j] as number) + 1;
        prev[i] = j;
      }
    }
  });
  let end = length.indexOf(Math.max(0, ...length));
  const out: string[] = [];
  while (end >= 0) {
    out.unshift(keys[end] as string);
    end = prev[end] as number;
  }
  return out;
}

/**
 * Which of the panels of one plugin titled alike (the case and the spaces around aside) each one is,
 * by id, in `panels`' order (the reading order); a panel titled as no other has none.
 */
export function twinsOf(panels: readonly PanelData[]): Map<string, Twin> {
  const named = new Map<string, string[]>();
  for (const p of panels) {
    const key = `${p.plugin}\n${p.title.trim().toLowerCase()}`;
    named.set(key, [...(named.get(key) ?? []), p.id]);
  }
  const out = new Map<string, Twin>();
  for (const ids of named.values()) {
    if (ids.length > 1) ids.forEach((id, i) => out.set(id, { n: i + 1, count: ids.length }));
  }
  return out;
}

export function slotKey(s: EmptySlot): string {
  return `slot:${s.row},${s.column},${s.rows},${s.columns}`;
}

function stateOf(view: GridView, p: PanelData): PanelState {
  return view.states.get(p.id) ?? { kind: "loading" };
}
