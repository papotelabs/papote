// Markdown turned into a small tree of safe nodes the page renders with Solid, never as an HTML
// string parsed by the page. Three kinds of text use it: a plugin's store page (`about`,
// `releaseNotes`, Papote's own news: `renderableMarkdown`), a document a plugin view shows
// (`ui-markdown`, a README: `documentMarkdown`), and an agent's reply (`messageMarkdown`).
//
// - Parsed as CommonMark with GitHub's extensions (tables, task lists, strikethrough, autolinks,
//   footnotes) by mdast-util-from-markdown.
// - Raw HTML is off in a store page and a reply: an HTML block or tag stays visible as its
//   literal text. A document reads the few elements a README uses (`<div align>`, `<p>`, `<h1>`,
//   `<img width>`, `<a>`, `<details>`…) into the same safe nodes, under the same link and image
//   checks, and draws a quote that starts with `[!NOTE]` as a GitHub alert (markdownHtml.ts);
//   any other tag stays text there too. No HTML string ever reaches the page.
// - Links open only `https:` addresses, after the parser has decoded entities and escapes. A
//   document also keeps its relative links and `#anchors` as `local` links (markdownLinks.ts);
//   any other (javascript:, data:, vbscript:, file:, http:, mailto:) keeps its text and loses
//   the link. Reference-style links resolve through their definitions and pass the same check.
//   A document whose view set `httpLinks` opens `http:` addresses too, under the same checks.
//   A reply also draws a link of a plugin's scheme (`file:`) or a valid `show:` link as a chip,
//   as linkText.ts reads them (never `javascript:`, `data:`, `vbscript:`, `blob:`), within the document's
//   MAX_WIKI_LINKS, `[[…]]` and `[words](scheme:x)` counted together.
// - Images: a store page shows only a relative path the manifest lists in `aboutImages`, any
//   other keeps its alt text. A document and a reply show three kinds (`imagePolicy`):
//   - a file of the workspace (`fileImage`), loaded at once: a relative path (from the document's
//     folder; from the workspace's root in a reply), `/x` from the root, or `file:x`; never a
//     path above the root, another disk or a `file:` address of elsewhere (markdownLinks.ts's
//     `imagePath`);
//   - an `https:` image (`webImage`), not loaded until the person clicks its placeholder, which
//     shows its alt text and its host: a remote image tells its host who reads. Inside a link's
//     words, where a click follows the link, it stays a plain placeholder;
//   - anything else (`http:`, `data:`, `javascript:`, any other scheme, an image past
//     MAX_IMAGES): a plain placeholder with its alt text (`picture`), never loaded.
// - Depth and size are capped, so a hostile text cannot blow the stack or the page.

import type { Nodes, Parent, Root, RootContent } from "mdast";
import { fromMarkdown } from "mdast-util-from-markdown";
import { gfmFromMarkdown } from "mdast-util-gfm";
import { gfm } from "micromark-extension-gfm";
import { chipLink } from "./linkText";
import { limitStrayClosers } from "./markdownGuard";
import { alertOf, htmlBlocks, htmlInlines, inlineText, type HtmlEnv } from "./markdownHtml";
import { headingSlug, imagePath, localHref } from "./markdownLinks";
import { MAX_COLUMNS, MAX_DEPTH, MAX_IMAGES, type MdAlign, type MdBlock, type MdHeadingLevel, type MdInline } from "./markdownNodes";
import { codeSource, sourceLines, type SourceLines } from "./markdownSource";
import { aboutImagePath, hostOf, safeHttpsUrl, safeWebUrl } from "./storePage";
import { MAX_WIKI_LINKS, splitWikiLinks, type WikiBudget } from "./wikiLinks";

// The tree's nodes and its caps are markdownNodes.ts's; they are imported from here too.
export { MAX_COLUMNS, MAX_DEPTH, MAX_IMAGES, MAX_IMAGE_SIDE } from "./markdownNodes";
export type { MdAlertKind, MdAlign, MdBlock, MdHeadingLevel, MdImageSize, MdInline, MdItem, MdTextAlign } from "./markdownNodes";

