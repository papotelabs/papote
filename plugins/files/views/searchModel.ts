// The Search side's results, kept by the view (wiki: Files plugin › Quick open and search):
// counts per file first, as the backend's `search.run` answers; a file's matching lines once it
// is opened (`search.file`). Flattened into rows for the virtual `ui-tree`. Pure: no worker.

import { TreeRows, type TreeItem } from "@papote/plugin/view";
import type { SearchCount, SearchLine, TextRange } from "../shared/types.ts";

/** One visible row: a file (depth 0) or one of its lines (depth 1). */
export interface SearchRow {
  key: string;
  depth: 0 | 1;
  path: string;
  /** A line row's line. */
  line?: number;
  /** A file row's path, or a line row's text. */
  label: string;
  /** A line row's matches, as UTF-16 columns of its untrimmed text: none when the answer had none. */
  ranges?: readonly TextRange[];
  /** A file row's count of matching lines. */
  count?: number;
  expanded: boolean;
  /** The row standing for matches a file did not list. */
  more?: number;
}

/** The key of a line row: a NUL cannot be in a path. */
export const lineKey = (path: string, line: number) => `${path}\u0000${line}`;
const moreKey = (path: string) => `${path}\u0000more`;

/** What a row draws, besides its key, depth and state. */
type RowValue = Omit<SearchRow, "key" | "depth" | "expanded">;

export class SearchResults {
  private files: SearchCount[] = [];
  private readonly lines = new Map<string, { matches: SearchLine[]; more: number }>();
  private readonly model = new TreeRows<RowValue>(() => this.items());
  private flat: SearchRow[] | null = null;

  /** New counts: every file closed again, every line forgotten. */
  set(files: readonly SearchCount[]): void {
    this.files = [...files];
    this.lines.clear();
    this.model.closeAll();
    this.flat = null;
  }

  /** Whether a file's lines are known. */
  listed(path: string): boolean {
    return this.lines.has(path);
  }

  setLines(path: string, matches: readonly SearchLine[], more = 0): void {
    this.lines.set(path, { matches: [...matches], more });
    this.model.invalidate();
    this.flat = null;
  }

  setOpen(path: string, open: boolean): void {
    this.model.setOpen(path, open);
    this.flat = null;
  }

  /** Every file closed (Collapse all); the lines already listed are kept for when one opens again. */
  closeAll(): void {
    this.model.closeAll();
    this.flat = null;
  }

  /** Drops the files at or under `path` (deleted or moved): how many files went, and their matching lines. */
  drop(path: string): { files: number; lines: number } {
    const gone = this.files.filter((f) => f.path === path || f.path.startsWith(`${path}/`));
    if (gone.length === 0) return { files: 0, lines: 0 };
    this.files = this.files.filter((f) => !gone.includes(f));
    for (const f of gone) this.lines.delete(f.path);
    this.model.invalidate();
    this.flat = null;
    return { files: gone.length, lines: gone.reduce((n, f) => n + f.count, 0) };
  }

  /** How many files the results list. */
  get size(): number {
    return this.files.length;
  }

  rows(): readonly SearchRow[] {
    // Depth is 0 for a file and 1 for one of its lines, as `SearchRow` says.
    this.flat ??= this.model.rows().map((r) => ({ key: r.key, depth: r.depth === 0 ? 0 : 1, expanded: r.expanded, ...r.value }));
    return this.flat;
  }

  /** A file's node and, once it is open and listed, its lines and the row for those not listed. */
  private items(): TreeItem<RowValue>[] {
    return this.files.map((f) => ({
      key: f.path,
      value: { path: f.path, label: f.path, count: f.count },
      children: () => {
        const known = this.lines.get(f.path);
        if (!known) return [];
        const lines: TreeItem<RowValue>[] = known.matches.map((m) => ({ key: lineKey(f.path, m.line), value: { path: f.path, line: m.line, label: m.text, ranges: m.ranges ?? [] } }));
        if (known.more > 0) lines.push({ key: moreKey(f.path), value: { path: f.path, label: "", more: known.more } });
        return lines;
      },
    }));
  }

  /** The row of `key`, if visible. */
  row(key: string): SearchRow | undefined {
    return this.rows().find((r) => r.key === key);
  }
}
