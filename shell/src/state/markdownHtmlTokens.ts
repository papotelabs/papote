// The HTML of a Markdown document (markdownHtml.ts), cut into tokens by a small scanner: the open
// and close tags of the few elements a README uses, and the text between them. Nothing here
// builds an element or meets the page: a token is plain data, and markdownHtml.ts turns the
// tokens into the typed nodes of markdownNodes.ts.
//
// - A tag outside HTML_TAGS (`<script>`, `<iframe>`, `<style>`, `<svg>`, `<form>`, `<span>`…) is
//   no token: its `<` stays in the text, so the tag shows as written.
// - Only the attributes in KEPT are read (`align`, `href`, `title`, `src`, `alt`, `width`,
//   `height`, `open`); `style`, `class`, `id` and every `on…` handler are parsed past and dropped.
// - A comment (`<!-- … -->`) is dropped, as GitHub does; one never closed takes the rest.
// - Character references (`&amp;`, `&#106;`, `&#x6A;`, `&#106` without its `;`, `&colon;`) are
//   decoded in the text and in attribute values, so the link checks read the address a browser
//   would. Only the named ones of NAMED: the shell ships no table of all 2,231.
// - One pass, each part read by a sticky regex with bounded repeats: thousands of unclosed tags
//   or quotes cost their length, not its square.

/** The elements a document's HTML may use; any other tag stays text. */
export const HTML_TAGS: ReadonlySet<string> = new Set([
  "div", "p", "h1", "h2", "h3", "h4", "h5", "h6", "br", "hr",
  "strong", "b", "em", "i", "del", "s", "code", "a", "img",
  "ul", "ol", "li", "blockquote", "sub", "sup", "kbd", "details", "summary",
  "table", "thead", "tbody", "tfoot", "tr", "th", "td",
]);

/** The attributes kept, whatever the tag (markdownHtml.ts reads each only on the tags it belongs to). */
const KEPT: ReadonlySet<string> = new Set(["align", "href", "title", "src", "alt", "width", "height", "open"]);

export type HtmlToken =
  /** `attrs`: the kept attributes, lowercase names, values decoded; the first of a name wins. */
  | { k: "open"; tag: string; attrs: ReadonlyMap<string, string> }
  | { k: "close"; tag: string }
  /** Text as the reader sees it: references decoded, runs of whitespace as one space. */
  | { k: "text"; value: string };

/** Longest attribute value read; a tag with a longer one stays text. */
export const MAX_ATTRIBUTE = 4096;

const SPACE = String.raw`[ \t\n\r\f]`;
const TAG_NAME = String.raw`([A-Za-z][A-Za-z0-9-]{0,31})`;
const CLOSE = new RegExp(String.raw`</${TAG_NAME}${SPACE}*>`, "y");
const OPEN = new RegExp(`<${TAG_NAME}`, "y");
/** One attribute after its whitespace: a name, then maybe `=` and a value in double quotes, single quotes or none. */
const ATTRIBUTE = new RegExp(
  [
    String.raw`${SPACE}+([^ \t\n\r\f"'<>/=\`]{1,64})`,
    String.raw`(?:${SPACE}*=${SPACE}*(?:"([^"]{0,${MAX_ATTRIBUTE}})"|'([^']{0,${MAX_ATTRIBUTE}})'|([^ \t\n\r\f"'=<>\`]{1,${MAX_ATTRIBUTE}})))?`,
  ].join(""),
  "y",
);
const TAG_END = new RegExp(String.raw`${SPACE}*/?>`, "y");

/** The named references decoded: the ones prose uses, and the ones that would hide a link's scheme. */
const NAMED: ReadonlyMap<string, string> = new Map([
  ["amp", "&"], ["lt", "<"], ["gt", ">"], ["quot", "\""], ["apos", "'"], ["nbsp", "\u00a0"],
  ["copy", "\u00a9"], ["reg", "\u00ae"], ["trade", "\u2122"], ["hellip", "\u2026"], ["mdash", "\u2014"], ["ndash", "\u2013"],
  ["middot", "\u00b7"], ["bull", "\u2022"], ["laquo", "\u00ab"], ["raquo", "\u00bb"], ["lsquo", "\u2018"], ["rsquo", "\u2019"],
  ["ldquo", "\u201c"], ["rdquo", "\u201d"], ["larr", "\u2190"], ["rarr", "\u2192"], ["uarr", "\u2191"], ["darr", "\u2193"],
  ["times", "\u00d7"], ["deg", "\u00b0"], ["check", "\u2713"], ["star", "\u2606"], ["hearts", "\u2665"],
  ["colon", ":"], ["sol", "/"], ["bsol", "\\"], ["num", "#"], ["quest", "?"], ["period", "."], ["comma", ","],
  ["semi", ";"], ["excl", "!"], ["percnt", "%"], ["lpar", "("], ["rpar", ")"], ["lowbar", "_"], ["equals", "="],
  ["plus", "+"], ["ast", "*"], ["commat", "@"], ["dollar", "$"], ["lsqb", "["], ["rsqb", "]"], ["lcub", "{"], ["rcub", "}"],
  ["verbar", "|"], ["grave", "`"], ["Tab", "\t"], ["NewLine", "\n"],
]);

