// Updating a drawn page in place. The tab polls every few seconds; replacing its tree each time
// would cost the shell a redraw and take the keyboard focus away from whatever the person is on.
// So a page is built once (`Drawn`) and each poll sends only what changed: `LiveText` and
// `LiveProp` remember the value last sent and answer no record when it is the same, and `Holder`
// rebuilds one part only when its shape (a key) changes, such as the number of rows of a list.

import { el, insert, remove, setProp, setText, text, type ElementNode, type MutationRecord, type Tag, type ComponentProps, type WireText } from "@papote/plugin/view";

/** A part of a page, built once, then updated with the records of what changed. */
export interface Drawn<S> {
  node: ElementNode;
  update(state: S): MutationRecord[];
}

/** A text node that sends `setText` only when its text changes. */
export class LiveText {
  readonly node: WireText;
  private last: string;

  constructor(value: string) {
    this.last = value;
    this.node = text(value);
  }

  set(value: string): MutationRecord[] {
    if (value === this.last) return [];
    this.last = value;
    return [setText(this.node, value)];
  }
}

/** One prop of a node that sends `setProp` only when its value changes (compared as JSON). */
export class LiveProp<T extends Tag, K extends keyof ComponentProps[T] & string> {
  readonly node: ElementNode<T>;
  readonly name: K;
  private last: string;

  constructor(node: ElementNode<T>, name: K) {
    this.node = node;
    this.name = name;
    this.last = JSON.stringify(node.props?.[name] ?? null);
  }

  set(value: ComponentProps[T][K] | null): MutationRecord[] {
    const json = JSON.stringify(value ?? null);
    if (json === this.last) return [];
    this.last = json;
    return [setProp(this.node, this.name, value)];
  }
}

/**
 * A box (`node`, a `ui-stack` without gap, to place anywhere) holding one drawn part:
 * `show(key, build, state)` updates the part while `key` stays the same, and builds it again
 * (removing the old one) when `key` changes. A new part is inserted, then updated with `state`
 * in the same batch, so `build` may leave its live texts empty.
 */
export class Holder<S> {
  readonly node: ElementNode<"ui-stack">;
  private key: string | null = null;
  private drawn: Drawn<S> | null = null;

  constructor(props: ComponentProps["ui-stack"] = { gap: 0 }) {
    this.node = el("ui-stack", props);
  }

  show(key: string, build: (state: S) => Drawn<S>, state: S): MutationRecord[] {
    if (this.drawn && key === this.key) return this.drawn.update(state);
    const next = build(state);
    const records: MutationRecord[] = [];
    if (this.drawn) records.push(remove(this.node, 0));
    // A part may be built with empty texts: its first update goes in the same batch.
    records.push(insert(this.node, 0, next.node), ...next.update(state));
    this.key = key;
    this.drawn = next;
    return records;
  }

}
