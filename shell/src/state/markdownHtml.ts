// The HTML a Markdown document may hold (`documentMarkdown`: a README in `ui-markdown`), turned
// into the same safe nodes as its Markdown (markdownNodes.ts). A store page and an agent's reply
// never come here: their HTML stays text. Nothing is given to the page as HTML: the tags are read
// by markdownHtmlTokens.ts and each allowed one becomes a typed node Solid draws.
//
// - Elements: div, p, h1-h6, br, hr, strong/b, em/i, del/s, code, a, img, ul/ol/li, blockquote,
//   sub, sup, kbd, details/summary, and table/thead/tbody/tfoot/tr/th/td (cells hold inline
//   content; spans are not read). Any other tag stays visible as its text.
// - Attributes: `align` (left, center, right) on div, p and h1-h6; `href` and `title` on a; `src`,
//   `alt`, `width` and `height` (plain numbers, capped) on img; `open` on details. No other.
// - `a href` passes the document's own link check and `img src` its image check (`HtmlEnv`), as a
//   Markdown link and image do: `javascript:` and `data:` never, an `https:` image a placeholder
//   to click, counted with the others. Where the view set `wikiLinks`, an `a` with a plugin's link
//   (`<a href="file:README.md">`) is a chip labelled with its words, as `[words](file:x)` is:
//   never inside another link, counted in the same MAX_WIKI_LINKS, never `javascript:`, `data:`,
//   `vbscript:`, `blob:` nor a `file://` address (those keep their words, as before).
// - The parser gives an HTML block, the Markdown after its blank line and the closing tag as
//   sibling nodes: one list of siblings is read as one run of tokens, so `<div align="center">`
//   holds the Markdown up to its `</div>`. A tag left open is closed at the end of its siblings
//   (the document, a quote, a list item); a closing tag of nothing open is dropped.
// - Elements nest to MAX_DEPTH, counted with the quotes and lists around them: one opened deeper
//   is dropped and its content stays, so thousands of unclosed tags leave the rest readable.

import type { Blockquote, Nodes } from "mdast";
import { htmlTokens } from "./markdownHtmlTokens";
import { MAX_COLUMNS, MAX_DEPTH, MAX_IMAGE_SIDE } from "./markdownNodes";
import type { MdAlertKind, MdBlock, MdHeadingLevel, MdInline, MdItem, MdTextAlign } from "./markdownNodes";

/** What the document's policy and markdown.ts lend the HTML: the same checks and the same Markdown. */
export interface HtmlEnv {
  /** The link a URL makes, or null: its words stay, without a link. */
  link: (url: string) => { kind: "external" | "local"; href: string } | null;
  /**
   * Where the view set `wikiLinks`: the chip a plugin's link (`file:README.md`) makes with `words`,
   * counted in the document's MAX_WIKI_LINKS (past it, its words); null when it is not a chip.
   */
  chip: (url: string, words: string) => MdInline | null;
  /** The node an image makes; `inLink`: among a link's words. */
  image: (url: string | undefined, alt: string, inLink: boolean) => MdInline | null;
  level: (depth: MdHeadingLevel) => MdHeadingLevel;
  /** A heading's anchor from its text, counted with the document's other headings. */
  slug: (text: string) => string;
  /** A Markdown block node, as markdown.ts makes it. */
  block: (node: Nodes, depth: number) => MdBlock[];
  /** A Markdown inline node, as markdown.ts makes it. */
  inline: (node: Nodes, depth: number, inLink: boolean) => MdInline[];
  /** A Markdown node's text. */
  text: (node: Nodes) => string;
  /** The `[[…]]` of the top-level texts turned into links, where the document draws them. */
  wiki: (nodes: MdInline[]) => MdInline[];
}

/** Most elements open at once, whatever they are; a tag opened past it is dropped (its content stays). */
export const MAX_OPEN = 48;

