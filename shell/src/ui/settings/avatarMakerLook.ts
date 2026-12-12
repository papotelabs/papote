// The avatar configurator's look (AvatarMaker.tsx, AvatarBoard.tsx), as Tailwind class lists, each
// written whole. The two columns wrap by their own basis, so the dialog stacks them when it is narrow
// without a window query.

/** The board and the side column, side by side while both fit. */
export const MAKER_BODY = "flex flex-wrap items-start gap-4";
/** The board's column: never narrower than a usable board. */
export const MAKER_BOARD_COL = "flex min-inline-0 flex-[1_1_16rem] flex-col gap-2";
/** The side column: previews, the selected piece's tools, the colouring, the starting figures. */
export const MAKER_SIDE = "flex min-inline-0 flex-[1_1_13rem] flex-col gap-3 [&_h3]:text-xs [&_h3]:font-semibold [&_h3]:text-muted";

/** The board: a square on the tile's colour, its keyboard focus ringed (the pieces are SVG). */
export const BOARD = "block aspect-square inline-full max-inline-[24rem] touch-none select-none rounded-md bg-(--av-tile) outline-offset-2 has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-accent";
/** The frame the avatar shows, dashed. */
export const BOARD_FRAME = "fill-none stroke-border-strong [stroke-dasharray:0.25_0.2]";
/** A piece: grabbed with the pointer, no outline of the browser's (the selection ring shows focus). */
export const BOARD_PIECE = "cursor-grab outline-none active:cursor-grabbing";
/** The ring round the selected piece. */
export const BOARD_SELECTED = "pointer-events-none fill-none stroke-accent";

/** A row of things side by side, wrapping. */
export const MAKER_ROW = "flex flex-wrap items-center gap-2";
/** The previews, bottom-aligned so the sizes compare. */
export const MAKER_PREVIEWS = "flex flex-wrap items-end gap-3";
/** A line under the board: the selected piece, the overlap hint. */
export const MAKER_NOTE = "text-xs text-muted";
/** The overlap hint: its two lines kept even when empty, so the dialog does not grow and slide the board under a drag when it appears. */
export const MAKER_HINT = "min-block-[2lh] text-xs text-muted";
/** A starting figure's button: just its tile. */
export const MAKER_FIGURE = "p-[0.2rem]!";
/** The footer: what went wrong, then Cancel and Save at the end. */
export const MAKER_FOOT = "flex flex-wrap items-center justify-end gap-2";