/** Longest store-page text read; the rest is cut (the manifest's own limit is 20,000). */
export const MAX_MARKDOWN = 20_000;
/** Longest document read (`ui-markdown`'s `text`), 512 KiB as the editor's first part; the rest is cut. */
export const MAX_DOCUMENT = 512 * 1024;
/** Most container markers (`>`, `-`, `1.`) read at the start of one line. */
export const MAX_MARKERS = 12;
/** Widest leading indentation read, in columns. */
export const MAX_INDENT = 40;
/** Longest run of `*` or `_` read. */
export const MAX_RUN = 24;
/** Longest code block language kept (` ```rust `). */
const MAX_LANG = 32;

/** One container marker at the start of what is left of a line, with the spaces after it. */
const MARKER = new RegExp(
  [
    String.raw`^[ \t]{0,3}`,
    ["(?:>", String.raw`[-*+](?=[ \t]|$)`, String.raw`\d{1,9}[.)](?=[ \t]|$))`].join("|"),
    String.raw`[ \t]*`,
  ].join(""),
);

/**
 * The text with what only a hostile author writes cut down, before the parser sees it: the
 * parser is quadratic or worse on a line of thousands of nested markers (`> - > - …`), on very
 * deep indentation and on runs of thousands of `*`, and the page would freeze for seconds to
 * minutes. Nothing a real description uses is touched. `max`: the length kept. A `]` with no `[`
 * before it, which the parser pays for in the whole paragraph, is escaped past the first few
 * (markdownGuard.ts).
 */
export function tame(text: string, max: number = MAX_MARKDOWN): string {
  return limitStrayClosers(text.slice(0, max))
    .split("\n")
    .map((line) => {
      let rest = line;
      // Leading indentation, tabs as 4 columns.
      const indent = /^[ \t]*/.exec(rest)?.[0] ?? "";
      const columns = indent.length + 3 * (indent.split("\t").length - 1);
      if (columns > MAX_INDENT) rest = " ".repeat(MAX_INDENT) + rest.slice(indent.length);
      // Container markers past MAX_MARKERS are dropped; the line's text stays.
      let kept = "";
      for (let n = 0; ; n++) {
        const m = MARKER.exec(rest);
        if (!m || m[0] === "") break;
        if (n < MAX_MARKERS) kept += m[0];
        rest = rest.slice(m[0].length);
      }
      return kept + rest;
    })
    .join("\n")
    .replace(/\*{25,}|_{25,}/g, (run) => run.slice(0, MAX_RUN));
}

/** What differs between a store page's text and a document. */
interface Policy {
  max: number;
  /** The link a URL makes, or null: its text stays, without a link. */
  link: (url: string) => { kind: "external" | "local"; href: string } | null;
  /** The node an image makes, or null: nothing (an image without alt text). `inLink`: among a link's words. */
  image: (url: string | undefined, alt: string, inLink: boolean) => MdInline | null;
  /** The level a `#` heading of `depth` is drawn at. */
  level: (depth: MdHeadingLevel) => MdHeadingLevel;
  /** Whether a `[words](url)` link is a plugin's, drawn as a link chip (a `wiki` node); none: never. */
  chip?: (url: string) => boolean;
  /** Whether the allowed HTML and GitHub's alerts are read (markdownHtml.ts): a document only. */
  html?: boolean;
}

const external = (url: string) => {
  const href = safeHttpsUrl(url);
  return href === null ? null : { kind: "external" as const, href };
};

function storePolicy(aboutImages: readonly string[]): Policy {
  return {
    max: MAX_MARKDOWN,
    link: external,
    image: (url, alt) => {
      const path = url === undefined ? null : aboutImagePath(url, aboutImages);
      if (path !== null) return { t: "image", path, alt };
      return alt ? { t: "text", value: alt } : null;
    },
    // Under the page's own h1 and section h2s: the text's headings are h3 and h4.
    level: (depth) => (depth <= 2 ? 3 : 4),
  };
}

