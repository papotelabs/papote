// The pure drawings of the file pane (filePane.ts): what the body shows besides the editor, the
// rendered document, the image and the PDF (one too large to preview says so under the binary line),
// the header's mark, the switch's options (Text | Rendered, Code | Preview for an SVG) and the
// line over a view of the saved file. They read their arguments only, so the pane keeps the state
// and these draw it.

import { MAX_IMAGE_BYTES, MAX_PDF_BYTES } from "@papote/plugin";
import { el, type ElementNode, type PageHeaderBadge } from "@papote/plugin/view";
import { edged } from "./box.ts";
import { isImageTooLarge, isPdfTooLarge, type FileInfo } from "../shared/types.ts";
import type { Mode } from "./mode.ts";
import { isSent, sentTitle } from "./sent.ts";
import type { Strings } from "./strings.ts";

export type Body =
  | { kind: "none" }
  | { kind: "loading" }
  | { kind: "binary" | "too-large"; info: FileInfo }
  | { kind: "editor" }
  /** A Markdown file drawn; `text` null while it loads. `gone`: it could not be read, being no longer on disk. */
  | { kind: "rendered"; text: string | null; gone?: true }
  /** An image previewed (imagePreview.ts): a raster image, or an SVG shown as Preview. */
  | { kind: "image" }
  /** A PDF shown (pdfPreview.ts). */
  | { kind: "pdf" }
  /** A text a reply was sent (sent.ts) that cannot be shown: Papote kept none, or Files no longer has it. */
  | { kind: "absent"; why: "not-stored" | "unknown" }
  /** `gone`: no longer on disk, said plainly with a way on (`close`, messageNode). */
  | { kind: "failed"; reason: string; gone?: true };

/** The body that is a line of text or a spinner: every state but the editor and the rendered document. `close`: closes the file's tab. */
export function messageNode(s: Strings, path: string | null, b: Body, close?: () => void): ElementNode | null {
  if (path === null || b.kind === "none") return edged(el("ui-text", { emphasis: "low" }, [s.t("pick")]));
  switch (b.kind) {
    case "loading":
      return edged(el("ui-spinner", { label: s.t("loading") }));
    case "binary": {
      const line = el("ui-text", {}, [b.info.type ? s.t("binary", { type: b.info.type, size: s.size(b.info.size) }) : s.t("binaryNoType", { size: s.size(b.info.size) })]);
      const why = isImageTooLarge(b.info)
        ? s.t("imageTooLarge", { limit: s.size(MAX_IMAGE_BYTES) })
        : isPdfTooLarge(b.info) ? s.t("pdfTooLarge", { limit: s.size(MAX_PDF_BYTES) }) : null;
      if (why === null) return edged(line);
      return edged(el("ui-stack", { gap: 1 }, [line, el("ui-text", { emphasis: "low" }, [why])]));
    }
    case "too-large":
      return edged(el("ui-text", {}, [s.t("tooLarge", { size: s.size(b.info.size), limit: s.megabytes(b.info.maxOpenMB) })]));
    case "absent":
      return edged(el("ui-text", {}, [s.t(b.why === "not-stored" ? "sentNotStored" : "sentUnknown")]));
    case "failed":
      if (b.gone) return edged(el("ui-stack", { gap: 2, align: "start" }, [el("ui-text", {}, [s.t("openGone", { path })]), ...(close ? [el("ui-button", { size: "small" }, [s.t("closeTab")], { press: close })] : [])]));
      return edged(el("ui-text", { tone: "danger" }, [s.t("openFailed", { path: isSent(path) ? sentTitle(path, s) : path, reason: b.reason })]));
    case "rendered":
      return b.text === null ? edged(el("ui-spinner", { label: s.t("loading") })) : null;
    case "editor":
    case "image":
    case "pdf":
      return null;
  }
}

/** Why a file open in the editor's window mode is read-only: its size over Files' setting (`info` as `file.info` gave it). */
export function overLimit(s: Strings, info: FileInfo | null): string {
  return info === null ? s.t("overLimitPlain") : s.t("overLimit", { size: s.size(info.size), limit: s.megabytes(info.maxOpenMB) });
}

/** A Markdown file with no text, or `gone` from disk, Rendered: says so, and offers Text (`toText`), where its text is. */
export function emptyDocNode(s: Strings, toText: () => void, gone = false): ElementNode {
  const [title, text, edit] = gone ? ["goneDoc", "goneDocText", "goneDocEdit"] as const : ["emptyDoc", "emptyDocText", "emptyDocEdit"] as const;
  return edged(el("ui-empty", { icon: "file-text", title: s.t(title), text: s.t(text), compact: true }, [el("ui-button", { size: "small" }, [s.t(edit)], { press: toText })]));
}

/** The body of a file in `mode`: a Markdown file Rendered, an SVG as its Preview (`image`), else the editor. */
export function bodyOf(mode: Mode | null, image: boolean): Body {
  if (mode !== "rendered") return { kind: "editor" };
  return image ? { kind: "image" } : { kind: "rendered", text: null };
}

/** A body the switch moves between: the editor, a rendered document, an SVG's preview. */
export const switchable = (b: Body): boolean => b.kind === "editor" || b.kind === "rendered" || b.kind === "image";

/** The line over a file shown as last saved while it has unsaved edits (Rendered, an SVG's Preview); none otherwise. */
export function unsavedNote(s: Strings, b: Body): ElementNode | null {
  if (b.kind !== "rendered" && b.kind !== "image") return null;
  return el("ui-text", { tone: "warning" }, [s.t(b.kind === "image" ? "previewUnsaved" : "renderedUnsaved")]);
}

/** The file's mark, the header's badge: Unsaved, else Read-only, else none. */
export function markOf(s: Strings, readOnly: boolean, dirty: boolean): PageHeaderBadge | null {
  if (dirty) return { label: s.t("unsaved"), tone: "warning" };
  return readOnly ? { label: s.t("readOnly") } : null;
}

/** The switch's options: Text | Rendered for Markdown, Code | Preview for an SVG (`svg`). */
export function modeOptions(s: Strings, svg = false): { value: Mode; label: string }[] {
  return [
    { value: "text", label: s.t(svg ? "modeCode" : "modeText") },
    { value: "rendered", label: s.t(svg ? "modePreview" : "modeRendered") },
  ];
}

/** The switch's name. */
export const modeLabel = (s: Strings, svg: boolean): string => s.t(svg ? "svgModeLabel" : "modeLabel");
