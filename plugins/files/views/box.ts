// The file pane pads its messages off the edges (the boxes that hold one child are the SDK's
// `Region`).

import { el, type ElementNode } from "@papote/plugin/view";
import { EDGE } from "./inset.ts";

/** A message of the body (not the editor nor the Markdown, which run to the edges), padded off them. */
export function edged(node: ElementNode): ElementNode {
  return el("ui-stack", { ...EDGE }, [node]);
}