/**
 * The images of one document or reply (one call per text: it counts them). `document`: the
 * document's own path, against whose folder a relative path resolves; none: the workspace's root.
 * - A file of the workspace is loaded at once (`fileImage`), wherever it stands.
 * - An `https:` address is a `webImage`, loaded on a click of its placeholder; among a link's
 *   words, where a click follows the link, it is a plain placeholder.
 * - Any other address (`http:`, `data:`, `javascript:`, `file:///…`, a path above the root), a
 *   reference without a definition and every image past MAX_IMAGES is a plain placeholder.
 */
function imagePolicy(document: string | undefined): Policy["image"] {
  let left = MAX_IMAGES;
  const loadable = (url: string, alt: string, inLink: boolean): MdInline | null => {
    const src = safeHttpsUrl(url);
    if (src !== null) return inLink ? null : { t: "webImage", src, host: hostOf(src), alt };
    const path = imagePath(url, document);
    return path === null ? null : { t: "fileImage", path, alt };
  };
  return (url, alt, inLink) => {
    const shown = left > 0 && url !== undefined ? loadable(url, alt, inLink) : null;
    if (shown === null) return { t: "picture", alt };
    left -= 1;
    return shown;
  };
}

/** As `external`, with `http:` too: the links of a document whose view set `httpLinks`. Never its images. */
const web = (url: string) => {
  const href = safeWebUrl(url);
  return href === null ? null : { kind: "external" as const, href };
};

function documentPolicy(headingOffset: number, path: string | undefined, httpLinks: boolean): Policy {
  return {
    max: MAX_DOCUMENT,
    link: (url) => {
      const local = localHref(url);
      if (local !== null) return { kind: "local", href: local };
      return httpLinks ? web(url) : external(url);
    },
    image: imagePolicy(path),
    level: (depth) => Math.min(6, depth + headingOffset) as MdHeadingLevel,
    html: true,
  };
}

interface Context {
  policy: Policy;
  /** Reference definitions, by normalised label. */
  definitions: Map<string, { url: string; title: string | null }>;
  /** Heading anchors given so far, for `-1`, `-2`. */
  slugs: Map<string, number>;
  /** With `wikiLinks`: the links the document may still draw; null when `[[…]]` stays text. */
  wiki: WikiBudget | null;
  /** Inside a Markdown link's words, where no `[[…]]` link is made. */
  inLink: boolean;
  /** The text's lines as written and as tamed, for a code block's source; null when taming changed nothing. */
  source: SourceLines | null;
  /** In a document: what its HTML is read with (markdownHtml.ts); null where HTML stays text. */
  html: HtmlEnv | null;
}

const isHtml = (node: Nodes): boolean => node.type === "html";

/** CommonMark's label matching: case-folded, inner whitespace collapsed. */
function label(identifier: string): string {
  return identifier.trim().replace(/\s+/g, " ").toLowerCase();
}

/** The text of a node and its children, as the reader would see it; a loop, not recursion, so depth costs no stack. */
function textOf(start: Nodes): string {
  let text = "";
  const stack: Nodes[] = [start];
  while (stack.length > 0) {
    const node = stack.pop();
    if (node === undefined) break;
    if ("value" in node && typeof node.value === "string") text += node.value;
    else if (node.type === "image" || node.type === "imageReference") text += node.alt ?? "";
    else if (node.type === "break") text += "\n";
    else if ("children" in node) pushChildren(stack, (node as Parent).children);
  }
  return text;
}

/** Puts `children` on `stack` last first, so popping them reads them in order. */
function pushChildren(stack: Nodes[], children: readonly Nodes[]): void {
  for (let i = children.length - 1; i >= 0; i--) {
    const c = children[i];
    if (c !== undefined) stack.push(c);
  }
}

function collectDefinitions(root: Root): Context["definitions"] {
  const map: Context["definitions"] = new Map();
  for (const node of root.children) {
    // The first definition of a label wins, as CommonMark says.
    if (node.type === "definition" && !map.has(label(node.identifier))) {
      map.set(label(node.identifier), { url: node.url, title: node.title ?? null });
    }
  }
  return map;
}

