// The References side's results, kept by the view (the editor's `references` event: Shift+F12 or
// the menu's Find references): the places grouped by file, in the order the editor gave them,
// each file's lines by line number. Flattened into rows for the virtual `ui-tree`; every file is
// expanded until the person closes it. Pure: no worker.

import { TreeRows, type TreeItem } from "@papote/plugin/view";

/** One place, as the editor's `references` event carries it. */
export interface ReferenceHit {
  path: string;
  /** 1-based. */
  line: number;
  /** 0-based, UTF-16. */
  col?: number;
  text?: string;
}

/** One visible row: a file (depth 0) or one of its places (depth 1). */
export interface ReferenceRow {
  key: string;
  depth: 0 | 1;
  path: string;
  line?: number;
  col?: number;
  /** A file row's path, or a place row's line of source (may be empty). */
  label: string;
  /** A file row's number of places. */
  count?: number;
  expanded: boolean;
}

/** The key of a place row: a NUL cannot be in a path. */
export const placeKey = (path: string, line: number, col?: number) => `${path}\u0000${line}\u0000${col ?? ""}`;

/** Whether `value` is a place of the `references` event (what is not is left out of the side). */
export function isReferenceHit(value: unknown): value is ReferenceHit {
  if (typeof value !== "object" || value === null) return false;
  const v = value as Partial<Record<keyof ReferenceHit, unknown>>;
  return typeof v.path === "string" && v.path !== "" && typeof v.line === "number" && Number.isInteger(v.line) && v.line >= 1
    && (v.col === undefined || (typeof v.col === "number" && Number.isInteger(v.col) && v.col >= 0))
    && (v.text === undefined || typeof v.text === "string");
}

/** The `references` event's payload, read; null when it is not one. */
export function readReferences(value: unknown): { word: string; items: ReferenceHit[] } | null {
  if (typeof value !== "object" || value === null) return null;
  const v = value as { word?: unknown; items?: unknown };
  if (!Array.isArray(v.items)) return null;
  const items = v.items.filter(isReferenceHit).map((i): ReferenceHit => ({
    path: i.path,
    line: i.line,
    ...(i.col === undefined ? {} : { col: i.col }),
    ...(i.text === undefined ? {} : { text: i.text }),
  }));
  return { word: typeof v.word === "string" ? v.word : "", items };
}

/** What a row draws, besides its key, depth and state. */
type RowValue = Omit<ReferenceRow, "key" | "depth" | "expanded">;

export class ReferenceResults {
  private groups: { path: string; hits: ReferenceHit[] }[] = [];
  private readonly model = new TreeRows<RowValue>(() => this.items());
  private flat: ReferenceRow[] | null = null;
  /** The word the results are about ("" when none). */
  word = "";

  /** New results for `word`: every file expanded again. */
  set(word: string, items: readonly ReferenceHit[]): void {
    const by = new Map<string, ReferenceHit[]>();
    for (const hit of items) {
      const list = by.get(hit.path);
      if (list) list.push(hit);
      else by.set(hit.path, [hit]);
    }
    this.groups = [...by].map(([path, hits]) => ({ path, hits: [...hits].sort((a, b) => a.line - b.line || (a.col ?? 0) - (b.col ?? 0)) }));
    this.word = word;
    this.model.closeAll();
    for (const g of this.groups) this.model.setOpen(g.path, true);
    this.flat = null;
  }

  /** Places in all. */
  get count(): number {
    return this.groups.reduce((n, g) => n + g.hits.length, 0);
  }

  /** Files in all. */
  get files(): number {
    return this.groups.length;
  }

  /** Opens or closes a file's row. */
  setOpen(path: string, open: boolean): void {
    this.model.setOpen(path, open);
    this.flat = null;
  }

  rows(): readonly ReferenceRow[] {
    // Depth is 0 for a file and 1 for one of its places, as `ReferenceRow` says.
    this.flat ??= this.model.rows().map((r) => ({ key: r.key, depth: r.depth === 0 ? 0 : 1, expanded: r.expanded, ...r.value }));
    return this.flat;
  }

  /** A file's node and its places. */
  private items(): TreeItem<RowValue>[] {
    return this.groups.map((g) => ({
      key: g.path,
      value: { path: g.path, label: g.path, count: g.hits.length },
      children: () =>
        g.hits.map((h) => ({
          key: placeKey(g.path, h.line, h.col),
          value: { path: g.path, line: h.line, ...(h.col === undefined ? {} : { col: h.col }), label: (h.text ?? "").trim() },
        })),
    }));
  }

  /** The row of `key`, if visible. */
  row(key: string): ReferenceRow | undefined {
    return this.rows().find((r) => r.key === key);
  }
}
