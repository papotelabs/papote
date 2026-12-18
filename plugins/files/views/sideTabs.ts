// The left side of the Files tab (tab.ts): the tabs Explorer, Search, References and Outline,
// and the box showing the one picked.

import { el, insert, remove, send, setProp, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { Explorer } from "./explorer.ts";
import type { OutlineSide } from "./outlineSide.ts";
import type { ReferencesSide } from "./referencesSide.ts";
import type { SearchSide } from "./searchSide.ts";
import type { Strings } from "./strings.ts";

export type Side = "explorer" | "search" | "references" | "outline";

/** The side a tab key names; an unknown key is the explorer. */
function sideKey(key: string): Side {
  return key === "search" || key === "references" || key === "outline" ? key : "explorer";
}

/** The four sides, each mounted and unmounted as it is shown. */
export interface Sides {
  explorer: Explorer;
  search: SearchSide;
  references: ReferencesSide;
  outline: OutlineSide;
}

export class SideTabs {
  /** The tab strip, placed by the tab. */
  readonly tabs: ElementNode<"ui-tabs">;
  /** The box holding the side shown. */
  readonly box: ElementNode<"ui-stack">;
  private side: Side = "explorer";
  private readonly explorerTab: ElementNode<"ui-tab">;
  private readonly searchTab: ElementNode<"ui-tab">;
  private readonly referencesTab: ElementNode<"ui-tab">;
  private readonly outlineTab: ElementNode<"ui-tab">;

  private readonly words: () => Strings;
  private readonly sides: Sides;

  constructor(words: () => Strings, sides: Sides) {
    this.words = words;
    this.sides = sides;
    const s = words();
    this.explorerTab = el("ui-tab", { key: "explorer", label: s.t("explorer"), icon: "folder", current: true });
    this.searchTab = el("ui-tab", { key: "search", label: s.t("search"), icon: "search", current: false });
    this.referencesTab = el("ui-tab", { key: "references", label: s.t("references"), icon: "list-tree", current: false });
    this.outlineTab = el("ui-tab", { key: "outline", label: s.t("outline"), icon: "tag", current: false });
    this.tabs = el("ui-tabs", { label: s.t("sideLabel") }, [this.explorerTab, this.searchTab, this.referencesTab, this.outlineTab], {
      select: ({ key }) => this.show(sideKey(key)),
    });
    this.box = el("ui-stack", { gap: 1 }, [sides.explorer.mount()]);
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
      setProp(this.referencesTab, "label", s.t("references")),
      setProp(this.referencesTab, "current", this.side === "references"),
      setProp(this.outlineTab, "label", s.t("outline")),
      setProp(this.outlineTab, "current", this.side === "outline"),
    ];
  }

  /** The records for new words: the strip's label and each tab's. */
  relabelRecords(): MutationRecord[] {
    return [setProp(this.tabs, "label", this.words().t("sideLabel")), ...this.tabProps()];
  }

  private sideOf(which: Side): Explorer | SearchSide | ReferencesSide | OutlineSide {
    if (which === "search") return this.sides.search;
    if (which === "outline") return this.sides.outline;
    return which === "references" ? this.sides.references : this.sides.explorer;
  }

  /**
   * Shows one side in place of the one shown. The side taken out stops sending records (the shell no
   * longer holds its nodes); the side shown builds a new node from what it kept, as a removed node
   * cannot be inserted again.
   */
  show(next: Side): void {
    if (next === this.side) return;
    const previous = this.side;
    this.side = next;
    const gone = this.sideOf(previous);
    const shown = this.sideOf(next);
    const out = remove(this.box, 0);
    gone.unmount();
    send(out, insert(this.box, 0, shown.mount()), ...this.tabProps());
  }
}
