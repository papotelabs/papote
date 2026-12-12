// A `ui` mockup drawn live, with Papote's own components (wiki: Mockups plugin › The tab). The tree
// was read by `parseUi` (shared/format.ts): only the components and props a mockup may use are
// there, with plain values, and every required prop filled. What is left here is what the shell
// needs that a mockup does not say: a key for each tab and rail item, a link that goes nowhere, and
// a Markdown text whose links are only text. No handler is attached: fields take typing (the shell
// owns their value), buttons do nothing.

import { el, type Child, type ElementNode, type Tag } from "@papote/plugin/view";
import type { UiElement, UiNode } from "../shared/format.ts";

/**
 * Markdown with nothing left that the shell would draw as a link, so a mockup's text cannot send
 * the person anywhere: `[` is escaped (no inline, reference or image link, no `[[…]]`), `<` too (no
 * autolink), and a bare address (`http://`, `https://`, `www.`, the only ones GitHub's autolinks
 * take) loses the form they need. One pass, linear in the text. Inside code an escape shows its backslash: a mockup's look, not its use.
 */
export function inertMarkdown(text: string): string {
  return text.replace(/[[<]|(https?):(?=\/\/)|(www)\./gi, (match, scheme: string | undefined, www: string | undefined) => {
    if (scheme !== undefined) return String.raw`${scheme}\:`;
    if (www !== undefined) return String.raw`${www}\.`;
    return `\\${match}`;
  });
}

function child(node: UiNode, index: number, parent: string): Child {
  return typeof node === "string" ? node : liveElement(node, index, parent);
}

export function liveElement(node: UiElement, index = 0, parent = ""): ElementNode {
  const props: Record<string, unknown> = { ...node.props };
  if ((node.tag === "ui-tab" || node.tag === "ui-rail-item") && typeof props.key !== "string") props.key = `${parent}-${index}`;
  if (node.tag === "ui-link") props.href = "#";
  if (node.tag === "ui-markdown" && typeof props.text === "string") props.text = inertMarkdown(props.text);
  const children = node.children.map((c, i) => child(c, i, `${parent}${node.tag}${index}`));
  return el(node.tag as Tag, props as never, children);
}
