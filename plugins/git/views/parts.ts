// Pieces the Changes pane and the Git tab both draw: the branch line, a status letter, and the
// notice of a repository Git cannot read (wiki: Git plugin › Edge states); and how both read again
// on Git's notices.

import { el, onViewEvent, type ElementNode, type Tone } from "@papote/plugin/view";
import type { Changes, ChangesOk } from "../shared/types.ts";
import type { Words } from "./strings.ts";

/** The branch, or "detached at …", or "no commits yet", with ahead and behind. */
export function branchLine(w: Words, changes: ChangesOk): ElementNode {
  const name = changes.branch ?? w.t("noBranch");
  let label = w.t("branch", { branch: name });
  if (changes.unborn) label = w.t("unborn", { branch: name });
  else if (changes.detached) label = w.t("detached", { head: changes.head ?? "" });
  const parts: ElementNode[] = [el("ui-chip", { tone: changes.detached ? "warning" : "neutral" }, [label])];
  if (changes.ahead) parts.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("ahead", { count: changes.ahead })]));
  if (changes.behind) parts.push(el("ui-text", { size: "small", emphasis: "low" }, [w.t("behind", { count: changes.behind })]));
  return el("ui-row", { gap: 1, align: "center", wrap: true }, parts);
}

/** A status letter as a badge: `M`, `A`, `UU`… */
export function letterBadge(letter: string, tone: Tone): ElementNode {
  return el("ui-badge", { tone }, [letter]);
}

/** What a status letter means, in words (`M: modified`). */
export function letterMeaning(w: Words, letter: string): string {
  const first = letter.length > 1 ? "U" : letter;
  return w.t("letterLabel", { letter, meaning: w.maybe(`letter.${first}`, letter) });
}

/** The notice of a repository Git cannot read: what, what to do, and git's own sentence. */
export function stateNotice(w: Words, changes: Exclude<Changes, ChangesOk>): ElementNode[] {
  const hint = w.maybe(`hint.${changes.state}`, "");
  const nodes: ElementNode[] = [el("ui-text", { emphasis: "high", tone: changes.state === "timeout" || changes.state === "failed" ? "danger" : "neutral" }, [w.maybe(`state.${changes.state}`, changes.state)])];
  if (hint !== "") nodes.push(el("ui-text", { size: "small" }, [hint]));
  nodes.push(el("ui-text", { size: "small", emphasis: "low" }, [changes.message]));
  return nodes;
}

/** A view that reads the repository's changes: the reads still out, and what it last read. */
export interface ChangesReader {
  readonly reading: number;
  readonly fingerprint: string | null;
  load(): Promise<void>;
}

/**
 * Reads again on Git's notices, unless a read is out: `changes` with a fingerprint the view has not
 * seen (another of Git's views read something new), and `branch` (a branch switched, created or
 * fetched: the files may differ now).
 */
export function readOnNotices(reader: () => ChangesReader | null): void {
  onViewEvent("changes", (data) => {
    const view = reader();
    const fingerprint = typeof data === "object" && data !== null ? (data as Record<string, unknown>).fingerprint : null;
    if (view?.reading === 0 && fingerprint !== view.fingerprint) void view.load();
  });
  onViewEvent("branch", () => {
    const view = reader();
    if (view?.reading === 0) void view.load();
  });
}
