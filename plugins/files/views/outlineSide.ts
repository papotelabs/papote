// The Outline side of the Files tab (next to References): the open file's symbols as a tree, from
// the editor's `symbols` event, following the cursor; a click puts the cursor on the symbol. It
// keeps the last symbols until the file shown changes. Looks like the References side: a header
// with its count line, then the list to the edges.

import { el, insert, remove, send, setProp, virtualRows, type ElementNode, type MutationRecord, type VirtualRows } from "@papote/plugin/view";
import { KIND_ICON, Outline, readSymbols, type OutlineRow } from "./symbolsModel.ts";
import type { Strings } from "./strings.ts";

/** The side's nodes while it is shown: built afresh each time (see `mount`). */
interface OutlineUi {
  header: ElementNode<"ui-page-header">;
  list: ElementNode<"ui-tree">;
  rows: VirtualRows;
}

export class OutlineSide {
  private ui: OutlineUi | null = null;
  private readonly outline = new Outline();
  /** Whether the editor gave symbols once for the file shown: before, the side says what it is for. */
  private known = false;
  /** The row the cursor is on, selected in the list. */
  private current: string | null = null;
  /** Rises with each scroll to the cursor's row. */
  private seq = 0;
  private cursor: { line: number; col: number } | null = null;

  private readonly strings: () => Strings;
  private readonly jump: (line: number, col: number) => unknown;

  /** `jump`: puts the editor's cursor on a symbol's name (1-based line, 0-based column). */
  constructor(strings: () => Strings, jump: (line: number, col: number) => unknown) {
    this.strings = strings;
    this.jump = jump;
  }

  private words(): { title: string; summary: string } {
    const s = this.strings();
    if (!this.known) return { title: s.t("outline"), summary: s.t("outlineHint") };
    if (this.outline.count === 0) return { title: s.t("outline"), summary: s.t("outlineNone") };
    return { title: s.t("outline"), summary: s.plural("outlineCount", this.outline.count) };
  }

  /** The side's node, built from what it holds now, to insert in the tab. */
  mount(): ElementNode<"ui-stack"> {
    const s = this.strings();
    const words = this.words();
    const rows = virtualRows({ insert, remove }, () => this.outline.rows().length, (i) => this.rowNode(i), { margin: 20 });
    const list = el("ui-tree", { count: this.outline.rows().length, label: s.t("outlineResults"), density: "compact", selected: this.current === null ? [] : [this.current] }, [], {
      range: ({ from, to }) => send(...rows.range(from, to)),
      toggle: ({ key, expanded }) => { this.setOpen(key, expanded); },
      activate: ({ key }) => {
        const r = this.outline.row(key);
        if (r) this.jump(r.node.line, r.node.col);
      },
    });
    rows.attach(list);
    const header = el("ui-page-header", { title: words.title, icon: "list-tree", meta: words.summary });
    this.ui = { header, list, rows };
    return el("ui-stack", { gap: 0 }, [header, list]);
  }

  /** The tab removed the node `mount` gave: nothing is sent until it is mounted again. */
  unmount(): void {
    this.ui = null;
  }

  /** The editor's `symbols` event for the file shown. False when the payload is not one (the side keeps what it had). */
  show(payload: unknown): boolean {
    const nodes = readSymbols(payload);
    if (nodes === null) return false;
    this.outline.set(nodes);
    this.known = true;
    this.current = this.cursor ? this.outline.keyAt(this.cursor.line, this.cursor.col) : null;
    this.draw((ui) => this.selection(ui));
    return true;
  }

  /** The file shown changed, or the root: the symbols were about another file. */
  clear(): void {
    this.outline.set([]);
    this.known = false;
    this.current = null;
    this.cursor = null;
    this.draw((ui) => this.selection(ui));
  }

  /** The editor's cursor moved: the row of the symbol it is in is selected, and scrolled to when `reveal`. */
  follow(line: number, col: number, reveal = true): void {
    this.cursor = { line, col };
    const key = this.outline.keyAt(line, col);
    if (key === this.current) return;
    this.current = key;
    this.draw((ui) => [...this.selection(ui), ...this.scroll(ui, reveal)]);
  }

  relabel(): void {
    const s = this.strings();
    this.draw((ui) => [setProp(ui.list, "label", s.t("outlineResults"))]);
  }

  /** The key of the row the cursor is on (for tests and the tab), or null. */
  get currentKey(): string | null {
    return this.current;
  }

  private selection(ui: OutlineUi): MutationRecord[] {
    return [setProp(ui.list, "selected", this.current === null ? [] : [this.current])];
  }

  private scroll(ui: OutlineUi, reveal: boolean): MutationRecord[] {
    if (!reveal || this.current === null) return [];
    const index = this.outline.rows().findIndex((r) => r.key === this.current);
    return index < 0 ? [] : [setProp(ui.list, "scrollTo", { index, seq: ++this.seq, align: "nearest" })];
  }

  private rowNode(index: number): ElementNode<"ui-list-item"> | null {
    const r: OutlineRow | undefined = this.outline.rows()[index];
    if (!r) return null;
    return el("ui-list-item", {
      index,
      key: r.key,
      depth: r.depth,
      label: r.node.name,
      icon: KIND_ICON[r.node.kind],
      ...(r.node.detail === undefined ? {} : { detail: r.node.detail }),
      ...(r.expandable ? { expandable: true, expanded: r.expanded } : {}),
    });
  }

  private setOpen(key: string, open: boolean): void {
    this.outline.setOpen(key, open);
    this.draw();
  }

  /** The header's count line, the rows in view, and `more` of the shown nodes, in one batch. */
  private draw(more: (ui: OutlineUi) => MutationRecord[] = () => []): void {
    const ui = this.ui;
    if (!ui) return;
    const words = this.words();
    send(setProp(ui.list, "count", this.outline.rows().length), ...ui.rows.refresh(), setProp(ui.header, "title", words.title), setProp(ui.header, "meta", words.summary), ...more(ui));
  }
}
