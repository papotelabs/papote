// The words of the `file` card (`papote.show_file`): the files an agent shows the person. English
// catalogue in the pattern of fileStrings.ts (the shell has no i18n layer yet).

import { catalogue } from "./catalog";

const EN = {
  /** The card's accessible name (one file, then several). */
  "card.one": "File shown by the agent: {name}",
  "card.many": "{count} files shown by the agent",
  /** The list of file chips. */
  "list": "Files",
  /** An image's alt text and its larger view's title. */
  "image.alt": "{name}",
  /** An image still being fetched. */
  "image.loading": "{name}: loading",
  /** An image the server no longer has, or that could not be fetched now. */
  "image.gone": "{name}: no longer available",
  "image.failed": "{name}: could not be loaded",
  /** A chip's button: saves the file. */
  "chip.save": "Save {name}",
  "chip.saving": "Saving {name}…",
  "chip.failed": "{name} could not be saved: {error}",
  /** A chip's size and type, as read aloud. */
  "chip.detail": "{type}, {size}",
  /** A file's kind in words, from its MIME type (never the type itself). */
  "kind.text": "Text",
  "kind.markdown": "Markdown",
  "kind.csv": "Table (CSV)",
  "kind.html": "Web page",
  "kind.code": "Code",
  "kind.json": "JSON",
  "kind.image": "Image",
  "kind.pdf": "PDF",
  "kind.audio": "Audio",
  "kind.video": "Video",
  "kind.archive": "Archive",
  "kind.font": "Font",
  "kind.file": "File",
} as const;

export type FileCardStringKey = keyof typeof EN;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export const fcs = catalogue(EN).t;

const ARCHIVES = new Set(["zip", "x-tar", "gzip", "x-gzip", "x-7z-compressed", "vnd.rar", "x-rar-compressed", "x-bzip2", "x-xz", "zstd"]);
const CODE = new Set(["javascript", "x-javascript", "typescript", "x-typescript", "x-python", "x-rust", "x-sh", "x-shellscript", "xml", "x-yaml", "yaml", "toml", "css"]);

/** A file's kind in words for its MIME type: "Text", "Image", "PDF"…; "File" when it says nothing known. */
export function fileKind(mime: string): string {
  const [type = "", rawSub = ""] = mime.toLowerCase().split(";")[0]?.trim().split("/") ?? [];
  const sub = rawSub.trim();
  if (type === "image") return fcs("kind.image");
  if (type === "audio") return fcs("kind.audio");
  if (type === "video") return fcs("kind.video");
  if (type === "font") return fcs("kind.font");
  if (sub === "pdf") return fcs("kind.pdf");
  if (sub === "json" || sub.endsWith("+json")) return fcs("kind.json");
  if (sub === "markdown" || sub === "x-markdown") return fcs("kind.markdown");
  if (sub === "csv") return fcs("kind.csv");
  if (sub === "html" || sub === "xhtml+xml") return fcs("kind.html");
  if (CODE.has(sub)) return fcs("kind.code");
  if (ARCHIVES.has(sub)) return fcs("kind.archive");
  if (type === "text") return fcs("kind.text");
  return fcs("kind.file");
}
