// Keyed partial redraw: a page is built once and each update sends only what changed, so the shell
// does not draw the page again and the person keeps the keyboard focus. One family of helpers:
//
// - `LiveText` / `LiveProp`: a text or a prop that sends a record only when its value changes.
// - `Region`: a box holding one child, replaced alone: always (`fill`), when a key changes (`show`),
//   or kept and updated in place while its key stays (`showDrawn`).
// - `refill`: the records that empty a parent and fill it again.

import type { ComponentProps, Tag } from "../components.js";
import type { MutationRecord, WireText } from "../protocol.js";
import { el, insert, remove, setProp, setText, text } from "./index.js";
import type { Child, ElementNode } from "./view.js";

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

  /** The records that show `value`: none when it is what the node shows. */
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
    this.last = JSON.stringify(node.props[name] ?? null);
  }

  /** The records that set the prop to `value` (`null` removes it): none when it already is. */
  set(value: ComponentProps[T][K] | null): MutationRecord[] {
    const json = JSON.stringify(value ?? null);
    if (json === this.last) return [];
    this.last = json;
    return [setProp(this.node, this.name, value)];
  }
}

/** Whether two keys are the same: each item `===`. */
function sameKey(a: readonly unknown[] | null, b: readonly unknown[]): boolean {
  return a !== null && a.length === b.length && a.every((k, i) => k === b[i]);
}

/**
 * A box (`node`, a `ui-stack`, to place anywhere) holding one child at a time. The child is
 * replaced alone, so a change of one part of a page never draws the others again.
 */
export class Region {
  readonly node: ElementNode<"ui-stack">;
  private filled = false;
  private key: readonly unknown[] | null = null;
  private drawn: Drawn<never> | null = null;

  /** `props`: the stack's (no gap unless given); `events`: its handlers (`blur`...). */
  constructor(props?: ComponentProps["ui-stack"], events: Parameters<typeof el<"ui-stack">>[3] = {}) {
    this.node = el("ui-stack", props ?? { gap: 0 }, [], events);
  }

  /** A region in a node the view already built (any container, empty of children): its child is the node's first. */
  static over(node: ElementNode): Region {
    return Object.assign(Object.create(Region.prototype) as Region, { node, filled: false, key: null, drawn: null });
  }

  /** Replaces the child with `child` (a string is a text); `null` leaves the box empty. The key is forgotten. */
  fill(child: Child | null): MutationRecord[] {
    this.key = null;
    this.drawn = null;
    const out: MutationRecord[] = this.filled ? [remove(this.node, 0)] : [];
    this.filled = child !== null;
    if (child !== null) out.push(insert(this.node, 0, typeof child === "string" || typeof child === "number" ? text(child) : child));
    return out;
  }

  /** The child drawn last was changed in place to be the one `key` names: it stays, and the next `show` compares with `key`. */
  rekey(key: readonly unknown[]): void {
    this.key = key;
  }

  /** `fill(build())` unless the child drawn last was built for the same `key`: it stays, so its focus does. */
  show(key: readonly unknown[], build: () => Child | null): MutationRecord[] {
    if (sameKey(this.key, key)) return [];
    const out = this.fill(build());
    this.key = key;
    return out;
  }

  /**
   * Keeps a {@link Drawn} part while `key` stays the same, updating it with `state`; builds it again
   * (removing the old one) when `key` changes. A new part is inserted, then updated with `state` in
   * the same batch, so `build` may leave its live texts empty.
   */
  showDrawn<S>(key: readonly unknown[], build: (state: S) => Drawn<S>, state: S): MutationRecord[] {
    const held = this.drawn as Drawn<S> | null;
    if (held && sameKey(this.key, key)) return held.update(state);
    const next = build(state);
    const out: MutationRecord[] = this.filled ? [remove(this.node, 0)] : [];
    out.push(insert(this.node, 0, next.node), ...next.update(state));
    this.filled = true;
    this.key = key;
    this.drawn = next;
    return out;
  }
}

/** The records that empty `parent` (it holds `count` children) and fill it with `nodes`. */
export function refill(parent: ElementNode, count: number, nodes: readonly Child[]): MutationRecord[] {
  const records: MutationRecord[] = [];
  for (let i = count - 1; i >= 0; i -= 1) records.push(remove(parent, i));
  nodes.forEach((n, i) => records.push(insert(parent, i, typeof n === "string" || typeof n === "number" ? text(n) : n)));
  return records;
}