function inlines(nodes: readonly Nodes[], ctx: Context, depth: number): MdInline[] {
  const out = inlineNodes(nodes, ctx, depth);
  return ctx.wiki === null || ctx.inLink ? out : splitWikiLinks(out, ctx.wiki);
}

/** What a Markdown link or reference makes: a chip, a link, its words, or (when the policy drops it) its children. */
function linkNodes(node: Extract<Nodes, { type: "link" | "linkReference" }>, ctx: Context, depth: number): MdInline[] {
  const target = node.type === "link"
    ? { url: node.url, title: node.title ?? null }
    : ctx.definitions.get(label(node.identifier));
  if (target && ctx.policy.chip?.(target.url.trim()) === true) {
    // Past the document's allowance of links, its words.
    if (ctx.wiki !== null && ctx.wiki.left <= 0) return [{ t: "text", value: textOf(node) }];
    if (ctx.wiki !== null) ctx.wiki.left -= 1;
    return [{ t: "wiki", href: target.url.trim(), label: textOf(node).trim() || null }];
  }
  const outer = ctx.inLink;
  ctx.inLink = true;
  const children = inlines(node.children, ctx, depth + 1);
  ctx.inLink = outer;
  const kept = target ? ctx.policy.link(target.url) : null;
  if (kept !== null) return [{ t: "link", kind: kept.kind, href: kept.href, title: target?.title ?? null, children }];
  if (node.type === "linkReference" && !target) return [{ t: "text", value: textOf(node) }];
  return children;
}

/** What an image or image reference makes under the policy: its node, or nothing. */
function imageNodes(node: Extract<Nodes, { type: "image" | "imageReference" }>, ctx: Context): MdInline[] {
  const url = node.type === "image" ? node.url : ctx.definitions.get(label(node.identifier))?.url;
  const shown = ctx.policy.image(url, node.alt ?? "", ctx.inLink);
  return shown === null ? [] : [shown];
}

/** The inline nodes one Markdown node makes; adjacent texts are joined by the caller. */
function inlineNode(node: Nodes, ctx: Context, depth: number): MdInline[] {
  if (depth > MAX_DEPTH) return [{ t: "text", value: textOf(node) }];
  switch (node.type) {
    // Raw HTML is off: the tag is text (a document's tags are read before, in inlineNodes).
    case "text":
    case "html":
      return [{ t: "text", value: node.value }];
    case "inlineCode":
      return [{ t: "code", value: node.value }];
    case "break":
      return [{ t: "break" }];
    case "strong":
      return [{ t: "strong", children: inlines(node.children, ctx, depth + 1) }];
    case "emphasis":
      return [{ t: "em", children: inlines(node.children, ctx, depth + 1) }];
    case "delete":
      return [{ t: "del", children: inlines(node.children, ctx, depth + 1) }];
    case "footnoteReference":
      return [{ t: "text", value: `[^${node.label ?? node.identifier}]` }];
    case "link":
    case "linkReference":
      return linkNodes(node, ctx, depth);
    case "image":
    case "imageReference":
      return imageNodes(node, ctx);
    default:
      return [{ t: "text", value: textOf(node) }];
  }
}

function inlineNodes(nodes: readonly Nodes[], ctx: Context, depth: number): MdInline[] {
  if (ctx.html !== null && nodes.some(isHtml)) return htmlInlines(nodes, ctx.html, depth, ctx.inLink);
  const out: MdInline[] = [];
  const push = (n: MdInline) => {
    const last = out.at(-1);
    if (n.t === "text" && last?.t === "text") last.value += n.value;
    else out.push(n);
  };
  for (const node of nodes) {
    for (const made of inlineNode(node, ctx, depth)) push(made);
  }
  return out;
}

const ALIGN: Record<string, MdAlign> = { left: "start", center: "center", right: "end" };

