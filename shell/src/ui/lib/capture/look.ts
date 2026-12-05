// `ui-capture`'s look (CaptureVeil, SketchModal), as Tailwind class lists written whole (wiki: UI
// component guidelines, 5). Both are native modal `<dialog>`s in the top layer, above everything
// the shell draws, toasts included. No mockup draws them: they follow the Screenshot plugin's look.
// The veil is dark in both themes (a scrim over a picture, not a surface): its colours are fixed
// values rather than tokens, the theme having no black.

import type { Pen } from "../../../capture/annotations";
import { cx } from "../native";

/** The veil: the whole window, the picture under it, a crosshair to drag with. */
export const VEIL = cx(
  "fixed inset-0 m-0 inline-full block-full max-inline-none max-block-none overflow-hidden border-0 bg-[#000] p-0 text-white",
  "cursor-crosshair touch-none select-none outline-none backdrop:bg-transparent",
);
/** While the window is being captured, the page shows through, dimmed. */
export const VEIL_CAPTURING = "bg-transparent backdrop:bg-backdrop cursor-progress";
/** The picture, where `fitWithin` puts it (its place is set inline: geometry, not a look). */
export const VEIL_PICTURE = "pointer-events-none absolute block";
/** Everything dimmed, before a drag. */
export const VEIL_DIM = "pointer-events-none absolute inset-0 bg-[rgb(0_0_0/0.45)]";
/** The dragged area, clear; all around it dimmed by its shadow. */
export const VEIL_SELECTION = "pointer-events-none absolute border-2 border-white shadow-[0_0_0_200vmax_rgb(0_0_0/0.45)] outline outline-1 outline-[rgb(0_0_0/0.6)]";
/** The hint at the top of the veil. */
export const VEIL_HINT = cx(
  "pointer-events-none absolute inset-bs-4 start-1/2 m-0 -translate-x-1/2 rounded-pill bg-[rgb(0_0_0/0.75)] px-4 py-2 text-sm text-white shadow-pop",
  "max-inline-[calc(100%-2rem)] text-center rtl:translate-x-1/2",
);

/** The sketch modal: a wide box, the picture first, the tools under it. */
export const SKETCH = cx(
  "m-auto flex-col gap-3 overflow-hidden rounded-lg border-0 bg-surface p-4 text-inherit shadow-card",
  "inline-[min(72rem,calc(100%-2*var(--space-4)))] max-block-[calc(100%-2*var(--space-4))] open:flex backdrop:bg-backdrop",
);
export const SKETCH_HEAD = "flex flex-wrap items-baseline gap-x-3 gap-y-1 [&_h2]:m-0 [&_h2]:text-lg";
export const SKETCH_HELP = "m-0 text-sm text-muted";
/** Where the picture is drawn, scaled down to fit; the text being typed sits over it. */
export const SKETCH_STAGE = "relative grid min-block-0 flex-auto place-items-center overflow-hidden rounded-sm bg-surface-2";
export const SKETCH_CANVAS = "block max-block-[calc(100dvh-14rem)] cursor-crosshair touch-none";
/** The text being typed, where it was clicked: its place, size and colour are set inline. */
export const SKETCH_TEXT = cx(
  "absolute m-0 min-inline-[4ch] border border-dashed border-white/80 bg-transparent p-0 font-bold leading-none outline-none",
  "[font-family:sans-serif]",
);
export const SKETCH_BAR = "flex flex-wrap items-center gap-2";
/** Cancel and OK: together at the end of the bar, wrapping as one. */
export const SKETCH_ACTIONS = "ms-auto flex items-center gap-2";
export const SKETCH_GROUP = "m-0 flex flex-wrap items-center gap-1 border-0 p-0";
/** A tool or colour button that is the current one. */
export const SKETCH_PRESSED = "aria-pressed:border-accent aria-pressed:bg-accent-soft aria-pressed:text-accent-text";
/** A colour's swatch: a round button filled with it. */
const SWATCH = "inline-block block-[1.1rem] inline-[1.1rem] rounded-[50%] border border-[rgb(0_0_0/0.3)]";
export const SWATCH_FILL: Record<Pen, string> = {
  red: cx(SWATCH, "bg-[#ff3b30]"),
  yellow: cx(SWATCH, "bg-[#ffcc00]"),
  green: cx(SWATCH, "bg-[#34c759]"),
  blue: cx(SWATCH, "bg-[#0a84ff]"),
};
export const SKETCH_PROBLEM = "m-0 basis-full rounded-sm border border-bad-border bg-bad-bg px-2 py-1 text-sm text-bad-text";
