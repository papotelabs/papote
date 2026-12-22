// The Explorer's display options (the cog of its header): whether the tree lists the ignored
// entries (excluded by a glob or a .gitignore, drawn dimmed) and the hidden ones (a name starting
// with a dot). Both are on at first, as the tree always listed everything; the choice is kept in
// the view's store (`viewState`) like the Wrap lines choice (editorExtensions.ts).

import { viewState } from "@papote/plugin/view";
import type { Entry } from "../shared/types.ts";

/** The store's key of the choices. */
export const TREE_OPTIONS_KEY = "files.tree.options";

/** What the tree lists. */
export interface TreeFilter {
  showIgnored: boolean;
  showHidden: boolean;
}

/** Whether the tree lists `entry` under `filter`. */
export function entryShown(entry: Entry, filter: TreeFilter): boolean {
  if (!filter.showIgnored && entry.excluded !== undefined) return false;
  return filter.showHidden || !entry.name.startsWith(".");
}

/** The choices kept, read leniently: what is not a boolean stays on. */
export function readFilter(kept: unknown): TreeFilter {
  const v = typeof kept === "object" && kept !== null ? (kept as Record<string, unknown>) : {};
  return { showIgnored: v.showIgnored !== false, showHidden: v.showHidden !== false };
}

/** The tree's choices, remembered across views. */
export class TreeOptions {
  /** Read by each tree at every listing: changed in place by `set` and `restore`. */
  readonly filter: TreeFilter = { showIgnored: true, showHidden: true };
  private choices = 0;
  private readonly changed: () => void;

  /** `changed` is called when the choices change: the tree shown is drawn again. */
  constructor(changed: () => void) {
    this.changed = changed;
  }

  /** Reads the remembered choices once, at the start; a choice made meanwhile wins. */
  async restore(): Promise<void> {
    const before = this.choices;
    try {
      const kept = await viewState.get(TREE_OPTIONS_KEY);
      if (kept === undefined || before !== this.choices) return;
      Object.assign(this.filter, readFilter(kept));
      this.changed();
    } catch (e) {
      // Without a store the choices live as long as the view.
      console.warn("files: the tree options were not read", e);
    }
  }

  /** The person turns one choice on or off: the tree follows and the choice is remembered. */
  set(key: keyof TreeFilter, on: boolean): void {
    if (this.filter[key] === on) return;
    this.choices++;
    this.filter[key] = on;
    viewState.set(TREE_OPTIONS_KEY, { ...this.filter }).catch((e: unknown) => { console.warn("files: the tree options were not kept", e); });
    this.changed();
  }
}
