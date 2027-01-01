// The Explorer's empty state (explorer.ts): while the workspace folder is listed and the tree has
// no row to show, "Nothing here yet." over the tree, with New file and New folder. Built afresh at
// each showing of the Explorer, as its other nodes are.

import { el, insert, remove, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { Strings } from "./strings.ts";

export class EmptyTree {
  /** Its box, placed over the tree: empty while the tree has rows. */
  readonly node: ElementNode<"ui-stack">;
  private shown: boolean;
  private readonly create: (folder: boolean) => void;

  /** `create`: New file (`false`) or New folder (`true`) in the workspace folder; `empty`: whether it shows now. */
  constructor(s: Strings, create: (folder: boolean) => void, empty: boolean) {
    this.create = create;
    this.shown = empty;
    this.node = el("ui-stack", { gap: 0 }, empty ? [this.build(s)] : []);
  }

  /** The records that show it (`empty`) or take it away; `relabel`: drawn again in new words when shown. */
  records(empty: boolean, s: Strings, relabel = false): MutationRecord[] {
    if (empty === this.shown && !(relabel && empty)) return [];
    const out = this.shown ? [remove(this.node, 0)] : [];
    this.shown = empty;
    if (empty) out.push(insert(this.node, 0, this.build(s)));
    return out;
  }

  private build(s: Strings): ElementNode<"ui-empty"> {
    const button = (folder: boolean) =>
      el("ui-button", { size: "small", emphasis: folder ? "low" : "high", icon: folder ? "folder-plus" : "file-plus" }, [s.t(folder ? "newFolderTitle" : "newFileTitle")], {
        press: () => { this.create(folder); },
      });
    return el("ui-empty", { icon: "folder", title: s.t("empty"), text: s.t("emptyHint"), compact: true }, [el("ui-row", { gap: 2 }, [button(false), button(true)])]);
  }
}