interface El {
  tag: string;
  attrs: ReadonlyMap<string, string>;
  children: Item[];
  /** Whether a block stands somewhere inside it: a block element, or a Markdown block. */
  blocks: boolean;
}
type Item = El | { text: string } | { md: Nodes };

const isEl = (item: Item): item is El => "tag" in item;

const VOID: ReadonlySet<string> = new Set(["br", "hr", "img"]);
const SECTIONS: ReadonlySet<string> = new Set(["thead", "tbody", "tfoot"]);
const CELLS: ReadonlySet<string> = new Set(["th", "td"]);
const BLOCK: ReadonlySet<string> = new Set([
  "div", "p", "h1", "h2", "h3", "h4", "h5", "h6", "hr", "ul", "ol", "li", "blockquote", "details", "summary", "table", "tr", ...SECTIONS, ...CELLS,
]);
const HEADING: ReadonlyMap<string, MdHeadingLevel> = new Map([["h1", 1], ["h2", 2], ["h3", 3], ["h4", 4], ["h5", 5], ["h6", 6]]);
/** The inline elements that only wrap their words, and the node each makes. */
const WRAPS: ReadonlyMap<string, "strong" | "em" | "del" | "sub" | "sup" | "kbd"> = new Map([
  ["strong", "strong"], ["b", "strong"], ["em", "em"], ["i", "em"], ["del", "del"], ["s", "del"], ["sub", "sub"], ["sup", "sup"], ["kbd", "kbd"],
]);
const ALIGN: ReadonlyMap<string, MdTextAlign> = new Map([["left", "start"], ["center", "center"], ["right", "end"]]);
const P: ReadonlySet<string> = new Set(["p"]);
const LI: ReadonlySet<string> = new Set(["li"]);
const LISTS: ReadonlySet<string> = new Set(["ul", "ol"]);
const TR: ReadonlySet<string> = new Set(["tr"]);
const TABLE: ReadonlySet<string> = new Set(["table"]);
const ROW: ReadonlySet<string> = new Set(["tr", "table"]);
const NONE: ReadonlySet<string> = new Set();
/** The parts that add no level of nesting to what is drawn: an item is its list's, a row and a cell their table's. */
const FREE: ReadonlySet<string> = new Set(["li", "tr", ...SECTIONS, ...CELLS]);

/** Closes the nearest open element named in `names` (and what is open inside it), looking no further than one of `stops`. */
function closeNearest(stack: El[], names: ReadonlySet<string>, stops: ReadonlySet<string>): void {
  for (let i = stack.length - 1; i >= 0; i--) {
    const tag = stack[i]?.tag ?? "";
    if (names.has(tag)) {
      stack.length = i;
      return;
    }
    if (stops.has(tag)) return;
  }
}

/** What opening `tag` closes first, as HTML's optional end tags: `<li>` the item before it, a block an open `<p>`. */
function closeImplied(stack: El[], tag: string): void {
  if (tag === "li") closeNearest(stack, LI, LISTS);
  else if (tag === "tr") closeNearest(stack, TR, TABLE);
  else if (CELLS.has(tag)) closeNearest(stack, CELLS, ROW);
  else if (SECTIONS.has(tag)) closeNearest(stack, SECTIONS, TABLE);
  if (BLOCK.has(tag)) closeNearest(stack, P, BLOCK);
}

/** Adds `value` to `items`, joined to a text before it. */
function addText(items: Item[], value: string): void {
  const last = items.at(-1);
  if (last !== undefined && "text" in last) last.text += value;
  else items.push({ text: value });
}

/**
 * The siblings `nodes` as one tree: the HTML nodes' tags open and close elements, and every other
 * node is a Markdown item of the element open where it stands. `flow`: the siblings are blocks.
 * `room`: how many levels of nesting are left under MAX_DEPTH; an element opened past it is
 * dropped and its content stays where it stands, so tags left open by the thousand nest no deeper
 * and what follows them is still drawn.
 */
