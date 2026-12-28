// The diff view's look (`ui-diff`; mockup files/edge-states.html's compare, `.cmp`, `.cmp-head`,
// `.cmp-hunk`), as Tailwind class lists, and `@codemirror/merge`'s own elements restyled from the
// theme tokens (its stylesheet is unlayered, so the colours go in a CodeMirror theme, diffTheme).

import { EditorView } from "@codemirror/view";
import { cx } from "../ui/lib/native";

/** The widget: a definite height as the editor's, so only the text scrolls. */
export const DIFF = cx(
  "ui-diff @container relative flex min-block-[12rem] block-[70dvh] flex-col overflow-clip",
  "rounded-sm border border-border bg-surface",
);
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

/** `@codemirror/merge`'s marks in the theme's tones: removed in the bad tone, added in the ok tone. */
export const diffTheme = EditorView.theme({
  "&.cm-merge-a .cm-changedLine, .cm-deletedChunk": { backgroundColor: "var(--bad-bg)" },
  "&.cm-merge-b .cm-changedLine, .cm-inlineChangedLine": { backgroundColor: "var(--ok-bg)" },
  "&.cm-merge-a .cm-changedText, .cm-deletedChunk .cm-deletedText": { background: "color-mix(in srgb, var(--bad-text) 22%, transparent)" },
  "&.cm-merge-b .cm-changedText, .cm-insertedLine .cm-changedText": { background: "color-mix(in srgb, var(--ok-text) 22%, transparent)" },
  ".cm-insertedLine": { backgroundColor: "var(--ok-bg)" },
  // Comments in `muted` fall under 4.5:1 on the changed-text marks: `text-2` holds it, both themes.
  ".cm-changedLine, .cm-inlineChangedLine, .cm-insertedLine, .cm-deletedChunk": { "--code-comment": "var(--text-2)" },
  ".cm-deletedLine del": { textDecoration: "none" },
  "&.cm-merge-a .cm-changedLineGutter, .cm-deletedLineGutter": { background: "var(--bad-text)" },
  "&.cm-merge-b .cm-changedLineGutter, .cm-changedLineGutter": { background: "var(--ok-text)" },
  // A flat bar: `background` replaces merge's gradient, and its `⦚` marks at both ends go.
  ".cm-collapsedLines": {
    color: "var(--muted)", background: "var(--surface-2)", fontFamily: "var(--font-sans)", fontSize: "0.75rem",
    padding: "0.2rem var(--space-3)", display: "flex", gap: "var(--space-3)", cursor: "default",
    "&::before, &::after": { content: "none" },
  },
  ".cm-collapsedLines button": {
    font: "inherit", color: "inherit", background: "none", border: "0", padding: "0", cursor: "pointer",
    display: "inline-flex", gap: "0.25em",
    "&:hover, &:focus-visible": { color: "var(--text)", textDecoration: "underline" },
  },
});
