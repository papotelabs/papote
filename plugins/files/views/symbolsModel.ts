// The symbols, the view's side: the open file's, as the editor's `symbols` event gives them (the
// Outline side lists them as a tree and follows the cursor), and the workspace's, as Files'
// `symbols.search` answers them (Ctrl T, and `#` in Ctrl P). What the events and the backend send is
// read leniently: an item that is not one is left out, never thrown. Pure: no worker.

import type { SymbolKind } from "@papote/plugin";
import { TreeRows, type TreeItem } from "@papote/plugin/view";

/** The icon of each kind, among the shell's own (the badge of the editor's strip is its letter). */
export const KIND_ICON: Record<SymbolKind, string> = {
  file: "file", module: "package", namespace: "package", package: "package", class: "square", method: "zap", property: "tag",
  field: "tag", constructor: "zap", enum: "list-tree", interface: "puzzle", function: "zap", variable: "circle", constant: "circle",
  string: "type", number: "circle", boolean: "circle", array: "list-tree", object: "square", key: "tag", null: "circle",
  enumMember: "tag", struct: "square", event: "bell", operator: "zap", typeParameter: "type",
};

const isKind = (v: unknown): v is SymbolKind => typeof v === "string" && Object.hasOwn(KIND_ICON, v);

/** The most symbols read from one event, and the deepest nesting. */
const MAX_SYMBOLS = 5000;
const MAX_DEPTH = 24;

/** A symbol of the open file, as the Outline lists it. */
export interface SymbolNode {
  /** Names it by its path of names (and which of equal names it is): kept across edits. */
  key: string;
  name: string;
  kind: SymbolKind;
  detail?: string;
  /** Where its name is (1-based line, 0-based column): where a click goes. */
  line: number;
  col: number;
  /** Its extent. */
  from: Pos;
  to: Pos;
  children: SymbolNode[];
}

interface Pos {
  line: number;
  col: number;
}

const isRecord = (v: unknown): v is Record<string, unknown> => typeof v === "object" && v !== null;

function posOf(v: unknown): Pos | null {
  if (!isRecord(v)) return null;
  const { line, col } = v;
  return typeof line === "number" && Number.isInteger(line) && line >= 1 && typeof col === "number" && Number.isInteger(col) && col >= 0 ? { line, col } : null;
}

function nodesOf(items: unknown, parent: string, depth: number, budget: { left: number }): SymbolNode[] {
  if (!Array.isArray(items) || depth > MAX_DEPTH) return [];
  const seen = new Map<string, number>();
  return items.flatMap((item: unknown): SymbolNode[] => {
    if (!isRecord(item) || budget.left <= 0 || typeof item.name !== "string" || item.name === "" || !isKind(item.kind) || !isRecord(item.range)) return [];
    const from = posOf(item.range.from);
    const to = posOf(item.range.to);
    if (!from || !to) return [];
    const name = isRecord(item.selection) ? posOf(item.selection.from) ?? from : from;
    budget.left -= 1;
    const n = (seen.get(item.name) ?? 0) + 1;
    seen.set(item.name, n);
    const key = `${parent}/${item.name}#${n}`;
    return [{
      key,
      name: item.name,
      kind: item.kind,
      ...(typeof item.detail === "string" && item.detail !== "" ? { detail: item.detail } : {}),
      line: name.line,
      col: name.col,
      from,
      to,
      children: nodesOf(item.children, key, depth + 1, budget),
    }];
  });
}

/** The `symbols` event's payload, read; null when it is not one. */
export function readSymbols(payload: unknown): SymbolNode[] | null {
  if (!isRecord(payload) || !Array.isArray(payload.items)) return null;
  return nodesOf(payload.items, "", 0, { left: MAX_SYMBOLS });
}

const before = (a: Pos, b: Pos) => a.line < b.line || (a.line === b.line && a.col <= b.col);