function tree(nodes: readonly Nodes[], flow: boolean, room: number): Item[] {
  const root: Item[] = [];
  const stack: El[] = [];
  const here = () => stack.at(-1)?.children ?? root;
  /** A block now stands inside every open element; stops at the first that already knows. */
  const holdsBlock = () => {
    for (let i = stack.length - 1; i >= 0; i--) {
      const el = stack[i];
      if (el === undefined || el.blocks) return;
      el.blocks = true;
    }
  };
  /** Whether one more element may open: the levels in use, a list's items and a table's parts not counted. */
  const fits = (tag: string) => stack.length < MAX_OPEN && (FREE.has(tag) || stack.filter((el) => !FREE.has(el.tag)).length < room);
  for (const node of nodes) {
    if (node.type !== "html") {
      if (flow) holdsBlock();
      here().push({ md: node });
      continue;
    }
    for (const token of htmlTokens(node.value)) {
      if (token.k === "text") addText(here(), token.value);
      else if (token.k === "close") closeNearest(stack, new Set([token.tag]), NONE);
      else {
        closeImplied(stack, token.tag);
        const open = !VOID.has(token.tag);
        if (open && !fits(token.tag)) continue;
        if (BLOCK.has(token.tag)) holdsBlock();
        const el: El = { tag: token.tag, attrs: token.attrs, children: [], blocks: false };
        here().push(el);
        if (open) stack.push(el);
      }
    }
  }
  return root;
}

/** The text of `items` as written, for content too deep to draw. */
function itemsText(items: readonly Item[], env: HtmlEnv): string {
  let text = "";
  for (const item of items) {
    if (isEl(item)) text += itemsText(item.children, env);
    else text += "text" in item ? item.text : env.text(item.md);
  }
  return text;
}

/** The text of inline nodes as the reader sees it (a heading's anchor is made of it); a loop, so depth costs no stack. */
export function inlineText(nodes: readonly MdInline[]): string {
  let text = "";
  const stack: MdInline[] = [];
  /** Puts `children` on the stack last first, so popping reads them in order. */
  const push = (children: readonly MdInline[]) => {
    for (let i = children.length - 1; i >= 0; i--) {
      const child = children[i];
      if (child !== undefined) stack.push(child);
    }
  };
  push(nodes);
  while (stack.length > 0) {
    const n = stack.pop();
    if (n === undefined) break;
    if (n.t === "text" || n.t === "code") text += n.value;
    else if (n.t === "break") text += "\n";
    else if (n.t === "wiki") text += n.label ?? n.href;
    else if ("alt" in n) text += n.alt;
    else push(n.children);
  }
  return text;
}

/** Adds `node` to `out`, a text joined to the text before it. */
function pushInline(out: MdInline[], node: MdInline): void {
  const last = out.at(-1);
  if (node.t === "text" && last?.t === "text") last.value += node.value;
  else if (node.t !== "text" || node.value !== "") out.push(node);
}

/** A line break, unless `out` is empty or already ends with one: what stands around a block among words. */
function breakLine(out: MdInline[]): void {
  if (out.length > 0 && out.at(-1)?.t !== "break") out.push({ t: "break" });
}

/** `nodes` without the spaces and line breaks at their two ends, as a block's own line has none. */
function trimmed(nodes: MdInline[]): MdInline[] {
  const blank = (n: MdInline | undefined) => n !== undefined && (n.t === "break" || (n.t === "text" && n.value.trim() === ""));
  let from = 0;
  let to = nodes.length;
  while (from < to && blank(nodes[from])) from++;
  while (to > from && blank(nodes[to - 1])) to--;
  const out = nodes.slice(from, to);
  const first = out[0];
  if (first?.t === "text") out[0] = { t: "text", value: first.value.trimStart() };
  const last = out.at(-1);
  if (last?.t === "text") out[out.length - 1] = { t: "text", value: last.value.trimEnd() };
  return out;
}

