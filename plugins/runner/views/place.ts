// A place in the tab's tree that holds one node at a time, replaced only when what it shows
// changed: the caller names that by a signature, so a read of the list that changed nothing
// sends nothing, and a dialog or a form already drawn is not drawn again.

import { insert, remove, send, type ElementNode } from "@papote/plugin/view";

export class Place {
  readonly node: ElementNode;
  private sig: string | null = null;
  private holds = false;

  constructor(node: ElementNode) {
    this.node = node;
  }

  /** Shows what `build` makes, unless `sig` is what it shows already; null shows nothing. */
  set(sig: string, build: () => ElementNode | null): void {
    if (sig === this.sig) return;
    this.sig = sig;
    const records = this.holds ? [remove(this.node, 0)] : [];
    const next = build();
    this.holds = next !== null;
    if (next) records.push(insert(this.node, 0, next));
    if (records.length > 0) send(...records);
  }
}