/** The chain of symbols holding the position, outermost first (the narrowest sibling at each depth). */
export function pathAt(nodes: readonly SymbolNode[], line: number, col: number): SymbolNode[] {
  const at = { line, col };
  const chain: SymbolNode[] = [];
  let level = nodes;
  for (;;) {
    let best: SymbolNode | null = null;
    for (const n of level) {
      if (!before(n.from, at) || !before(at, n.to)) continue;
      // Siblings seldom overlap; when they do, the one inside the other is the narrower.
      if (best === null || (before(best.from, n.from) && before(n.to, best.to))) best = n;
    }
    if (!best) return chain;
    chain.push(best);
    level = best.children;
  }
}

/** One visible row of the Outline. */
export interface OutlineRow {
  key: string;
  depth: number;
  expanded: boolean;
  expandable: boolean;
  node: SymbolNode;
}

/** The open file's symbols as a tree; every node is open until the person closes it, and stays so across edits. */
export class Outline {
  private roots: SymbolNode[] = [];
  private readonly closed = new Set<string>();
  private readonly model = new TreeRows<SymbolNode>(() => this.items(this.roots));
  private flat: OutlineRow[] | null = null;

  /** New symbols (an empty list when the file has none). */
  set(nodes: readonly SymbolNode[]): void {
    this.roots = [...nodes];
    this.model.closeAll();
    const open = (list: readonly SymbolNode[]) => {
      for (const n of list) {
        if (n.children.length && !this.closed.has(n.key)) this.model.setOpen(n.key, true);
        open(n.children);
      }
    };
    open(this.roots);
    this.flat = null;
  }

  /** Symbols in all. */
  get count(): number {
    const walk = (list: readonly SymbolNode[]): number => list.reduce((n, s) => n + 1 + walk(s.children), 0);
    return walk(this.roots);
  }

  /** Opens or closes a node, and remembers it for the next symbols. */
  setOpen(key: string, open: boolean): void {
    if (open) this.closed.delete(key);
    else this.closed.add(key);
    this.model.setOpen(key, open);
    this.flat = null;
  }

  rows(): readonly OutlineRow[] {
    this.flat ??= this.model.rows().map((r) => ({ key: r.key, depth: r.depth, expanded: r.expanded, expandable: r.expandable, node: r.value }));
    return this.flat;
  }

  row(key: string): OutlineRow | undefined {
    return this.rows().find((r) => r.key === key);
  }

  /**
   * The row the cursor is on: the innermost symbol holding it, or its nearest ancestor that is
   * visible (a closed parent stands for what it hides). Null outside every symbol.
   */
  keyAt(line: number, col: number): string | null {
    const chain = pathAt(this.roots, line, col);
    for (let i = chain.length - 1; i >= 0; i--) {
      const n = chain[i];
      if (n && this.model.row(n.key)) return n.key;
    }
    return null;
  }

  private items(list: readonly SymbolNode[]): TreeItem<SymbolNode>[] {
    return list.map((n) => (n.children.length ? { key: n.key, value: n, children: () => this.items(n.children) } : { key: n.key, value: n }));
  }
}

/** A symbol of the workspace, as `symbols.search` answers it. */
export interface WorkspaceHit {
  name: string;
  kind: SymbolKind;
  path: string;
  /** 1-based. */
  line: number;
  /** 0-based, UTF-16. */
  col?: number;
  container?: string;
}

/** The `symbols.search` answer's items, read; null when it is not `{ items: [...] }`. A bad item is left out. */
export function readWorkspaceSymbols(answer: unknown): WorkspaceHit[] | null {
  if (!isRecord(answer) || !Array.isArray(answer.items)) return null;
  return answer.items.flatMap((i: unknown): WorkspaceHit[] => {
    if (!isRecord(i) || typeof i.name !== "string" || i.name === "" || !isKind(i.kind) || typeof i.path !== "string" || i.path === "") return [];
    if (typeof i.line !== "number" || !Number.isInteger(i.line) || i.line < 1) return [];
    return [{
      name: i.name,
      kind: i.kind,
      path: i.path,
      line: i.line,
      ...(typeof i.col === "number" && Number.isInteger(i.col) && i.col >= 0 ? { col: i.col } : {}),
      ...(typeof i.container === "string" && i.container !== "" ? { container: i.container } : {}),
    }];
  });
}
