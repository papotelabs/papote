// The rendered Markdown document of the file pane (filePane.ts).

import { el, type ElementNode } from "@papote/plugin/view";
import { linkTarget } from "./markdown.ts";
import { isSent } from "./sent.ts";
import { renderedScroll, textKey, type ViewMemory } from "./viewState.ts";

/**
 * The rendered document of `path`, sent back to where it was last shown Rendered (viewState.ts).
 * `nextSeq` gives the `seq` of `scrollTo`, asked only when the document goes back; `link` gets a workspace path followed in the document.
 */
export function renderedNode(
  path: string,
  text: string,
  views: ViewMemory,
  nextSeq: () => number,
  link: (path: string, anchor?: string) => void,
): ElementNode<"ui-markdown"> {
  const key = textKey(text);
  const back = renderedScroll(views.get(path), key);
  // A text a reply was sent (sent.ts) has no path its relative links could resolve against.
  const place = isSent(path) ? {} : { path };
  return el("ui-markdown", { text, ...place, ...(back ? { scrollTo: { ...back, seq: nextSeq() } } : {}) }, [], {
    link: (payload) => {
      const target = linkTarget(payload);
      if (target.kind === "path") link(target.path, target.anchor);
    },
    scroll: (place) => views.renderedScrolled(path, key, place),
  });
}
