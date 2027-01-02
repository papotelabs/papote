// The left side of the Files tab (tab.ts): the tabs Explorer and Search, and the box showing the
// one picked.

import { el, insert, remove, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { Explorer } from "./explorer.ts";
import type { SearchSide } from "./searchSide.ts";
import type { Strings } from "./strings.ts";

export type Side = "explorer" | "search";

/** The side a tab key names; an unknown key is the explorer. */
function sideKey(key: string): Side {
  return key === "search" ? key : "explorer";
}

/** The two sides, each mounted and unmounted as it is shown. */
export interface Sides {
  explorer: Explorer;
  search: SearchSide;
}

export class SideTabs {
  /** The tab strip, placed by the tab. */
  readonly tabs: ElementNode<"ui-tabs">;
  /** The box holding the side shown. */
  readonly box: ElementNode<"ui-stack">;
  private side: Side = "explorer";
  private readonly explorerTab: ElementNode<"ui-tab">;
  private readonly searchTab: ElementNode<"ui-tab">;

  private readonly words: () => Strings;
  private readonly sides: Sides;
  /** Told the side shown after each change (the tab keeps it, views/kept.ts). */
  private readonly changed: (side: Side) => void;
  /** Whether `start` put a side in the box. */
  private started = false;

  constructor(words: () => Strings, sides: Sides, changed: (side: Side) => void = () => undefined) {
    this.words = words;
    this.sides = sides;
    this.changed = changed;
    const s = words();
    this.explorerTab = el("ui-tab", { key: "explorer", label: s.t("explorer"), icon: "folder", current: true });
    this.searchTab = el("ui-tab", { key: "search", label: s.t("search"), icon: "search", current: false });
    this.tabs = el("ui-tabs", { label: s.t("sideLabel") }, [this.explorerTab, this.searchTab], {
      select: ({ key }) => this.show(sideKey(key)),
    });
    // No gap: the side's own header sits right under the tabs. Empty until `start` fills it.
    this.box = el("ui-stack", { gap: 0 }, []);
  }

  /**
   * The records that put the side `first` (the one kept, or the Explorer) in the box, once the
   * page holding it is in the shell: sent in the page's own batch, so no other side shows first.
   */
  start(first: Side): MutationRecord[] {
    if (this.started) return [];
    this.started = true;
    this.side = first;
    return [insert(this.box, 0, this.sideOf(first).mount()), ...this.tabProps()];
  }

  /**
   * The tabs' words and which is current, set on the same nodes: a tab taken out and put back
   * would lose the keyboard focus the person had on it.
   */
  private tabProps(): MutationRecord[] {
    const s = this.words();
    return [
      setProp(this.explorerTab, "label", s.t("explorer")),
      setProp(this.explorerTab, "current", this.side === "explorer"),
      setProp(this.searchTab, "label", s.t("search")),
      setProp(this.searchTab, "current", this.side === "search"),
    ];
  }

  /** The side shown (or drawn first, before `start`). */
  get current(): Side {
    return this.side;
  }

  /** The records for new words: the strip's label and each tab's. */
  relabelRecords(): MutationRecord[] {
    return [setProp(this.tabs, "label", this.words().t("sideLabel")), ...this.tabProps()];
  }

  private sideOf(which: Side): Explorer | SearchSide {
    return which === "search" ? this.sides.search : this.sides.explorer;
  }

  /**
   * Shows one side in place of the one shown. The side taken out stops sending records (the shell no
   * longer holds its nodes); the side shown builds a new node from what it kept, as a removed node
   * cannot be inserted again. `focus` (Ctrl ⇧ F, an address's `search`) puts the keyboard focus in
   * the search field, shown already or not; a tab picked in the strip leaves the focus where it is.
   */
  show(next: Side, focus = false): void {
    if (focus && next === "search") this.sides.search.focusField();
    if (!this.started) {
      // Before the page is drawn: the side is the one `start` draws first.
      this.side = next;
      return;
    }
    if (next === this.side) return;
    const previous = this.side;
    this.side = next;
    const gone = this.sideOf(previous);
    const shown = this.sideOf(next);
    const out = remove(this.box, 0);
    gone.unmount();
    send(out, insert(this.box, 0, shown.mount()), ...this.tabProps());
    this.changed(next);
  }
}
