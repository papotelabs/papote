// Updating a drawn page in place. The tab polls every few seconds; replacing its tree each time
// would cost the shell a redraw and take the keyboard focus away from whatever the person is on.
// So a page is built once (`Drawn`) and each poll sends only what changed: the SDK's `LiveText` and
// `LiveProp` remember the value last sent and answer no record when it is the same, and `Holder`
// rebuilds one part only when its shape (a key) changes, such as the number of rows of a list.

import { Region, type ComponentProps, type Drawn, type MutationRecord } from "@papote/plugin/view";

export { LiveProp, LiveText, type Drawn } from "@papote/plugin/view";

/**
 * A box (`node`, a `ui-stack` without gap, to place anywhere) holding one drawn part:
 * `show(key, build, state)` updates the part while `key` stays the same, and builds it again
 * (removing the old one) when `key` changes. A new part is inserted, then updated with `state`
 * in the same batch, so `build` may leave its live texts empty. The SDK's `Region.showDrawn`.
 */
export class Holder<S> {
  private readonly region: Region;

  constructor(props?: ComponentProps["ui-stack"]) {
    this.region = new Region(props ?? { gap: 0 });
  }

  get node() {
    return this.region.node;
  }

  show(key: string, build: (state: S) => Drawn<S>, state: S): MutationRecord[] {
    return this.region.showDrawn([key], build, state);
  }
}
