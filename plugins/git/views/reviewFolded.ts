// A folded file in the Review (the backend's `folded` on a row, shared/review.ts): its tree badge,
// and the right pane's note in place of the diff, with Load diff and the way to the folding rules.

import { el, workspaceLink, type ElementNode } from "@papote/plugin/view";
import type { ReviewFolded } from "../shared/review.ts";
import type { Words } from "./strings.ts";

/** Where the folding rules are: the Git plugin's settings page, at the `reviewFold` setting. */
export function foldRulesHref(): string {
  return `${workspaceLink(["settings", "plugins", "plugin", "git"])}#setting-reviewFold`;
}

/** The quiet badge a folded file's row carries. */
export function foldedBadge(w: Words): ElementNode {
  return el("ui-badge", { tone: "neutral" }, [w.t("rv.folded")]);
}

/** Why the file is folded, in a sentence. */
export function foldedReason(w: Words, folded: ReviewFolded): string {
  if (folded.reason === "pattern") return w.t("rv.folded.pattern", { pattern: folded.pattern ?? "" });
  return w.t(folded.reason === "rename" ? "rv.folded.rename" : "rv.folded.large");
}

/** In place of the diff: the reason, Load diff, and the link to the rules. */
export function foldedNote(w: Words, folded: ReviewFolded, load: () => void): ElementNode[] {
  return [
    el("ui-text", { emphasis: "low" }, [foldedReason(w, folded)]),
    el("ui-row", { gap: 3, align: "center" }, [el("ui-button", { size: "small" }, [w.t("rv.folded.load")], { press: load })]),
    el("ui-link", { href: foldRulesHref() }, [w.t("rv.folded.rules")]),
  ];
}