/** A numeric reference ends at its last digit, with or without `;`, as a browser reads it; a named one needs its `;`. */
const REFERENCE = /&(?:#0*(\d{1,7});?|#[xX]0*([0-9a-fA-F]{1,6});?|([A-Za-z][A-Za-z0-9]{1,31});)/g;

/** The character a numeric reference names; U+FFFD for none (0, a surrogate, past U+10FFFF). */
function codePoint(code: number): string {
  const valid = code > 0 && code <= 0x10ffff && !(code >= 0xd800 && code <= 0xdfff);
  return valid ? String.fromCodePoint(code) : "\ufffd";
}

/** `text` with its character references decoded: numeric ones, and the named ones of NAMED; any other stays as written. */
export function decodeReferences(text: string): string {
  if (!text.includes("&")) return text;
  return text.replace(REFERENCE, (whole: string, decimal?: string, hex?: string, name?: string) => {
    if (decimal !== undefined) return codePoint(Number.parseInt(decimal, 10));
    if (hex !== undefined) return codePoint(Number.parseInt(hex, 16));
    return NAMED.get(name ?? "") ?? whole;
  });
}

/** Text between tags as the reader sees it: whitespace runs as one space, then the references decoded (`&nbsp;` stays). */
function shownText(raw: string): string {
  return decodeReferences(raw.replace(/[ \t\n\r\f]+/g, " "));
}

/** What stands at a `<`: where it ends and its token (none for a comment), or null when it is no tag to read. */
function readTag(html: string, lt: number): { end: number; token: HtmlToken | null } | null {
  if (html.startsWith("<!--", lt)) {
    // `<!-->` is a whole comment too.
    const end = html.indexOf("-->", lt + 2);
    return { end: end === -1 ? html.length : end + 3, token: null };
  }
  CLOSE.lastIndex = lt;
  const close = CLOSE.exec(html);
  if (close !== null) {
    const tag = (close[1] ?? "").toLowerCase();
    return HTML_TAGS.has(tag) ? { end: CLOSE.lastIndex, token: { k: "close", tag } } : null;
  }
  OPEN.lastIndex = lt;
  const tag = (OPEN.exec(html)?.[1] ?? "").toLowerCase();
  if (!HTML_TAGS.has(tag)) return null;
  const attrs = new Map<string, string>();
  let at = lt + 1 + tag.length;
  for (;;) {
    ATTRIBUTE.lastIndex = at;
    const found = ATTRIBUTE.exec(html);
    if (found === null) break;
    at = ATTRIBUTE.lastIndex;
    const name = (found[1] ?? "").toLowerCase();
    if (KEPT.has(name) && !attrs.has(name)) attrs.set(name, decodeReferences(found[2] ?? found[3] ?? found[4] ?? ""));
  }
  TAG_END.lastIndex = at;
  if (TAG_END.exec(html) === null) return null;
  return { end: TAG_END.lastIndex, token: { k: "open", tag, attrs } };
}

/** The tokens of `html` (an HTML block's text, or one inline tag), in order. Linear in its length. */
export function htmlTokens(html: string): HtmlToken[] {
  const out: HtmlToken[] = [];
  /** Where the text not yet given starts. */
  let from = 0;
  const text = (to: number) => {
    if (to > from) out.push({ k: "text", value: shownText(html.slice(from, to)) });
  };
  let at = 0;
  while (at < html.length) {
    const lt = html.indexOf("<", at);
    if (lt === -1) break;
    const read = readTag(html, lt);
    if (read === null) {
      // A `<` of the text: a tag that is not allowed, or no tag at all.
      at = lt + 1;
      continue;
    }
    text(lt);
    if (read.token !== null) out.push(read.token);
    from = read.end;
    at = read.end;
  }
  text(html.length);
  return out;
}
