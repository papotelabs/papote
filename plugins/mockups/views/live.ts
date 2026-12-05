// A `ui` mockup drawn live, with Papote's own components (wiki: Mockups plugin › The tab). The tree
// was read by `parseUi` (shared/format.ts): only the components and props a mockup may use are
// there, with plain values, and every required prop filled. What is left here is what the shell
// needs that a mockup does not say: a key for each tab and rail item, and a link that goes nowhere.
// No handler is attached: fields take typing (the shell owns their value), buttons do nothing.

import { el, type Child, type ElementNode, type Tag } from "@papote/plugin/view";
import type { UiElement, UiNode } from "../shared/format.ts";

function child(node: UiNode, index: number, parent: string): Child {
  return typeof node === "string" ? node : liveElement(node, index, parent);
}

export function liveElement(node: UiElement, index = 0, parent = ""): ElementNode {
  const props: Record<string, unknown> = { ...node.props };
  if ((node.tag === "ui-tab" || node.tag === "ui-rail-item") && typeof props.key !== "string") props.key = `${parent}-${index}`;
  if (node.tag === "ui-link") props.href = "#";
  const children = node.children.map((c, i) => child(c, i, `${parent}${node.tag}${index}`));
  return el(node.tag as Tag, props as never, children);
}
