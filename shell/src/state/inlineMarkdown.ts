// A short text a plugin or the core wrote (a setting's description, what a permission lets
// happen: "Runs `git` as you") read as inline Markdown: the safe nodes of markdown.ts's store
// policy (no HTML; links `https:` only, checked there), never an HTML string. Null when it holds
// nothing to draw but its words (no mark at all, or blocks other than paragraphs, or too long to
// parse here): the caller shows the text as it is.

import { renderableMarkdown, type MdInline } from "./markdown";
import { parsesInline } from "./markdownJob";

/** A character that can start inline Markdown, or an address an autolink takes. */
const MARK = /[`*_[\]<~\\]|https:\/\//;

export function inlineMarkdown(text: string): MdInline[] | null {
  if (!MARK.test(text) || !parsesInline(text)) return null;
  const blocks = renderableMarkdown(text);
  if (blocks.length === 0) return null;
  const out: MdInline[] = [];
  for (const block of blocks) {
    if (block.t !== "p") return null;
    if (out.length > 0) out.push({ t: "text", value: " " });
    out.push(...block.children);
  }
  return out;
}
