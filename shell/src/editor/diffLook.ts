// The diff view's look (`ui-diff`; mockups git/review-redo's diff body, files/edge-states.html's
// compare), as Tailwind class lists, and `@codemirror/merge`'s own elements restyled from the theme
// tokens. Its stylesheet is unlayered and written for a light and a dark editor (`&light`,
// `&dark`); ours is one theme on CSS variables, which CodeMirror takes for light, so whatever the
// library paints as an image (a `background` gradient) must be replaced whole here, in diffTheme:
// a `backgroundColor` alone is drawn under it.

import { EditorView } from "@codemirror/view";
import { cx } from "../ui/lib/native";

const DIFF_BASE = "ui-diff @container relative flex flex-col overflow-clip bg-surface";
/** The widget in its box: a definite height as the editor's, so only the text scrolls. */
export const DIFF = cx(DIFF_BASE, "min-block-[12rem] block-[70dvh] rounded-sm border border-border");
/**
 * The widget with `fill`: no box, the height its parent gives it (a column of bounded height; the
 * page's own `flex` for a diff is overridden). Never taller than the window, so the text still
 * scrolls inside it under a parent that bounds nothing.
 */
export const DIFF_FILL = cx(DIFF_BASE, "min-block-0 max-block-[100dvh] flex-[1_1_0]!");
/** The heads: each side's label over its column (split), or a legend (inline). */
export const DIFF_HEADS = "grid grid-cols-2 border-be border-border bg-surface-2 text-xs";
export const DIFF_HEADS_INLINE = "flex flex-wrap gap-x-4 gap-y-1 border-be border-border bg-surface-2 px-3 py-[0.35rem] text-xs";
export const DIFF_HEAD = "min-inline-0 truncate px-3 py-[0.35rem] font-semibold text-text [&+&]:border-s [&+&]:border-border";
export const DIFF_LEGEND_A = "font-semibold text-bad-text";
export const DIFF_LEGEND_B = "font-semibold text-ok-text";
/** The hunk bar: where the person is among the changes, and in `resolve` the choice. */
export const DIFF_BAR = cx(
  "flex flex-wrap items-center gap-2 border-be border-border px-3 py-[0.3rem] text-xs",
  "data-[resolve]:bg-pending-bg data-[resolve]:text-pending-text data-[resolve]:border-pending-border",
);
export const DIFF_COUNT = "me-auto font-semibold [font-variant-numeric:tabular-nums]";
/** Where CodeMirror mounts; the merge view scrolls inside it. */
export const DIFF_HOST = cx(
  "flex min-block-0 min-inline-0 flex-1 flex-col",
  "[&_.cm-mergeView]:min-block-0 [&_.cm-mergeView]:flex-1 [&_.cm-mergeView]:overflow-auto",
);
/** The host and the change map side by side: the map is the thin strip next to the scroll bar. */
export const DIFF_BODY = "flex min-block-0 min-inline-0 flex-1";
/** The change map: one button per hunk, placed by its line in the file. */
export const DIFF_MAP = "relative flex-none inline-[6px] border-s border-border bg-surface-2";
const DIFF_MARK = "absolute inset-x-0 min-block-[3px] cursor-pointer border-0 p-0 rounded-[1px]";
export const DIFF_MARK_ADDED = cx(DIFF_MARK, "bg-ok-text");
export const DIFF_MARK_REMOVED = cx(DIFF_MARK, "bg-bad-text");
export const DIFF_MARK_MODIFIED = cx(DIFF_MARK, "bg-accent");
export const DIFF_STATE = "m-0 flex flex-col items-start gap-2 p-4 text-sm text-muted [overflow-wrap:anywhere]";

/**
 * A changed word inside a changed line: the tone's ink washed over the line's own colour, as a
 * rounded patch. How much ink is the theme's (`--diff-word`): the most every syntax colour still
 * reads on at 4.5:1, on either tone's patch (test/diffContrast.test.ts). `background` whole, since
 * the library underlines with a gradient.
 */
