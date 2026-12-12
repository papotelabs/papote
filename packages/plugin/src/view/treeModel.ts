// The model behind a virtual `ui-tree`: the visible rows flattened, top to bottom, from a tree whose
// closed folders cost nothing. Pure: no worker, no calls. The view keeps what it lists (a folder's
// entries, a search's lines) and hands `TreeRows` the roots; it serves the rows to the shell with
// `virtualRows`.

/** A node of the tree the view holds. */
export interface TreeItem<T> {
  /** Identifies the row; unique in the tree. */
  key: string;
  /** What the row draws. */
  value: T;
  /**
   * The node's children, asked only while it is open. Present (even answering none) the node can be
   * opened; left out, it is a leaf.
   */
  children?: () => readonly TreeItem<T>[];
}

/** One visible row. */
export interface TreeRow<T> {
  key: string;
  value: T;
  /** 0 for a root. */
  depth: number;
  /** Open, and shows its children. */
  expanded: boolean;
  /** Can be opened. */
  expandable: boolean;
}

/** The visible rows of `roots`, a node's children following it when `isOpen(key)`. */
export function flattenTree<T>(roots: readonly TreeItem<T>[], isOpen: (key: string) => boolean): TreeRow<T>[] {
  const out: TreeRow<T>[] = [];
  const walk = (items: readonly TreeItem<T>[], depth: number) => {
    for (const item of items) {
      const expandable = item.children !== undefined;
      const expanded = expandable && isOpen(item.key);
      out.push({ key: item.key, value: item.value, depth, expanded, expandable });
      if (expanded && item.children) walk(item.children(), depth + 1);
    }
  };
  walk(roots, 0);
  return out;
}

/** Which nodes are open and the flattened rows, kept until something changes. */
export class TreeRows<T> {
  private readonly open = new Set<string>();
  private flat: TreeRow<T>[] | null = null;
  private readonly roots: () => readonly TreeItem<T>[];

  /** `roots` is asked each time the rows are rebuilt (after `invalidate`, `setOpen`, `closeAll`). */
  constructor(roots: () => readonly TreeItem<T>[]) {
    this.roots = roots;
  }

  /** What the tree shows changed (an entry listed, a new search): the rows are built again on next use. */
  invalidate(): void {
    this.flat = null;
  }

  isOpen(key: string): boolean {
    return this.open.has(key);
  }

  /** Opens or closes a node; its children show once the tree lists them. */
  setOpen(key: string, open: boolean): void {
    if (open) this.open.add(key);
    else this.open.delete(key);
    this.flat = null;
  }

  /** Closes every node. */
  closeAll(): void {
    this.open.clear();
    this.flat = null;
  }

  /** The visible rows, top to bottom. */
  rows(): readonly TreeRow<T>[] {
    this.flat ??= flattenTree(this.roots(), (key) => this.open.has(key));
    return this.flat;
  }

  /** The index of the row `key`, or -1 when it is not visible. */
  indexOf(key: string): number {
    return this.rows().findIndex((r) => r.key === key);
  }

  /** The row of `key`, if visible. */
  row(key: string): TreeRow<T> | undefined {
    return this.rows().find((r) => r.key === key);
  }
}
