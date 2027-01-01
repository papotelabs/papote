// The safe tree a Markdown text is turned into (markdown.ts) and drawn from (ui/lib/MarkdownTree.tsx):
// typed nodes only, never an HTML string. Plain data, so a worker can post it back. The nodes a
// document's HTML adds (markdownHtml.ts) are marked "a document's": a store page and a reply
// never hold them.

/** A size a document's `<img width height>` asks for, in CSS pixels, each at most MAX_IMAGE_SIDE. */
export interface MdImageSize {
  width?: number;
  height?: number;
}

export type MdInline =
  | { t: "text"; value: string }
  | { t: "code"; value: string }
  /** `sub`, `sup` and `kbd`: a document's `<sub>`, `<sup>` and `<kbd>`. */
  | { t: "strong" | "em" | "del" | "sub" | "sup" | "kbd"; children: MdInline[] }
  /** `external`: an `https:` address (`http:` too with `httpLinks`), opened as a web link (state/external.ts); `local`: relative or `#anchor`, for the view. */
  | { t: "link"; kind: "external" | "local"; href: string; title: string | null; children: MdInline[] }
  /** A store page's image: `path` as the manifest lists it in `aboutImages`. */
  | { t: "image"; path: string; alt: string }
  /** A file of the workspace, loaded as an image at once: `path` from the workspace's root, `/`-separated, never above it. */
  | ({ t: "fileImage"; path: string; alt: string } & MdImageSize)
  /** An `https:` image, loaded only once the person clicks its placeholder: `src` the parsed address, `host` its host. */
  | ({ t: "webImage"; src: string; host: string; alt: string } & MdImageSize)
  /** An image that is never loaded (any other address, or past MAX_IMAGES): a placeholder with its alt text. */
  | { t: "picture"; alt: string }
  /** `[[target]]` or `[[target|label]]` (state/wikiLinks.ts): `href` the target as written, resolved through `shell.link`. */
  | { t: "wiki"; href: string; label: string | null }
  | { t: "break" };

export type MdHeadingLevel = 1 | 2 | 3 | 4 | 5 | 6;
/** Where a block's lines stand: a document's `align="left|center|right"`. */
export type MdTextAlign = "start" | "center" | "end";
export type MdAlign = MdTextAlign | null;
/** The kinds of a GitHub alert (`> [!NOTE]`). */
export type MdAlertKind = "note" | "tip" | "important" | "warning" | "caution";

/** A list item; `checked` is a task list's box, null for a plain item. */
export interface MdItem {
  checked: boolean | null;
  blocks: MdBlock[];
}

export type MdBlock =
  /** `align`: a document's `<p align>`. */
  | { t: "p"; children: MdInline[]; align?: MdTextAlign }
  /** `slug`: its anchor in the document (`install` for `## Install`), unique in it; `""` when its text has none. `align`: a document's `<h2 align>`. */
  | { t: "heading"; level: MdHeadingLevel; slug: string; children: MdInline[]; align?: MdTextAlign }
  /** `value`: the code as parsed, drawn; `source`: as written, when the parser's safeguards (`tame`) changed it: what a copy takes. */
  | { t: "pre"; value: string; lang: string | null; source?: string }
  | { t: "quote"; children: MdBlock[] }
  | { t: "list"; ordered: boolean; start: number | null; items: MdItem[] }
  /** `head`: the first row's cells, none for a document's `<table>` without a header row; `rows`: the others, each as long as `align`. */
  | { t: "table"; align: MdAlign[]; head: MdInline[][]; rows: MdInline[][][] }
  | { t: "hr" }
  /** A document's `<div align>`: its blocks, aligned. */
  | { t: "div"; align: MdTextAlign; children: MdBlock[] }
  /** A document's `<details>`: `summary` its `<summary>`'s words (none: the shell's own word), `open` whether it starts unfolded. */
  | { t: "details"; open: boolean; summary: MdInline[]; children: MdBlock[] }
  /** A document's GitHub alert: a quote that starts with `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` or `[!CAUTION]`. */
  | { t: "alert"; kind: MdAlertKind; children: MdBlock[] };

/** Deepest nesting of quotes, lists and a document's HTML elements kept; deeper content shows as plain text. */
export const MAX_DEPTH = 8;
/** Most columns of a table drawn; the cells past them are dropped. */
export const MAX_COLUMNS = 64;
/** Most images one document or reply may load (files and web images together); the ones past it are placeholders. */
export const MAX_IMAGES = 64;
/** Largest width or height a document's `<img>` may ask for, in CSS pixels; the image is never wider than its line either. */
export const MAX_IMAGE_SIDE = 2000;