/** The inline content of blocks standing where only words may (a table cell, a summary): each block on its own line. */
function flattened(blocks: readonly MdBlock[], out: MdInline[]): void {
  for (const b of blocks) {
    breakLine(out);
    if (b.t === "p" || b.t === "heading") for (const n of b.children) pushInline(out, n);
    else if (b.t === "pre") out.push({ t: "code", value: b.value });
    else if (b.t === "list") for (const item of b.items) flattened(item.blocks, out);
    else if (b.t === "table") for (const row of [b.head, ...b.rows]) for (const cell of row) for (const n of cell) pushInline(out, n);
    else if (b.t !== "hr") {
      if (b.t === "details") for (const n of b.summary) pushInline(out, n);
      flattened(b.children, out);
    }
  }
}

/** `width="120"` or `height="120px"` as a number of CSS pixels, at most MAX_IMAGE_SIDE; undefined for anything else (`50%`, `0`). */
function side(value: string | undefined): number | undefined {
  const digits = /^\s*(\d{1,5})(?:px)?\s*$/i.exec(value ?? "")?.[1];
  const n = digits === undefined ? 0 : Number(digits);
  return n >= 1 ? Math.min(n, MAX_IMAGE_SIDE) : undefined;
}

const alignOf = (el: El): MdTextAlign | undefined => ALIGN.get((el.attrs.get("align") ?? "").trim().toLowerCase());
const aligned = (el: El): { align?: MdTextAlign } => {
  const align = alignOf(el);
  return align === undefined ? {} : { align };
};

