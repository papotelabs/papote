// A place in the tab's tree that holds one node at a time, replaced only when what it shows
// changed: the caller names that by a signature, so a read of the list that changed nothing
// sends nothing, and a dialog or a form already drawn is not drawn again. The SDK's `Region`
// keeps the node and the signature; this sends what it answers.

import { Region, send, type ElementNode } from "@papote/plugin/view";

export class Place {
  readonly node: ElementNode;
  private readonly region: Region;

  constructor(node: ElementNode) {
    this.node = node;
    this.region = Region.over(node);
  }

  /** Shows what `build` makes, unless `sig` is what it shows already; null shows nothing. */
  set(sig: string, build: () => ElementNode | null): void {
    const records = this.region.show([sig], build);
    if (records.length > 0) send(...records);
  }
}
