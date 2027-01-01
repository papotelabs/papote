// Parts of the Changes pane (pane.ts) drawn from what it holds, with no state of their own: the
// counts under the branch, the note under the commit box, and the message field's rows.

import { el, insert, remove, type ElementNode, type MutationRecord, type ViewSize } from "@papote/plugin/view";
import type { ChangesOk } from "../shared/types.ts";
import type { Words } from "./strings.ts";

/** What the last write came to, under the commit box (a failure is a toast); `publish`: offer to publish the branch. */
export interface Note {
  tone: "success" | "warning";
  text: string;
  publish?: boolean;
  /** A link to the setting that would let the write run. */
  settings?: string;
}

/** The Git plugin's settings at the commit author's name. */
export const AUTHOR_SETTINGS = "papote:settings/plugins/plugin/git#setting-userName";

/** The commit message's rows: two at compact size, where three left the list of files 4.5 rem under the box; three wider. */
export function messageRows(size: ViewSize): number {
  return size === "compact" ? 2 : 3;
}

/** The records that put `node` in place of the child at `index` of `parent`. */
export function replace(parent: ElementNode, index: number, node: ElementNode): MutationRecord[] {
  return [remove(parent, index), insert(parent, index, node)];
}

/** How many files changed, or matched the filter, and whether the list holds them all. */
export function fileCounts(w: Words, changes: ChangesOk, filter: string): ElementNode[] {
  if (changes.files === 0) return [el("ui-text", { emphasis: "low", size: "small" }, [w.t("nothingChanged")])];
  const out: ElementNode[] = [];
  const shown = filter.trim();
  if (shown !== "" && changes.matched === 0) out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("noMatch", { filter: shown })]));
  else if (shown !== "") out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("matchedOf", { matched: changes.matched, total: changes.files })]));
  else out.push(el("ui-text", { emphasis: "low", size: "small" }, [w.plural("files", changes.files)]));
  if (changes.truncated) out.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("listedOf", { listed: changes.listed, total: changes.matched })]));
  if (changes.more) out.push(el("ui-text", { tone: "warning", size: "small" }, [w.t("moreThan")]));
  return out;
}

/** What the last write came to, or that one is running; Publish branch when push found no upstream. */
export function feedback(w: Words, busy: boolean, note: Note | null, publish: () => void): ElementNode<"ui-stack"> {
  const nodes: ElementNode[] = [];
  if (busy) nodes.push(el("ui-text", { emphasis: "low", size: "small" }, [w.t("working")]));
  else if (note !== null) {
    nodes.push(el("ui-text", { tone: note.tone, size: "small" }, [note.text]));
    if (note.publish) nodes.push(el("ui-row", {}, [el("ui-button", { size: "small", icon: "upload", tone: "primary" }, [w.t("publish")], { press: publish })]));
    if (note.settings !== undefined) nodes.push(el("ui-row", {}, [el("ui-link", { href: note.settings }, [w.t("openAuthorSettings")])]));
  }
  return el("ui-stack", { gap: 1 }, nodes);
}
