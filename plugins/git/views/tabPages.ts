// Pages of the Git tab drawn from what it holds, with no state of their own: the header of a page
// being read over a spinner, and the overview's body.

import { el, type ElementNode } from "@papote/plugin/view";
import type { ChangesOk } from "../shared/types.ts";
import type { Place } from "./model.ts";
import { pageHead, type Page } from "./parts.ts";
import { shortRef } from "./reviewModel.ts";
import type { Words } from "./strings.ts";

export type TabMode = "overview" | "blame" | "conflict" | "diff" | "compare" | "review";

/**
 * The header of a review, a comparison or a file being read, over a spinner; null for the
 * overview, which draws the history it holds, and a blame, which draws its own. A file waits for
 * the status read again: the one held may not list it yet.
 */
export function pendingPage(w: Words, place: Place, mode: TabMode): Page | null {
  const target = place.review ?? null;
  if (mode === "review" && target !== null) {
    const title = place.fromHistory === true && target.source.kind === "branches" ? w.t("rv.commit.title", { short: shortRef(target.source.head) }) : w.t("rv.diff.title");
    return { head: pageHead({ title }), body: [el("ui-spinner", { label: w.t("rv.loading") })] };
  }
  if (mode === "diff" || mode === "conflict") return { head: pageHead({ title: place.path, truncate: "middle" }), body: [el("ui-spinner", { label: w.t("loading") })] };
  if (mode !== "compare") return null;
  const head = pageHead(place.path === "" ? { title: w.t("cmp.title") } : { title: place.path, truncate: "middle" });
  return { head, body: [el("ui-spinner", { label: w.t("cmp.loading") })] };
}

/** The overview's body: how many files changed, that the tab only reads, then the history. */
export function overviewBody(w: Words, changes: ChangesOk, history: ElementNode[]): ElementNode[] {
  return [
    el("ui-text", {}, [changes.files === 0 ? w.t("overviewClean") : `${w.plural("files", changes.files)}. ${w.t("overviewHint")}`]),
    el("ui-text", { emphasis: "low", size: "small" }, [w.t("readOnlyNote")]),
    ...history,
  ];
}
