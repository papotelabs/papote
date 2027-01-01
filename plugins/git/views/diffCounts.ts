// A file's +/− in the Git tab's header (`ui-page-meta`), kept so that a change of the whitespace
// option replaces them in place: "Counting the changes…" while git counts them again, then the new
// counts, the diff having redrawn under the option at once (QA: the counts and the diff of the
// option before stayed for seconds under the new option's label).

import { el, insert, remove, setProp, type DiffLayout, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import type { FileDiff } from "../shared/types.ts";
import { layoutOf, repress, whitespaceOf } from "./diffControls.ts";
import type { WhitespaceName } from "./model.ts";
import type { Words } from "./strings.ts";

/** The +/− of a file read: none for a binary file or no line changed. */
export function countFacts(w: Words, f: FileDiff): ElementNode[] {
  const out: ElementNode[] = [];
  if (!f.binary && f.added > 0) out.push(el("ui-text", { tone: "success" }, [w.t("added", { count: f.added })]));
  if (!f.binary && f.removed > 0) out.push(el("ui-text", { tone: "danger" }, [w.t("removed", { count: f.removed })]));
  return out;
}

/** A child of `parent` with the tag `tag`, if it has one. */
function childOf<T extends "ui-page-meta" | "ui-page-toolbar" | "ui-select">(parent: ElementNode | null, tag: T): ElementNode<T> | null {
  const found = parent?.children.find((c) => c.kind === "element" && c.tag === tag);
  return found?.kind === "element" ? (found as ElementNode<T>) : null;
}

/**
 * The counts drawn first in a header's facts line, and the header's whitespace choice (its
 * `ui-select`, or at compact size the ⋯ menu's pressed entry), which a choice made over a diff
 * drawn changes in place, the page not being drawn again.
 */
export class CountsSlot {
  private head: ElementNode<"ui-page-header"> | null = null;
  private meta: ElementNode | null = null;
  private count = 0;

  /** The header drawn: its facts line (none when it has no facts), whose first `count` nodes are the counts. */
  placed(head: ElementNode<"ui-page-header">, count: number): void {
    this.head = head;
    this.meta = childOf(head, "ui-page-meta");
    this.count = count;
  }

  /** The page is drawn again: the header is gone. */
  forget(): void {
    this.head = null;
    this.meta = null;
    this.count = 0;
  }

  /** The records that show `option` as the one chosen: the select's value, the menu's pressed entry. */
  chose(option: WhitespaceName): MutationRecord[] {
    const select = childOf(childOf(this.head, "ui-page-toolbar"), "ui-select");
    const out: MutationRecord[] = select === null ? [] : [setProp(select, "value", option)];
    return [...out, ...repress(this.head, whitespaceOf, option)];
  }

  /** The records that press `layout` among the ⋯ menu's layouts, when the header has them. */
  laidOut(layout: DiffLayout): MutationRecord[] {
    return repress(this.head, layoutOf, layout);
  }

  /** Whether `nodes` can replace the counts where they are: a header with no facts line has no place for them. */
  fits(nodes: readonly ElementNode[]): boolean {
    return this.meta !== null || nodes.length === 0;
  }

  /** The records that put `nodes` in the counts' place. */
  replace(nodes: readonly ElementNode[]): MutationRecord[] {
    const meta = this.meta;
    if (meta === null) return [];
    const out: MutationRecord[] = [];
    for (let i = this.count - 1; i >= 0; i -= 1) out.push(remove(meta, i));
    nodes.forEach((n, i) => out.push(insert(meta, i, n)));
    this.count = nodes.length;
    return out;
  }

  /** The sign that the counts are being read again. */
  static counting(w: Words): ElementNode {
    return el("ui-text", { emphasis: "low" }, [w.t("counting")]);
  }
}
