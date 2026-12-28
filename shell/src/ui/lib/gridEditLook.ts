// The looks of an editable grid's parts (GridEditParts.tsx), from the mockup's dashboard-edit page
// (`.db-handle`, `.db-grip`, `.db-ghost`, `.db-picked`, `.db-keys`), every class written whole.

import { cx } from "./native";

/** The move handle: a grip, then the title's text, as a quiet button with a grab cursor. */
export const GRID_HANDLE = cx(
  "ui-grid-handle inline-flex min-inline-0 max-inline-full cursor-grab items-center gap-1 rounded-sm border-0 bg-transparent ps-[0.1rem] pe-[0.3rem] py-[0.1rem]",
  "text-start font-[inherit] text-[inherit] hover:bg-surface-2 active:cursor-grabbing",
);
/** The handle's grip: six dots in the muted text colour, darker on hover. */
export const GRID_HANDLE_GRIP = "shrink-0 text-muted opacity-70 [.ui-grid-handle:hover_&]:opacity-100";
/** The handle's text, cut with an ellipsis where the handle ends. */
export const GRID_HANDLE_LABEL = "min-inline-0 truncate";
/** The handle outside an editable grid: its text alone, a block so a heading around it cuts it too. */
export const GRID_HANDLE_TEXT = "ui-grid-handle block min-inline-0 truncate";
/** The handle while its cell is picked up by the keyboard. */
export const GRID_HANDLE_PICKED = "relative z-[5] bg-surface outline-2 outline-offset-1 outline-accent";

/** The grip while the keyboard holds it: a ring only, so it stays in its corner. */
export const GRID_GRIP_PICKED = "outline-2 outline-offset-2 outline-accent";

/** The corner grip: two diagonal strokes, 16px, at the cell's end corner. */
export const GRID_GRIP = cx(
  "ui-grid-grip absolute z-[3] inline-[16px] block-[16px] inset-be-[2px] end-[2px] cursor-nwse-resize rounded-[3px] border-0 p-0 hover:bg-surface-2",
  "bg-[linear-gradient(135deg,transparent_45%,var(--border-strong)_45%_55%,transparent_55%_70%,var(--border-strong)_70%_80%,transparent_80%)]",
  "rtl:-scale-x-100 rtl:cursor-nesw-resize",
);

/** The outline of where the cell would go: dashed in the accent, its word in a pill. */
export const GRID_OUTLINE = cx(
  "ui-grid-outline pointer-events-none relative z-[4] flex rounded-md p-2 [grid-column:var(--cell-col)] [grid-row:var(--cell-row)]",
);
/**
 * Where the word sits in the outline. A move's at the top start, over the place it would take. A
 * resize's outline starts on the cell itself, whose title is at the top start and whose grip is in
 * the end corner: its word goes to the bottom start, clear of both.
 */
export const GRID_OUTLINE_WORD_AT = { move: "items-start", resize: "items-end" } as const;
/** Hidden in the one-column layout, which a grid with `fold: false` never has. */
export const GRID_OUTLINE_FOLD = "@max-regular/grid:hidden";
export const GRID_OUTLINE_LOOK = {
  fits: "border-2 border-dashed border-accent bg-[color-mix(in_srgb,var(--accent)_8%,transparent)]",
  refused: "border-2 border-dotted border-bad-text bg-[repeating-linear-gradient(135deg,var(--bad-bg)_0_7px,transparent_7px_14px)]",
} as const;
export const GRID_OUTLINE_WORD = {
  fits: "inline-flex items-center gap-1 rounded-pill border border-accent bg-surface px-2 py-[0.1rem] text-xs font-semibold whitespace-nowrap text-accent-text",
  refused: "inline-flex items-center gap-1 rounded-pill border border-bad-border bg-bad-bg px-2 py-[0.1rem] text-xs font-semibold whitespace-nowrap text-bad-text",
} as const;

/** The cell being moved: it stays where it is, marked, until the drop. */
export const GRID_CELL_PICKED = "outline-2 outline-offset-[-2px] outline-accent rounded-md";

/**
 * The keys, shown in the picked cell while the keyboard moves or resizes it: under the cell's head
 * (one 2.3rem row and its divider), so the title stays read.
 */
export const GRID_KEYS = cx(
  "ui-grid-keys pointer-events-none absolute z-[21] inset-bs-[2.6rem] start-[0.4rem] max-inline-[calc(100%-0.8rem)]",
  "rounded-sm bg-text px-2 py-[0.35rem] text-xs text-surface shadow-lg",
);
/**
 * The outline's word, said in the keys note instead of the outline, as its first line: a resize by
 * the keyboard. A cell of one row has no room for its title, the note and a word at the outline's
 * bottom, so the note would cover the word.
 */
export const GRID_KEYS_WORD = "block font-semibold";