function table(node: Extract<RootContent, { type: "table" }>, ctx: Context, depth: number): MdBlock {
  const columns = Math.min(MAX_COLUMNS, node.children[0]?.children.length ?? 0);
  const align = Array.from({ length: columns }, (_, i) => ALIGN[node.align?.[i] ?? ""] ?? null);
  const cells = node.children.map((row) =>
    Array.from({ length: columns }, (_, i) => inlines(row.children[i]?.children ?? [], ctx, depth + 1)),
  );
  return { t: "table", align, head: cells[0] ?? [], rows: cells.slice(1) };
}

/** A paragraph of `value`, or nothing when it is blank. */
function textParagraph(value: string): MdBlock[] {
  return value.trim() === "" ? [] : [{ t: "p", children: [{ t: "text", value }] }];
}

function listBlock(node: Extract<RootContent, { type: "list" }>, ctx: Context, depth: number): MdBlock {
  const ordered = node.ordered === true;
  return {
    t: "list",
    ordered,
    start: ordered && typeof node.start === "number" ? node.start : null,
    items: node.children.map((item) => ({
      checked: typeof item.checked === "boolean" ? item.checked : null,
      blocks: blocks(item.children, ctx, depth + 1),
    })),
  };
}

/** The blocks one Markdown node makes. */
function blockNodes(node: Nodes, ctx: Context, depth: number): MdBlock[] {
  if (depth > MAX_DEPTH) return textParagraph(textOf(node));
  switch (node.type) {
    case "paragraph":
      return [{ t: "p", children: inlines(node.children, ctx, depth) }];
    case "heading": {
      const children = inlines(node.children, ctx, depth);
      // With tags among its words (`## Title <sub>beta</sub>`), the anchor is made of the words drawn, as GitHub's.
      const text = ctx.html !== null && node.children.some(isHtml) ? inlineText(children) : textOf(node);
      return [{ t: "heading", level: ctx.policy.level(node.depth), slug: headingSlug(text, ctx.slugs), children }];
    }
    case "code": {
      // As written, where taming changed a line of it (markdownSource.ts): the parsed text is drawn, the source copied.
      const at = node.position;
      const source = ctx.source !== null && at ? codeSource(node.value, at.start.line, at.end.line, ctx.source) : undefined;
      return [{ t: "pre", value: node.value, lang: node.lang ? node.lang.slice(0, MAX_LANG) : null, ...(source === undefined ? {} : { source }) }];
    }
    // Raw HTML is off: an HTML block shows as its text (a document's is read before, in blocks).
    case "html":
      return [{ t: "p", children: [{ t: "text", value: node.value }] }];
    case "blockquote": {
      // In a document, a quote that starts with `[!NOTE]` is a GitHub alert.
      const alert = ctx.html === null ? null : alertOf(node);
      if (alert !== null) return [{ t: "alert", kind: alert.kind, children: blocks(alert.children, ctx, depth + 1) }];
      return [{ t: "quote", children: blocks(node.children, ctx, depth + 1) }];
    }
    case "list":
      return [listBlock(node, ctx, depth)];
    case "table":
      return [table(node, ctx, depth)];
    case "footnoteDefinition":
      // Its label, then its text, where it was written (a footnote section is not built).
      return [
        { t: "p", children: [{ t: "text", value: `[^${node.label ?? node.identifier}]:` }] },
        ...blocks(node.children, ctx, depth + 1),
      ];
    case "thematicBreak":
      return [{ t: "hr" }];
    case "definition":
      return [];
    default:
      return textParagraph(textOf(node));
  }
}

function blocks(nodes: readonly Nodes[], ctx: Context, depth: number): MdBlock[] {
  if (ctx.html !== null && nodes.some(isHtml)) return htmlBlocks(nodes, ctx.html, depth);
  const out: MdBlock[] = [];
  for (const node of nodes) out.push(...blockNodes(node, ctx, depth));
  return out;
}

