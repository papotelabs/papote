// The pure drawings of the file pane (filePane.ts): what the body shows besides the editor and the
// rendered document, the head with its marks, and the Text | Rendered options. They read their
// arguments only, so the pane keeps the state and these draw it.

import { el, type ElementNode } from "@papote/plugin/view";
import { edged } from "./box.ts";
import type { FileInfo } from "../shared/types.ts";
import type { Mode } from "./mode.ts";
import type { Strings } from "./strings.ts";

export type Body =
  | { kind: "none" }
  | { kind: "loading" }
  | { kind: "binary" | "too-large"; info: FileInfo }
  | { kind: "editor" }
  /** A Markdown file drawn; `text` null while it loads. */
  | { kind: "rendered"; text: string | null }
  | { kind: "failed"; reason: string };

/** The body that is a line of text or a spinner: every state but the editor and the rendered document. */
export function messageNode(s: Strings, path: string | null, b: Body): ElementNode | null {
  if (path === null || b.kind === "none") return edged(el("ui-text", { emphasis: "low" }, [s.t("pick")]));
  switch (b.kind) {
    case "loading":
      return edged(el("ui-spinner", { label: s.t("loading") }));
    case "binary":
      return edged(el("ui-text", {}, [b.info.type ? s.t("binary", { type: b.info.type, size: s.size(b.info.size) }) : s.t("binaryNoType", { size: s.size(b.info.size) })]));
    case "too-large":
      return edged(el("ui-text", {}, [s.t("tooLarge", { size: s.size(b.info.size), limit: s.megabytes(b.info.maxOpenMB) })]));
    case "failed":
      return edged(el("ui-text", { tone: "danger" }, [s.t("openFailed", { path, reason: b.reason })]));
    case "rendered":
      return b.text === null ? edged(el("ui-spinner", { label: s.t("loading") })) : null;
    case "editor":
      return null;
  }
}

/** The path with its marks: read-only and unsaved. */
export function headNode(s: Strings, path: string, readOnly: boolean, dirty: boolean): ElementNode {
  const marks: ElementNode[] = [];
  if (readOnly) marks.push(el("ui-badge", { icon: "lock" }, [s.t("readOnly")]));
  if (dirty) marks.push(el("ui-badge", { tone: "warning" }, [s.t("unsaved")]));
  return el("ui-row", { gap: 2, align: "center", wrap: true }, [
    el("ui-text", {}, [path]),
    el("ui-copy-button", { text: path, copyLabel: s.t("copyPath"), copiedLabel: s.t("pathCopied"), size: "small" }),
    ...marks,
  ]);
}

export function modeOptions(s: Strings): { value: Mode; label: string }[] {
  return [
    { value: "text", label: s.t("modeText") },
    { value: "rendered", label: s.t("modeRendered") },
  ];
}
