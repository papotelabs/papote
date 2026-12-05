// The Search side's results, kept by the view (wiki: Files plugin › Quick open and search):
// counts per file first, as the backend's `search.run` answers; a file's matching lines once it
// is opened (`search.file`). Flattened into rows for the virtual `ui-tree`. Pure: no worker.

import type { SearchCount, SearchLine } from "../shared/types.ts";

/** One visible row: a file (depth 0) or one of its lines (depth 1). */
export interface SearchRow {
  key: string;
  depth: 0 | 1;
  path: string;
  /** A line row's line. */
  line?: number;
  /** A file row's path, or a line row's text. */
  label: string;
  /** A file row's count of matching lines. */
  count?: number;
  expanded: boolean;
  /** The row standing for matches a file did not list. */
  more?: number;
}

/** The key of a line row: a NUL cannot be in a path. */
export const lineKey = (path: string, line: number) => `${path}\u0000${line}`;
const moreKey = (path: string) => `${path}\u0000more`;

export class SearchResults {
  private files: SearchCount[] = [];
  private readonly open = new Set<string>();
  private readonly lines = new Map<string, { matches: SearchLine[]; more: number }>();
  private flat: SearchRow[] | null = null;

  /** New counts: every file closed again, every line forgotten. */
  set(files: readonly SearchCount[]): void {
    this.files = [...files];
    this.open.clear();
    this.lines.clear();
    this.flat = null;
  }

  /** Whether a file's lines are known. */
  listed(path: string): boolean {
    return this.lines.has(path);
  }

  setLines(path: string, matches: readonly SearchLine[], more = 0): void {
    this.lines.set(path, { matches: [...matches], more });
    this.flat = null;
  }

  setOpen(path: string, open: boolean): void {
    if (open) this.open.add(path);
    else this.open.delete(path);
    this.flat = null;
  }

  rows(): readonly SearchRow[] {
    if (this.flat) return this.flat;
    const out: SearchRow[] = [];
    for (const f of this.files) {
      const expanded = this.open.has(f.path);
      out.push({ key: f.path, depth: 0, path: f.path, label: f.path, count: f.count, expanded });
      const known = this.lines.get(f.path);
      if (!expanded || !known) continue;
      for (const m of known.matches) out.push({ key: lineKey(f.path, m.line), depth: 1, path: f.path, line: m.line, label: m.text, expanded: false });
      if (known.more > 0) out.push({ key: moreKey(f.path), depth: 1, path: f.path, label: "", expanded: false, more: known.more });
    }
    this.flat = out;
    return out;
  }

  /** The row of `key`, if visible. */
  row(key: string): SearchRow | undefined {
    return this.rows().find((r) => r.key === key);
  }
}