function render(text: string, policy: Policy, wikiLinks = false): MdBlock[] {
  let root: Root;
  let tamed: string;
  try {
    tamed = tame(text, policy.max);
    root = fromMarkdown(tamed, { extensions: [gfm()], mdastExtensions: [gfmFromMarkdown()] });
  } catch {
    return text.trim() === "" ? [] : [{ t: "p", children: [{ t: "text", value: text.slice(0, policy.max) }] }];
  }
  const wiki = wikiLinks ? { left: MAX_WIKI_LINKS } : null;
  const source = sourceLines(text.slice(0, policy.max), tamed);
  const ctx: Context = { policy, definitions: collectDefinitions(root), slugs: new Map(), wiki, inLink: false, source, html: null };
  if (policy.html === true) ctx.html = htmlEnv(ctx);
  return blocks(root.children, ctx, 0);
}

/** What a document's HTML is read with: the document's own link, image and heading rules, and this file's Markdown. */
function htmlEnv(ctx: Context): HtmlEnv {
  return {
    link: ctx.policy.link,
    image: ctx.policy.image,
    level: ctx.policy.level,
    slug: (text) => headingSlug(text, ctx.slugs),
    block: (node, depth) => blockNodes(node, ctx, depth),
    inline: (node, depth, inLink) => {
      const outer = ctx.inLink;
      ctx.inLink = outer || inLink;
      const made = inlineNode(node, ctx, depth);
      ctx.inLink = outer;
      return made;
    },
    text: textOf,
    wiki: (nodes) => (ctx.wiki === null ? nodes : splitWikiLinks(nodes, ctx.wiki)),
  };
}

/** The blocks of a plugin's store-page Markdown, safe to render; none for a blank or unreadable text. */
export function renderableMarkdown(text: string, aboutImages: readonly string[] = []): MdBlock[] {
  return render(text, storePolicy(aboutImages));
}

/**
 * The blocks of a document a view shows (`ui-markdown`): headings at their own level, relative
 * links and anchors kept as `local`. Over {@link MAX_DOCUMENT}, the rest is cut.
 * `headingOffset`: added to each heading's level, at most h6 (a view in a card puts `#` under the card's title).
 * `wikiLinks`: `[[target]]` and `[[target|label]]` outside code become `wiki` links (state/wikiLinks.ts).
 * `path`: the document's own path in the workspace (`docs/README.md`), against whose folder an
 * image's relative path resolves; without it, against the workspace's root.
 * Images: a file of the workspace is a `fileImage`, loaded at once; an `https:` one a `webImage`,
 * loaded on a click; any other a `picture`, never loaded (`imagePolicy`).
 * `httpLinks`: an `http:` link (`[words](http://…)`, a bare `http://…`) is an `external` link too,
 * under the checks of an `https:` one; an `http:` image stays a `picture` with or without it.
 * HTML: the elements a README uses become the same nodes, their links and images under the same
 * checks, and a quote that starts with `[!NOTE]` an `alert` (markdownHtml.ts); any other tag is text.
 */
export function documentMarkdown(text: string, headingOffset = 0, wikiLinks = false, path?: string, httpLinks = false): MdBlock[] {
  const offset = Number.isFinite(headingOffset) ? Math.min(5, Math.max(0, Math.trunc(headingOffset))) : 0;
  return render(text, documentPolicy(offset, typeof path === "string" ? path : undefined, httpLinks), wikiLinks);
}


/**
 * The blocks of an agent's reply in a conversation: `https:` links open outside Papote, links of a
 * plugin's scheme (`[[file:src/main.rs]]`, `[the entry](file:src/main.rs)`) become `wiki` nodes
 * drawn as link chips, a relative link stays its words (a reply has no folder). Images as a
 * document's (`imagePolicy`), a relative path read from the workspace's root: a file of the
 * workspace is loaded at once, an `https:` one on a click, any other never.
 */
export function messageMarkdown(text: string): MdBlock[] {
  const policy: Policy = {
    max: MAX_DOCUMENT,
    link: external,
    image: imagePolicy(undefined),
    level: (depth) => depth,
    // A plugin's scheme, or a valid `show:` link (state/linkText.ts's rules).
    chip: chipLink,
  };
  return render(text, policy, true);
}
