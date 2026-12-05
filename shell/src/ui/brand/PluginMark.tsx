// A plugin's tangram mark, or an agent's role glyph, as an inline SVG (mockups plugin-avatars): flat
// pieces in a 16×16 box translated by (4, 4) into a 24×24 viewBox, each filled in the tone's colour
// (ink `--av-pair`, accent `--av-pieces`, ground `--av-tile`) and stroked in the tile colour, 1 unit
// wide with mitred joins, so a thin gap shows between pieces. The colours are the CSS variables a
// parent sets with avatarLook.ts's AVATAR_PAINT, so light and dark switch at run time. Decorative.

import type { MarkPiece } from "@bindings/MarkPiece";
import { For } from "solid-js";
import { TONE_FILL, pointsOf } from "./pluginLook";

/** The whole 24×24 box; small tiles use {@link TIGHT_BOX} (the mockup's 1.5 inset at 20 px and under). */
export const FULL_BOX = "0 0 24 24";
export const TIGHT_BOX = "1.5 1.5 21 21";
/** The round badge's box (the mockup's "1 1 22 22"). */
export const BADGE_BOX = "1 1 22 22";

/** The pieces, drawn in order, filling the element they sit in. */
export function PluginMark(props: { pieces: readonly MarkPiece[]; box?: string }) {
  return (
    <svg viewBox={props.box ?? FULL_BOX} aria-hidden="true">
      <g transform="translate(4 4)" stroke="var(--av-tile)" stroke-width="1" stroke-linejoin="miter">
        <For each={props.pieces}>{(piece) => <polygon points={pointsOf(piece)} fill={TONE_FILL[piece.tone]} />}</For>
      </g>
    </svg>
  );
}
