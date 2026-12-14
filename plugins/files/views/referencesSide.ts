// The References side of the Files tab (Shift F12 or "Find references" in the editor's menu): a
// header, "References to `word`" with the count as its meta line, then the places grouped by file;
// a line opens the file there. It keeps the last results until the next ask.

import { el, insert, remove, send, setProp, virtualRows, type ElementNode, type MutationRecord, type VirtualRows } from "@papote/plugin/view";
import { iconOf } from "./address.ts";
import { ReferenceResults, readReferences, type ReferenceRow } from "./referencesModel.ts";
import type { Strings } from "./strings.ts";

/** The side's nodes while it is shown: built afresh each time (see `mount`). */
interface ReferencesUi {
  header: ElementNode<"ui-page-header">;
  list: ElementNode<"ui-tree">;
  rows: VirtualRows;
}

export class ReferencesSide {
  private ui: ReferencesUi | null = null;
  private readonly results = new ReferenceResults();
  /** Whether the editor answered once: before, the side says how to ask. */
  private asked = false;

  private readonly strings: () => Strings;
  private readonly openAt: (path: string, line: number) => unknown;

  constructor(strings: () => Strings, openAt: (path: string, line: number) => unknown) {
    this.strings = strings;
    this.openAt = openAt;
  }

  /** The header's title and its count line, from what the side holds. */
  private words(): { title: string; summary: string } {
    const s = this.strings();
    if (!this.asked) return { title: s.t("references"), summary: s.t("referencesHint") };
    const word = this.results.word;
    const title = word === "" ? s.t("references") : s.t("referencesTo", { word });
    if (this.results.count === 0) return { title, summary: s.t("referencesNone") };
    return { title, summary: s.plural("referencesCount", this.results.count, { files: s.plural("files", this.results.files) }) };
  }

  /** The side's node, built from what it holds now, to insert in the tab. */
  mount(): ElementNode<"ui-stack"> {
    const s = this.strings();
    const words = this.words();
    const rows = virtualRows({ insert, remove }, () => this.results.rows().length, (i) => this.rowNode(i), { margin: 20 });
    const list = el("ui-tree", { count: this.results.rows().length, label: s.t("referencesResults"), density: "compact" }, [], {
      range: ({ from, to }) => send(...rows.range(from, to)),
      toggle: ({ key, expanded }) => { this.setFileOpen(key, expanded); },
      activate: ({ key }) => {
        const r = this.results.row(key);
        if (!r) return;
        if (r.depth === 0) this.setFileOpen(r.path, !r.expanded);
        else if (r.line !== undefined) this.openAt(r.path, r.line);
      },
    });
    rows.attach(list);
    const header = el("ui-page-header", { title: words.title, icon: "list-tree", meta: words.summary });
    this.ui = { header, list, rows };
    // The header pads itself; the list runs to the edges (its rows have their own inset).
    return el("ui-stack", { gap: 0 }, [header, list]);
  }

  /** The tab removed the node `mount` gave: nothing is sent until it is mounted again. */
  unmount(): void {
    this.ui = null;
  }

  /**
   * The editor's `references` event: the results replace the last ones, even when empty. False
   * when the payload is not one (the side keeps what it had).
   */
  show(payload: unknown): boolean {
    const read = readReferences(payload);
    if (!read) return false;
    this.results.set(read.word, read.items);
    this.asked = true;
    this.draw();
    return true;
  }

  /** The tab shows another root: the results, about the root left, go; the side says how to ask. */
  clear(): void {
    this.results.set("", []);
    this.asked = false;
    this.draw();
  }

  relabel(): void {
    const s = this.strings();
    this.draw((ui) => [setProp(ui.list, "label", s.t("referencesResults"))]);
  }

  private rowNode(index: number): ElementNode<"ui-list-item"> | null {
    const r: ReferenceRow | undefined = this.results.rows()[index];
    if (!r) return null;
    const s = this.strings();
    if (r.depth === 1) return el("ui-list-item", { index, key: r.key, depth: 1, label: `${s.count(r.line ?? 0)}: ${r.label}` });
    return el("ui-list-item", { index, key: r.key, depth: 0, label: r.label, icon: iconOf(r.path, false), expandable: true, expanded: r.expanded }, [
      el("ui-badge", {}, [s.count(r.count ?? 0)]),
    ]);
  }

  private setFileOpen(path: string, open: boolean): void {
    this.results.setOpen(path, open);
    this.draw();
  }

  /** The header's title and count, the rows in view, and `more` of the shown nodes, in one batch. */
  private draw(more: (ui: ReferencesUi) => MutationRecord[] = () => []): void {
    const ui = this.ui;
    if (!ui) return;
    const words = this.words();
    send(setProp(ui.list, "count", this.results.rows().length), ...ui.rows.refresh(), setProp(ui.header, "title", words.title), setProp(ui.header, "meta", words.summary), ...more(ui));
  }
}
