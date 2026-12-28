// The links a plugin's scheme owns, found in a text the shell draws (a message, a card's words):
// `[[file:src/main.rs#16-17]]`, `[[file:src/main.rs|the entry point]]` (wiki: Plugin anatomy,
// "Links") and the Markdown form `[the entry point](file:src/main.rs)`. Pure.
//
// - A link is `<scheme>:<rest>`; web and mail addresses (`http:`, `https:`, `mailto:`) are not
//   owned by a plugin and stay text, as does `papote:`, a view's link to a page of its own
//   workspace (state/workspaceLink.ts), which no plugin may own and a message does not open.
// - The core's `show:` and `conversation:` are no plugin's either, but a valid one
//   (state/showLink.ts, state/conversationLink.ts) is a link here: the shell draws it as a chip
//   and opens it itself, with no owner to ask (wiki: Show links; Automated notes, "Conversation
//   links"). An invalid one stays text.
// - The schemes a browser runs or reads inline (`javascript:`, `vbscript:`, `data:`, `blob:`)
//   are never a plugin's here: such a link in an agent's reply stays text, not a chip.
// - Text in backticks is code: a link written there stays text.
// - A link longer than MAX_LINK, or with a control character, stays text (the core refuses it).

import { WORKSPACE_LINK_SCHEME } from "@papote/plugin";
import { parseConversationLink } from "./conversationLink";
import { parseShow } from "./showLink";

export type LinkSegment = { t: "text"; value: string } | { t: "link"; link: string; label: string | null };

/** Longest link read, in UTF-16 units (the core refuses links over 2048 bytes). */
export const MAX_LINK = 2048;
/** At most this many links in one text; the rest stay text. */
export const MAX_LINKS_PER_TEXT = 200;

const SCHEME = /^([A-Za-z][A-Za-z0-9+.-]{0,31}):\S/;
/** Not a plugin's: the web's, the core's own, and the shell's workspace links (`papote:`, state/workspaceLink.ts). */
const NOT_OWNED: ReadonlySet<string> = new Set([
  "http", "https", "mailto", "conversation", "show", WORKSPACE_LINK_SCHEME,
  // A browser's own: running code or inlining content, never a plugin's link.
  "javascript", "vbscript", "data", "blob",
]);
// eslint-disable-next-line no-control-regex
const CONTROL = /[\u0000-\u001f\u007f]/;
/**
 * A code span, `[[target]]` / `[[target|label]]`, or `[label](target)`. A target is cut at 2048
 * (MAX_LINK), a label at 4096, and neither holds a `[`: an open `[[` or `[x](` repeated in a huge
 * text must not scan to the end of it each time (quadratic: 50 000 of them took 10 s).
 */
const CODE_SPAN = /(`+)[^`\n]*?\1/;
const WIKI_LINK = /\[\[([^[\]|\n]{1,2048})(?:\|([^[\]\n]{1,4096}))?\]\]/;
const MARKDOWN_LINK = /\[([^[\]\n]{1,4096})\]\(([^[)\s]{1,2048})\)/;
/** The three joined, so the groups are 1 (the code span's ticks), 2 and 3 (wiki target, label), 4 and 5 (Markdown label, target). */
const TOKEN = new RegExp([CODE_SPAN, WIKI_LINK, MARKDOWN_LINK].map((r) => r.source).join("|"), "g");

/** The scheme of `link`, lowercase, when a plugin may own it; else null. */
export function linkScheme(link: string): string | null {
  const m = SCHEME.exec(link);
  if (!m?.[1]) return null;
  const scheme = m[1].toLowerCase();
  return NOT_OWNED.has(scheme) ? null : scheme;
}

/**
 * What `link` names, without its scheme (`Plan#Scope` for `wiki:Plan#Scope`): what a chip reads
 * until its owner gives a title. A link with no scheme a plugin may own, or nothing after it, whole.
 */
export function linkRest(link: string): string {
  const scheme = linkScheme(link);
  const rest = scheme === null ? "" : link.slice(scheme.length + 1).trim();
  return rest === "" ? link : rest;
}

function ownable(link: string): boolean {
  return link.length <= MAX_LINK && !CONTROL.test(link) && linkScheme(link) !== null;
}

/** Whether `link` is drawn as a chip: a plugin's scheme, or a valid `show:` or `conversation:` link. */
export function chipLink(link: string): boolean {
  return ownable(link) || parseShow(link) !== null || parseConversationLink(link) !== null;
}

/** Whether `text` may hold a link at all: a cheap test before splitting. */
export function mayHoldLinks(text: string): boolean {
  return text.includes("[[") || text.includes("](");
}

/** `text` cut into its runs of text and its links, in order; one text run when it holds none. */
export function splitLinks(text: string): LinkSegment[] {
  if (!mayHoldLinks(text)) return text === "" ? [] : [{ t: "text", value: text }];
  const out: LinkSegment[] = [];
  let from = 0;
  let count = 0;
  const pushText = (value: string) => {
    if (value === "") return;
    const last = out.at(-1);
    if (last?.t === "text") last.value += value;
    else out.push({ t: "text", value });
  };
  for (const m of text.matchAll(TOKEN)) {
    const at = m.index;
    const link = (m[2] ?? m[5])?.trim();
    const label = (m[3] ?? m[4])?.trim() || null;
    if (m[1] !== undefined || link === undefined || count >= MAX_LINKS_PER_TEXT || !chipLink(link)) continue;
    pushText(text.slice(from, at));
    out.push({ t: "link", link, label });
    count++;
    from = at + m[0].length;
  }
  pushText(text.slice(from));
  return out;
}

/** The distinct links of `texts`, in the order first met. */
export function linksOf(texts: readonly string[]): string[] {
  const seen = new Set<string>();
  for (const text of texts) {
    for (const s of splitLinks(text)) if (s.t === "link") seen.add(s.link);
  }
  return [...seen];
}
