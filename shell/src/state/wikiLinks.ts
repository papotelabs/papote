// `[[target]]` and `[[target|label]]` in a Markdown document a view shows with `wikiLinks`
// (wiki: Wiki plugin, "What Papote lacks" 1; Remote rendering, `ui-markdown`). Pure, so the
// rules are tested without a page.
//
// - Found in the parser's text only: code spans and fenced or indented blocks are never text, so
//   `[[…]]` written in code stays an example of the syntax. Nor inside a Markdown link's words.
// - `href` is the target as written, trimmed (`Page#Heading`, `file:src/main.rs#16-17`). A target
//   with a scheme no plugin may own (`https:`, `mailto:`, `papote:`…), over MAX_LINK or with a
//   control character stays text, as in a message (state/linkText.ts); a valid `show:` or
//   `conversation:` link is drawn as the shell's own chip (state/showLink.ts,
//   state/conversationLink.ts).
// - A target with no scheme is the hosting plugin's: it resolves as `<its scheme>:<target>`
//   (`wiki:Page#Heading` in the Wiki); a plugin that owns no scheme leaves it as its text.

import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { MdBlock, MdInline } from "./markdown";
import { MAX_LINK, chipLink } from "./linkText";
import { pluginViews } from "../plugins/slots";

/** Most `[[…]]` links drawn in one document; the rest stay text. */
export const MAX_WIKI_LINKS = 1000;

/** `[[target]]` or `[[target|label]]`, on one line, no bracket inside. */
const WIKI = /\[\[([^[\]|\n]+)(?:\|([^[\]\n]*))?\]\]/g;
/** Any scheme at the start, owned or not (`https:`, `wiki:`). */
const ANY_SCHEME = /^[A-Za-z][A-Za-z0-9+.-]{0,31}:\S/;
// eslint-disable-next-line no-control-regex
const CONTROL = /[\u0000-\u001f\u007f]/;

/** What is left of the document's allowance of links; shared by all its texts. */
export interface WikiBudget {
  left: number;
}

/** Whether `target`, trimmed, may be drawn as a link: no scheme, a plugin's, or a valid `show:` or `conversation:` link. */
function drawable(target: string): boolean {
  if (target === "" || target.length > MAX_LINK || CONTROL.test(target)) return false;
  return !ANY_SCHEME.test(target) || chipLink(target);
}

/** `value` cut into its texts and `wiki` links, in order. */
function splitText(value: string, budget: WikiBudget): MdInline[] {
  if (!value.includes("[[")) return [{ t: "text", value }];
  const out: MdInline[] = [];
  let from = 0;
  for (const m of value.matchAll(WIKI)) {
    const href = (m[1] ?? "").trim();
    if (budget.left <= 0 || !drawable(href)) continue;
    if (m.index > from) out.push({ t: "text", value: value.slice(from, m.index) });
    out.push({ t: "wiki", href, label: m[2]?.trim() || null });
    budget.left -= 1;
    from = m.index + m[0].length;
  }
  if (from < value.length) out.push({ t: "text", value: value.slice(from) });
  return out;
}

/** `nodes` with the `[[…]]` of their top-level texts turned into `wiki` links. */
export function splitWikiLinks(nodes: MdInline[], budget: WikiBudget): MdInline[] {
  if (budget.left <= 0 || !nodes.some((n) => n.t === "text" && n.value.includes("[["))) return nodes;
  return nodes.flatMap((n) => (n.t === "text" ? splitText(n.value, budget) : [n]));
}

/**
 * The link the shell resolves for `href`: as written when it has a plugin's scheme, else
 * `<scheme>:<href>` with the hosting plugin's `scheme`; null when there is none to use.
 */
export function wikiLinkOf(href: string, scheme: string | null): string | null {
  if (chipLink(href)) return href;
  if (scheme === null || ANY_SCHEME.test(href)) return null;
  const link = `${scheme}:${href}`;
  return link.length <= MAX_LINK ? link : null;
}

/** The scheme a plugin's scheme-less links resolve through: the first its manifest owns. */
export function pluginScheme(snapshot: PluginsSnapshot | undefined, plugin: string): string | null {
  const view = snapshot === undefined ? undefined : pluginViews(snapshot).find((p) => p.id === plugin);
  return view?.links[0]?.scheme ?? null;
}

/** Pushes `items` on `stack` last first, so popping them reads them in order. */
function pushReversed<T>(stack: T[], items: readonly T[]): void {
  for (let i = items.length - 1; i >= 0; i--) {
    const item = items[i];
    if (item !== undefined) stack.push(item);
  }
}

/** Adds the `href` of every `wiki` link among `nodes` and below them to `seen`; a loop, so depth costs no stack. */
function collectInlineHrefs(nodes: readonly MdInline[], seen: Set<string>): void {
  const stack: MdInline[] = [];
  pushReversed(stack, nodes);
  while (stack.length > 0) {
    const n = stack.pop();
    if (n === undefined) break;
    if (n.t === "wiki") seen.add(n.href);
    else if ("children" in n) pushReversed(stack, n.children);
  }
}

/** Reads one block: its inlines' links go to `seen`, its nested blocks onto `blockStack` (in reading order when popped). */
function visitBlock(b: MdBlock, blockStack: MdBlock[], seen: Set<string>): void {
  switch (b.t) {
    case "p":
    case "heading":
      collectInlineHrefs(b.children, seen);
      break;
    case "details":
      collectInlineHrefs(b.summary, seen);
      pushReversed(blockStack, b.children);
      break;
    case "quote":
    case "div":
    case "alert":
      pushReversed(blockStack, b.children);
      break;
    case "list":
      for (let i = b.items.length - 1; i >= 0; i--) {
        const item = b.items[i];
        if (item) pushReversed(blockStack, item.blocks);
      }
      break;
    case "table":
      for (const cell of b.head) collectInlineHrefs(cell, seen);
      for (const row of b.rows) for (const cell of row) collectInlineHrefs(cell, seen);
      break;
    default:
      break;
  }
}

/** The distinct `href`s of the `wiki` links of `blocks`, in the order met; a loop, so depth costs no stack. */
export function wikiHrefs(blocks: readonly MdBlock[]): string[] {
  const seen = new Set<string>();
  const blockStack: MdBlock[] = [];
  pushReversed(blockStack, blocks);
  while (blockStack.length > 0) {
    const b = blockStack.pop();
    if (b === undefined) break;
    visitBlock(b, blockStack, seen);
  }
  return [...seen];
}
