// What stands in place of a diff over the setting Largest diff shown (`maxDiffKB`), or one that
// surely cannot be drawn, for the Git tab, a comparison and the Review screen: Load the diff, or,
// past what `ui-diff` draws at all, why it cannot be drawn and Open in editor when the file is on
// disk (QA: Load the diff on a file over 2 MB ended on "too large to compare here" and nothing else).

import { el, formats, type ElementNode } from "@papote/plugin/view";
import { editorHref } from "./model.ts";
import type { Words } from "./strings.ts";

/**
 * The most `ui-diff` draws, both sides' text together, in UTF-16 units: the shell's
 * `DIFF_MAX_CHARS` (shell/src/editor/diffSides.ts), which the SDK does not export, so it is written
 * here too.
 */
export const DRAWN_MAX = 2 * 1024 * 1024;

/** The most the backend reads of one side (backend/src/sides.rs `SIDE_MAX`, bytes): a side over it is not read at all. */
export const SIDE_MAX = 2 * 1024 * 1024;

/**
 * The sides' sizes are bytes, the shell's limit UTF-16 units: UTF-8 takes at most 3 bytes for a
 * unit, so only a pair over 3 times the limit surely has more units than it. Between the two the
 * shell tries, and says the size and the limit itself when the pair is over.
 */
const SURELY_OVER = 3 * DRAWN_MAX;

/** What the note needs of a file's diff: its limit and its two sides' sizes (null: no file there). */
export interface SizedDiff {
  maxDiffKB: number;
  a: { size: number | null };
  b: { size: number | null };
}

/** Both sides' bytes together. */
export function pairSize(f: SizedDiff): number {
  return (f.a.size ?? 0) + (f.b.size ?? 0);
}

/** Whether the pair surely cannot be drawn: a side the backend does not read, or more text than `ui-diff` draws whatever the characters. */
export function overDrawn(f: SizedDiff): boolean {
  return (f.a.size ?? 0) > SIDE_MAX || (f.b.size ?? 0) > SIDE_MAX || pairSize(f) > SURELY_OVER;
}

/** Whether a note stands in the diff's place: a pair that surely cannot be drawn (whatever the setting, or Load the diff), or one over the setting not asked for. */
export function heldBack(f: SizedDiff & { tooLarge: boolean }, forced: boolean): boolean {
  return overDrawn(f) || (f.tooLarge && !forced);
}

/**
 * The note in place of the diff of `path` (`heldBack`): Load the diff (`load`) while `ui-diff` may
 * draw it; past that, why not, and Open in editor on `editor` (null: no file on disk to open, a
 * deletion or a commit's blob).
 */
export function tooLargeNote(w: Words, path: string, f: SizedDiff, load: () => void, editor: string | null): ElementNode[] {
  if (!overDrawn(f)) {
    return [el("ui-text", {}, [w.t("tooLarge", { path, limit: f.maxDiffKB })]), el("ui-row", {}, [el("ui-button", { size: "small" }, [w.t("loadDiff")], { press: load })])];
  }
  const size = formats(w.locale);
  const out: ElementNode[] = [el("ui-text", {}, [w.t("tooLargeToDraw", { path, size: size.bytes(pairSize(f)), max: size.bytes(DRAWN_MAX) })])];
  if (editor !== null) out.push(el("ui-row", {}, [el("ui-link", { href: editorHref(editor) }, [w.t("openInEditor")])]));
  return out;
}
