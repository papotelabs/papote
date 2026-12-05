// Papote's mark, the classic seven-piece tangram square, and its wordmark, as inline SVG (logo
// mockup, card 3c: symbols i-tg and f6a). Two colours: --logo-ink (plum, cream on dark) on the two
// large triangles, --logo-acc (tangerine) on the five others; a thin gap in --logo-ground, the
// colour behind the mark, which a parent sets where it is not var(--surface).

import { For } from "solid-js";
import { inked } from "./tangram";
import { LOGO_SQUARE, PIECES, shapePoints } from "./tangramFigures";
import { cx } from "../lib/native";

/** The square's pieces with their places and colours: fixed, so worked out once. */
const LOGO_PIECES = PIECES.map((piece, i) => {
  const [x, y, a] = LOGO_SQUARE[i] ?? [0, 0, 0];
  return { points: shapePoints(piece.shape), transform: `translate(${x} ${y}) rotate(${a})`, inked: inked("plumPair", piece.id) };
});

/** The tangram square. Decorative unless given a label. */
export function Logo(props: { size?: number; label?: string; class?: string }) {
  const size = () => props.size ?? 24;
  // The gap is 2.4 % of the square, as in the mockup; none at 16 px and below, where it would blur.
  const gap = () => (size() <= 16 ? 0 : 0.24);
  return (
    <svg
      class={cx("block flex-none", props.class)}
      width={size()}
      height={size()}
      viewBox="0 0 8 8"
      role={props.label ? "img" : undefined}
      aria-label={props.label}
      aria-hidden={props.label ? undefined : "true"}
      data-logo="mark"
    >
      <g stroke="var(--logo-ground, var(--surface))" stroke-width={gap()} stroke-linejoin="round">
        <For each={LOGO_PIECES}>
          {(piece) => <polygon points={piece.points} transform={piece.transform} fill={piece.inked ? "var(--logo-ink)" : "var(--logo-acc)"} />}
        </For>
      </g>
    </svg>
  );
}

/**
 * The word "papote", its "o" a tangerine speech bubble with its tail at the bottom left. Its box is
 * the mark's: from the t's top to the bowls' bottom, so a Logo and a Wordmark of the same height
 * stand side by side as the mockup's lockup does; the p's descender hangs below the box.
 */
export function Wordmark(props: { height?: number; class?: string }) {
  const height = () => props.height ?? 24;
  // viewBox: x 5.5 (the p's stem edge) to 262.5 (the e's), y 7.5 (the t's top) to 65.5 (the baseline).
  const width = () => Math.round(((height() * 257) / 58) * 100) / 100;
  return (
    <svg
      class={cx("flex-none overflow-visible", props.class)}
      width={width()}
      height={height()}
      viewBox="5.5 7.5 257 58"
      aria-hidden="true"
      data-logo="wordmark"
    >
      <g fill="none" stroke="var(--logo-ink)" stroke-width="11" stroke-linecap="round" stroke-linejoin="round">
        <path d="M11 25.5 V74" /><circle cx="25.5" cy="40" r="14.5" />
        <circle cx="71.5" cy="40" r="14.5" /><path d="M86 25.5 V54.5" />
        <path d="M107 25.5 V74" /><circle cx="121.5" cy="40" r="14.5" />
        <path d="M203 13 V45.5 Q203 54.5 213 54.5 M194 25.5 H212" />
        <path d="M227.5 40 H256.5 A14.5 14.5 0 1 0 252.25 50.25" />
      </g>
      <circle cx="167.5" cy="40" r="14.5" fill="none" stroke="var(--logo-acc)" stroke-width="11" />
      <path d="M152.1 47.2 L160.3 55.4 L147.5 64 Z" fill="var(--logo-acc)" stroke="var(--logo-acc)" stroke-width="3" stroke-linejoin="round" />
    </svg>
  );
}