/** Turns one tree of items into nodes. `flowMd`: its Markdown items are blocks, else inline nodes. */
function converter(env: HtmlEnv, flowMd: boolean) {
  const isBlock = (item: Item): boolean => (isEl(item) ? BLOCK.has(item.tag) || item.blocks : flowMd && "md" in item);

  function image(el: El, inLink: boolean): MdInline[] {
    const shown = env.image(el.attrs.get("src"), el.attrs.get("alt") ?? "", inLink);
    if (shown === null) return [];
    if (shown.t !== "fileImage" && shown.t !== "webImage") return [shown];
    const width = side(el.attrs.get("width"));
    const height = side(el.attrs.get("height"));
    return [{ ...shown, ...(width === undefined ? {} : { width }), ...(height === undefined ? {} : { height }) }];
  }

  function link(el: El, depth: number, inLink: boolean): MdInline[] {
    const href = el.attrs.get("href");
    // Converted once, as a link's words: no chip, link or `[[…]]` inside, so none counts in MAX_WIKI_LINKS.
    const children = phrasing(el.children, depth + 1, true);
    // A plugin's link, never inside another link: a chip labelled with the words read (an image's alt
    // text, a break as a space). An image dropped with it was counted: a later one past MAX_IMAGES is a placeholder.
    const chip = inLink || href === undefined ? null : env.chip(href, inlineText(children).replace(/\s+/g, " "));
    if (chip !== null) return [chip];
    // No link inside a link, none without an address, none the policy refuses: its words stay.
    const kept = inLink || href === undefined ? null : env.link(href);
    if (kept === null || children.length === 0) return children;
    return [{ t: "link", kind: kept.kind, href: kept.href, title: el.attrs.get("title") ?? null, children }];
  }

  /** What an element makes among words. */
  function inlineOf(el: El, depth: number, inLink: boolean): MdInline[] {
    if (depth > MAX_DEPTH) return [{ t: "text", value: itemsText(el.children, env) }];
    if (el.tag === "br") return [{ t: "break" }];
    if (el.tag === "img") return image(el, inLink);
    if (el.tag === "a") return link(el, depth, inLink);
    if (el.tag === "code") return [{ t: "code", value: itemsText(el.children, env) }];
    const wrap = WRAPS.get(el.tag);
    const children = phrasing(el.children, depth + 1, inLink);
    if (wrap === undefined) return children;
    return children.length === 0 ? [] : [{ t: wrap, children }];
  }

  function phrasing(items: readonly Item[], depth: number, inLink: boolean): MdInline[] {
    const out: MdInline[] = [];
    for (const item of items) {
      if ("text" in item) pushInline(out, { t: "text", value: item.text });
      else if ("md" in item) {
        if (flowMd) flattened(env.block(item.md, depth), out);
        else for (const n of env.inline(item.md, depth, inLink)) pushInline(out, n);
      } else if (isBlock(item)) {
        // A block among words (a `<div>` in a heading, a `<p>` in a cell): its words, on their own line.
        breakLine(out);
        for (const n of inlineOf(item, depth, inLink)) pushInline(out, n);
        breakLine(out);
      } else for (const n of inlineOf(item, depth, inLink)) pushInline(out, n);
    }
    return inLink ? out : env.wiki(out);
  }

  function list(el: El, depth: number, inLink: boolean): MdBlock[] {
    const items: MdItem[] = [];
    /** What stands in the list outside any `<li>`: an item of its own. */
    let loose: Item[] = [];
    const add = (children: readonly Item[], always: boolean) => {
      const made = flow(children, depth + 1, inLink);
      if (always || made.length > 0) items.push({ checked: null, blocks: made });
    };
    for (const child of el.children) {
      if (!isEl(child) || child.tag !== "li") {
        loose.push(child);
        continue;
      }
      add(loose, false);
      loose = [];
      add(child.children, true);
    }
    add(loose, false);
    return items.length === 0 ? [] : [{ t: "list", ordered: el.tag === "ol", start: null, items }];
  }

  function details(el: El, depth: number, inLink: boolean): MdBlock[] {
    const summary = el.children.find((c): c is El => isEl(c) && c.tag === "summary");
    return [{
      t: "details",
      open: el.attrs.has("open"),
      summary: summary === undefined ? [] : trimmed(phrasing(summary.children, depth + 1, inLink)),
      children: flow(el.children.filter((c) => c !== summary), depth + 1, inLink),
    }];
  }

  /** A `<table>`'s rows, through its sections; what stands outside a cell is not read. */
  function table(el: El, depth: number, inLink: boolean): MdBlock[] {
    const rows: { head: boolean; cells: MdInline[][] }[] = [];
    const read = (items: readonly Item[], inHead: boolean) => {
      for (const item of items) {
        if (!isEl(item)) continue;
        if (SECTIONS.has(item.tag)) read(item.children, item.tag === "thead");
        if (item.tag !== "tr") continue;
        const cells = item.children.filter((c): c is El => isEl(c) && CELLS.has(c.tag)).slice(0, MAX_COLUMNS);
        rows.push({
          head: inHead || (cells.length > 0 && cells.every((c) => c.tag === "th")),
          cells: cells.map((c) => trimmed(phrasing(c.children, depth + 1, inLink))),
        });
      }
    };
    read(el.children, false);
    const columns = rows.reduce((most, row) => Math.max(most, row.cells.length), 0);
    if (columns === 0) return [];
    const padded = rows.map((row) => Array.from({ length: columns }, (_, i) => row.cells[i] ?? []));
    const headed = rows[0]?.head === true;
    return [{ t: "table", align: Array.from({ length: columns }, () => null), head: headed ? padded[0] ?? [] : [], rows: headed ? padded.slice(1) : padded }];
  }

  /** What an element makes among blocks. */
  function blockOf(el: El, depth: number, inLink: boolean): MdBlock[] {
    if (depth > MAX_DEPTH) {
      const value = itemsText(el.children, env);
      return value.trim() === "" ? [] : [{ t: "p", children: [{ t: "text", value }] }];
    }
    const level = HEADING.get(el.tag);
    if (level !== undefined) {
      const children = trimmed(phrasing(el.children, depth + 1, inLink));
      return children.length === 0 ? [] : [{ t: "heading", level: env.level(level), slug: env.slug(inlineText(children)), children, ...aligned(el) }];
    }
    if (el.tag === "p" && !el.blocks) {
      const children = trimmed(phrasing(el.children, depth + 1, inLink));
      return children.length === 0 ? [] : [{ t: "p", children, ...aligned(el) }];
    }
    if (el.tag === "hr") return [{ t: "hr" }];
    if (LISTS.has(el.tag)) return list(el, depth, inLink);
    if (el.tag === "details") return details(el, depth, inLink);
    if (el.tag === "table") return table(el, depth, inLink);
    const children = flow(el.children, depth + 1, inLink);
    if (el.tag === "blockquote") return [{ t: "quote", children }];
    // A `<div>`, a `<p>` around blocks, an inline element around blocks, a part with no parent (`<li>`, `<td>`): its blocks.
    const align = el.tag === "div" || el.tag === "p" ? alignOf(el) : undefined;
    return align === undefined || children.length === 0 ? children : [{ t: "div", align, children }];
  }

  function flow(items: readonly Item[], depth: number, inLink: boolean): MdBlock[] {
    const out: MdBlock[] = [];
    /** The words between two blocks: a paragraph of their own. */
    let run: Item[] = [];
    const paragraph = () => {
      const children = trimmed(phrasing(run, depth, inLink));
      if (children.length > 0) out.push({ t: "p", children });
      run = [];
    };
    for (const item of items) {
      if (!isBlock(item)) {
        run.push(item);
        continue;
      }
      paragraph();
      if (isEl(item)) out.push(...blockOf(item, depth, inLink));
      else if ("md" in item) out.push(...env.block(item.md, depth));
    }
    paragraph();
    return out;
  }

  return { flow, phrasing };
}