const word = (tone: "bad" | "ok") => ({ background: `color-mix(in srgb, var(--${tone}-text) var(--diff-word, 13%), transparent)`, borderRadius: "2px" });

/** The gap above and under a fold bar, drawn as a transparent border: a block widget takes no margin. */
const BAR_GAP = "4px solid transparent";

/** `@codemirror/merge`'s marks in the theme's tones: removed in the bad tone, added in the ok tone. */
export const diffTheme = EditorView.theme({
  "&.cm-merge-a .cm-changedLine, .cm-deletedChunk": { backgroundColor: "var(--bad-bg)" },
  "&.cm-merge-b .cm-changedLine, .cm-inlineChangedLine": { backgroundColor: "var(--ok-bg)" },
  "&.cm-merge-a .cm-changedText, .cm-deletedChunk .cm-deletedText": word("bad"),
  "&.cm-merge-b .cm-changedText, .cm-insertedLine .cm-changedText": word("ok"),
  ".cm-insertedLine": { backgroundColor: "var(--ok-bg)" },
  // Comments in `muted` fall under 4.5:1 on the changed-text marks: `text-2` holds it, both themes.
  ".cm-changedLine, .cm-inlineChangedLine, .cm-insertedLine, .cm-deletedChunk": { "--code-comment": "var(--text-2)" },
  ".cm-deletedLine del": { textDecoration: "none" },
  "&.cm-merge-a .cm-changedLineGutter, .cm-deletedLineGutter": { background: "var(--bad-text)" },
  "&.cm-merge-b .cm-changedLineGutter, .cm-changedLineGutter": { background: "var(--ok-text)" },
  // A side with no text (a new file's "Nothing", a deleted one's): the library still marks its one
  // empty line as changed, and unified draws it as a removed line. It has no line: nothing is marked
  // (diffEditors.ts sets the attributes and hides its line number).
  "&[data-diff-empty] .cm-changedLine, &[data-diff-empty] .cm-inlineChangedLine, &[data-diff-empty] .cm-insertedLine": { backgroundColor: "transparent" },
  "&[data-diff-empty] .cm-changedLineGutter, &[data-diff-a-empty] .cm-deletedLineGutter": { background: "none" },
  "&[data-diff-a-empty] .cm-deletedChunk": { display: "none" },
  // A fold of unchanged lines (diffCollapse.ts): how many it hides, then what it reveals. A flat bar:
  // `background` whole replaces merge's near-white gradient, and its `⦚` marks at both ends go.
  ".cm-collapsedLines": {
    display: "flex", flexWrap: "wrap", alignItems: "center", columnGap: "1.1rem", rowGap: "0.1rem", boxSizing: "border-box", minBlockSize: "36px",
    padding: "0.2rem 12px 0.2rem 6px", borderBlock: BAR_GAP, background: "var(--surface-2) padding-box", cursor: "default",
    color: "var(--muted)", fontFamily: "var(--font-sans)", fontSize: "0.75rem", lineHeight: "1.3",
    "&::before, &::after": { content: "none" },
  },
  ".cm-collapsedLines button": {
    font: "inherit", fontWeight: "600", color: "var(--text)", background: "none", border: "0", padding: "0", cursor: "pointer", borderRadius: "2px",
    display: "inline-flex", gap: "0.25em",
    "&:hover": { textDecoration: "underline" },
    "&:focus-visible": { outline: "2px solid var(--accent)", outlineOffset: "2px" },
  },
  // Side b's bar in a split continues side a's: the same boxes, so both are as high, with nothing shown.
  ".cm-collapsedLines[data-quiet] > *": { visibility: "hidden" },
  // The gutter beside a fold bar is part of the bar.
  ".cm-gutterElement.cm-collapsedGutter": { borderBlock: BAR_GAP, background: "var(--surface-2) padding-box" },
});
