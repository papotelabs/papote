// The veil over a conversation being compacted (CompactingVeil.tsx), as Tailwind class lists; part
// of the conversations panel's look, which re-exports it (look.ts).

import { cx } from "../lib/native";

/** The messages and the composer, which the veil covers; the head and its lines stay out of it. */
export const VEILED = "relative flex min-block-0 flex-1 flex-col";
/** Covered: a stacking context of its own, so nothing under the veil rises over it and the veil's level stays inside. */
export const VEILED_COVERED = "relative isolate flex min-block-0 flex-1 flex-col";
/** The messages' part and the composer's: no box of their own, so both are laid out as without it. */
export const VEILED_PART = "contents";
/** The composer held while the veil is lifted: dimmed, as a disabled control is. */
export const VEILED_HELD = "contents [&>*]:opacity-50";
/**
 * The veil's live region, by what it shows. `off`: in the page with nothing drawn, so the veil is
 * announced when it comes. `veil`: the theme's background, see-through and blurred, over the
 * messages and the composer, its words centred; in the theme's own colours, so it sits with both
 * the light and the dark palette. `lifted`: one line above the composer.
 */
export const VEIL: Record<"off" | "veil" | "lifted", string> = {
  off: "sr-only",
  veil: cx(
    "absolute inset-0 z-30 flex flex-col items-center justify-center overflow-auto p-4 text-center text-text",
    "bg-bg/70 backdrop-blur-[3px]",
  ),
  lifted: "flex flex-none flex-wrap items-center gap-2 border-bs border-border bg-surface-2 px-3 py-1 text-xs text-muted",
};
/** The veil's words, in a column no wider than a short line. */
export const VEIL_BOX = "flex max-inline-full inline-[20rem] flex-col items-center gap-2";
export const VEIL_TITLE = "m-0 text-sm font-semibold";
export const VEIL_DETAIL = "m-0 text-xs text-muted tabular-nums";
/** The bar across the column; the button a step under it. */
export const VEIL_BAR = "self-stretch";
export const VEIL_LIFT = "mbs-2";
/** The lifted veil's line: its words take the room, Show veil ends it. */
export const VEIL_LIFTED_TEXT = "m-0 min-inline-0 flex-1 tabular-nums";
