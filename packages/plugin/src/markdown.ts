// `ui-markdown`'s contract (wiki: Remote rendering, `ui-markdown`): its props, the `link` and
// `scroll` events, and the `scrollTo` prop that goes back to a place `scroll` gave.

/** The longest `text` of a `ui-markdown`: 512 KiB, as the code editor's first part; the rest is cut. */
export const MAX_MARKDOWN_TEXT = 512 * 1024;

/**
 * The props of a `ui-markdown`. `text`: the Markdown (CommonMark with GitHub's tables, task
 * lists, strikethrough, autolinks and alerts), at most {@link MAX_MARKDOWN_TEXT} characters drawn.
 * The HTML a README uses (`<div align>`, `<p>`, headings, `<img width height>`, `<a>`,
 * `<details>`, `<kbd>`, `<sub>`, `<sup>`, simple tables) is drawn under the checks of Markdown's
 * own links and images; any other tag, and every other attribute, is not: the tag shows as text.
 * An image that is a file of the workspace is loaded, an `https:` one once the person clicks its
 * placeholder, any other never (each shows its alt text). `path`: the document's own
 * path (`docs/README.md`, at most 4,096 characters), which its relative links resolve against.
 * A code block has a copy button only while the plugin's grant holds `clipboard.write`, as a
 * `ui-code-block` needs it.
 */
export interface MarkdownProps {
  text: string;
  path?: string;
  /**
   * Draws `[[target]]` and `[[target|label]]` outside code as links, the chips a message's links
   * are: `[[file:src/main.rs#16-17]]` resolves through its scheme's owner, and a target with no
   * scheme (`[[Page#Heading]]`) through the scheme of the plugin showing the text (the Wiki's
   * `wiki:`). A Markdown link to a plugin's scheme (`[the entry](file:src/main.rs)`,
   * `[the plan](wiki:Plan)`) is the same chip, its words the label; a scheme no plugin may own
   * (`javascript:`, `data:`…) stays its words. Following one opens what its owner answers, and
   * the view hears `link` with `href` the target as written (no `path`, no `anchor`): the shell
   * has opened it already, so the view opens nothing for it. `[[conversation:<id>]]` (optionally
   * `#m_<id>`, `|label`) is the shell's own chip: it opens that conversation in the panel. Off
   * by default: the brackets stay text, and a Markdown link to a plugin's scheme its words.
   */
  wikiLinks?: boolean;
  /**
   * Opens `http:` links too (`[label](http://…)`, a bare `http://…`), in the system's browser as
   * `https:` ones, their tooltip the real address followed by "· not encrypted". Off by default:
   * an `http:` link then stays its words. An `http:` image is never loaded, with or without it,
   * and an address with a user or a password stays text.
   */
  httpLinks?: boolean;
  /** Scrolls back to a place a `scroll` event gave; see {@link MarkdownScrollTo}. */
  scrollTo?: MarkdownScrollTo;
}

/**
 * `scroll`, throttled 100 ms, while the document scrolls itself (in a tab): `block` the index
 * (from 0) of the top-level block (a paragraph, heading, list, table, code block…) at the top
 * edge, `top` the pixels of it hidden above the edge, `anchor` the anchor of the last heading
 * at or above the edge, absent above the first. For the same text, `{ block, top }` restores
 * the place exactly; after the text changed, `{ anchor }` is the safer way back.
 */
export interface MarkdownScroll {
  block: number;
  top: number;
  anchor?: string;
}

/**
 * A command by prop, as a list's `ScrollTo`: followed once per new `seq`, after the text
 * of the same update is drawn (so it may come with a new `text`). With `block` (clamped to
 * the document), puts that block `top` pixels above the edge; else with `anchor` (a heading of
 * this document), puts that heading there, less `top`. An anchor that names no heading does
 * nothing.
 */
export interface MarkdownScrollTo {
  block?: number;
  top?: number;
  anchor?: string;
  seq: number;
}

/**
 * `link`: a `[[target]]` link (with `wikiLinks`) the person followed, after the shell opened it:
 * `href` the target as written, no `path` and no `anchor`. Or a local link the person followed
 * that the shell did not handle itself: a relative
 * path (`setup.md`, `../a.md#x`, `/docs/a.md` from the workspace's root), or an `#anchor` of
 * no heading of the document. `href` is the link as written; `path` the workspace path it
 * names, resolved against the `path` prop's folder, absent for an anchor alone or a link that
 * climbs above the root; `anchor` the decoded `#fragment`. An `https:` link opens outside
 * Papote, and an anchor of a heading of the document is scrolled to by the shell: neither is sent.
 */
export interface MarkdownLinkPayload {
  href: string;
  path?: string;
  anchor?: string;
}
