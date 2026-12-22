// The Explorer's rows (explorer.ts): the `ui-list-item` of one visible row of the tree.

import { el, type ElementNode } from "@papote/plugin/view";
import { iconOf } from "./address.ts";
import { rowLook, type Decorations } from "./decorations.ts";
import { fileMenuContext } from "./headMenu.ts";
import type { Strings } from "./strings.ts";
import type { Row } from "./tree.ts";

/** What a row draws besides the tree's own data. */
export interface RowContext {
  s: Strings;
  /** Files with unsaved edits. */
  dirty: ReadonlySet<string>;
  decorations: Decorations;
  /** Files' own clipboard holds something: the row's menu offers Paste. */
  canPaste: boolean;
}

/** The node of row `r`, the `index`th of the tree. */
export function rowNode(r: Row, index: number, c: RowContext): ElementNode<"ui-list-item"> {
  const s = c.s;
  if (r.more !== undefined) return el("ui-list-item", { index, key: r.key, depth: r.depth, label: s.plural("more", r.more), dim: true });
  const unsaved = !r.dir && c.dirty.has(r.key);
  const look = rowLook(c.decorations.map, c.decorations.rolled, r.key, r.dir, s.t("containsChanges"));
  return el(
    "ui-list-item",
    {
      index,
      key: r.key,
      depth: r.depth,
      label: r.name,
      icon: iconOf(r.key, r.dir),
      menuContext: { ...fileMenuContext(r.key), name: r.name, dir: r.dir, paste: c.canPaste },
      ...(r.dir ? { expandable: true, expanded: r.expanded } : {}),
      ...(r.dim ? { dim: true } : {}),
      ...look,
    },
    unsaved ? [el("ui-badge", { tone: "warning" }, [s.t("unsaved")])] : [],
  );
}
