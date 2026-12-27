// Walks of the Markdown tree (state/markdownNodes.ts) for the tests: every inline node of a
// tree, whatever holds it, and the texts, links and images among them.

import type { MdBlock, MdInline } from "../src/state/markdown";

/** Every inline of a tree, depth first, in reading order: paragraphs, headings, cells, summaries and what nests them. */
export function inlinesOf(blocks: readonly MdBlock[]): MdInline[] {
  const out: MdInline[] = [];
  const inline = (n: MdInline) => {
    out.push(n);
    if ("children" in n) n.children.forEach(inline);
  };
  const block = (b: MdBlock) => {
    if (b.t === "p" || b.t === "heading") b.children.forEach(inline);
    else if (b.t === "list") b.items.forEach((item) => { item.blocks.forEach(block); });
    else if (b.t === "table") [b.head, ...b.rows].forEach((row) => { row.forEach((cell) => { cell.forEach(inline); }); });
    else if (b.t === "quote" || b.t === "div" || b.t === "alert" || b.t === "details") {
      if (b.t === "details") b.summary.forEach(inline);
      b.children.forEach(block);
    }
  };
  blocks.forEach(block);
  return out;
}

/** The text a tree shows, its code included. */
export const shownText = (blocks: readonly MdBlock[]): string =>
  inlinesOf(blocks).map((n) => (n.t === "text" || n.t === "code" ? n.value : "")).join("");

type Link = Extract<MdInline, { t: "link" }>;
/** The links of a tree, as kind and address. */
export const linksOf = (blocks: readonly MdBlock[]): Pick<Link, "kind" | "href">[] =>
  inlinesOf(blocks).flatMap((n) => (n.t === "link" ? [{ kind: n.kind, href: n.href }] : []));

export type Image = Extract<MdInline, { t: "picture" | "image" | "fileImage" | "webImage" }>;
/** The image nodes of a tree, loaded or not. */
export const imagesOf = (blocks: readonly MdBlock[]): Image[] =>
  inlinesOf(blocks).filter((n): n is Image => n.t === "picture" || n.t === "image" || n.t === "fileImage" || n.t === "webImage");

/** The deepest nesting of blocks in a tree: 1 for a paragraph at the top. */
export function blockDepth(blocks: readonly MdBlock[]): number {
  let deepest = 0;
  for (const b of blocks) {
    let inner = 0;
    if (b.t === "list") inner = Math.max(0, ...b.items.map((item) => blockDepth(item.blocks)));
    else if (b.t === "quote" || b.t === "div" || b.t === "alert" || b.t === "details") inner = blockDepth(b.children);
    deepest = Math.max(deepest, 1 + inner);
  }
  return deepest;
}
