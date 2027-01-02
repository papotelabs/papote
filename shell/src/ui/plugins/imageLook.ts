// `ui-image`'s look (mockup files/styles.css, `.img-stage`: the image centred on a checkerboard)
// as Tailwind class lists, and the words it writes, by key: the shell has no i18n layer yet (wiki:
// UI component guidelines, "What exists"); catalog.ts fills them.

import { fill } from "../../state/catalog";
import { FOCUS_INSET } from "../lib/look";
import { cx } from "../lib/native";

/** The widget's box: it takes the room its parent gives, and some while it waits. */
export const IMAGE_BOX = "ui-image flex min-block-[6rem] min-inline-0 flex-[1_1_auto] flex-col";

/** Where the image stands: centred, with room around it as the mockup's stage. */
const STAGE = cx("grid min-block-0 min-inline-0 flex-1 rounded-sm p-4", FOCUS_INSET);
/** `contain`: one cell the size of the stage, the image held within it. */
const STAGE_CONTAIN = "[grid-template:minmax(0,1fr)/minmax(0,1fr)] place-items-center overflow-hidden";
/** `none`: the image at its own size, centred while it fits, scrolled from its start when it does not. */
const STAGE_NONE = "[place-content:safe_center] overflow-auto";
/** The mockup's checkerboard (`.img-stage`), in the theme's surfaces so it follows dark mode. */
export const CHECKER = "[background-image:repeating-conic-gradient(var(--surface-2)_0%_25%,var(--surface)_0%_50%)] [background-position:center] [background-size:18px_18px]";

export function stageClass(fit: "contain" | "none", backdrop: "checker" | "plain"): string {
  return cx(STAGE, fit === "contain" ? STAGE_CONTAIN : STAGE_NONE, backdrop === "checker" ? CHECKER : undefined);
}

/**
 * The cursor of an image whose view takes the pointer (`data-pointer`): a hand to press, a grab to
 * move it (no touch scrolling then: the finger moves the image), a closed grab while it moves.
 */
const POINTER = "data-[pointer=click]:cursor-pointer data-[pointer=drag]:cursor-grab data-[pointer=drag]:touch-none data-[dragging=true]:cursor-grabbing select-none";

export function imgClass(fit: "contain" | "none"): string {
  return cx(fit === "contain" ? "block [max-block-size:100%] [max-inline-size:100%] object-contain" : "block [max-inline-size:none]", POINTER);
}

/** The quiet line while the image comes, and the line in its place when it cannot be shown. */
export const IMAGE_NOTE = "m-auto p-4 text-sm text-muted [overflow-wrap:anywhere]";

const EN = {
  "loading": "Loading the image…",
  "failed": "{label} could not be shown. {message}",
} as const;

/** The text of `key`, its `{name}` placeholders filled from `values`. */
export function imt(key: keyof typeof EN, values: Record<string, string | number> = {}): string {
  return fill(EN[key], values);
}