/** The blocks of sibling block nodes, one of which at least is HTML. */
export function htmlBlocks(nodes: readonly Nodes[], env: HtmlEnv, depth: number): MdBlock[] {
  return converter(env, true).flow(tree(nodes, true, MAX_DEPTH - depth), depth, false);
}

/** The inline nodes of sibling inline nodes, one of which at least is an HTML tag. */
export function htmlInlines(nodes: readonly Nodes[], env: HtmlEnv, depth: number, inLink: boolean): MdInline[] {
  return converter(env, false).phrasing(tree(nodes, false, MAX_DEPTH - depth), depth, inLink);
}

/** The marker alone on the quote's first line, whatever ends the line (a file saved with CRLF keeps its `\r\n`). */
const ALERT = /^\[!(note|tip|important|warning|caution)\][ \t]*(?:\r\n|\n|\r|$)/i;
const ALERT_KINDS: ReadonlyMap<string, MdAlertKind> = new Map([
  ["note", "note"], ["tip", "tip"], ["important", "important"], ["warning", "warning"], ["caution", "caution"],
]);

/**
 * A GitHub alert: a quote whose first line is `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]`
 * or `[!CAUTION]` alone. Answers its kind and the quote's nodes without that line; null for any
 * other quote.
 */
export function alertOf(quote: Blockquote): { kind: MdAlertKind; children: Nodes[] } | null {
  const first = quote.children[0];
  const lead = first?.type === "paragraph" ? first.children[0] : undefined;
  if (first?.type !== "paragraph" || lead?.type !== "text") return null;
  const found = ALERT.exec(lead.value);
  const kind = ALERT_KINDS.get((found?.[1] ?? "").toLowerCase());
  if (found === null || kind === undefined) return null;
  const text = lead.value.slice(found[0].length);
  const words = [...(text === "" ? [] : [{ ...lead, value: text }]), ...first.children.slice(1)];
  // `[!NOTE]` ended by a hard break: the break goes with it.
  if (text === "" && words[0]?.type === "break") words.shift();
  const rest = quote.children.slice(1);
  return { kind, children: words.length === 0 ? rest : [{ ...first, children: words }, ...rest] };
}
