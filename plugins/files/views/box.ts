// The file pane's boxes: each holds one child, replaced alone, so a change of one part of the
// pane never draws the others again (filePane.ts).

import { el, insert, remove, type ElementNode, type MutationRecord } from "@papote/plugin/view";
import { EDGE } from "./inset.ts";

/** A message of the body (not the editor nor the Markdown, which run to the edges), padded off them. */
export function edged(node: ElementNode): ElementNode {
  return el("ui-stack", { ...EDGE }, [node]);
}

/** A box whose one child is replaced. */
export class Box {
  readonly node: ElementNode<"ui-stack">;
  private filled = false;
  private key: readonly unknown[] | null = null;

  /** `inset`: the box pads its child off the edges; `events`: the stack's focus events. */
  constructor(inset: typeof EDGE | Record<string, never> = {}, events: { blur?: () => void } = {}) {
    this.node = el("ui-stack", { gap: 2, ...inset }, [], events);
  }

  fill(child: ElementNode | null): MutationRecord[] {
    this.key = null;
    const out: MutationRecord[] = this.filled ? [remove(this.node, 0)] : [];
    this.filled = child !== null;
    if (child) out.push(insert(this.node, 0, child));
    return out;
  }

  /** The child drawn last was changed in place to be the one `key` names: it stays, and the next `fillKeyed` compares with `key`. */
  rekey(key: readonly unknown[]): void {
    this.key = key;
  }

  /** `fill` unless the child drawn last was built for the same `key` (each item `===`): it stays, so its focus does. */
  fillKeyed(key: readonly unknown[], build: () => ElementNode | null): MutationRecord[] {
    if (this.key?.every((k, i) => k === key[i])) return [];
    const out = this.fill(build());
    this.key = key;
    return out;
  }
}
