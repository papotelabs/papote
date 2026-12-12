// A tangram figure for an empty state (logo mockup, empty-states.html): the logo's seven pieces in
// Papote's own colours (the pair in --logo-ink, plum or cream on dark; the five others tangerine),
// with thin gaps in the colour behind. It glides in from the square once, then holds still; under
// reduced motion it is simply there. One figure per screen (state/emptyFigure.ts): a figure that
// loses its claim to a larger empty area draws nothing.

import { For, Show, createSignal, onCleanup, onMount, untrack } from "solid-js";
import { claimFigure, type EmptyArea } from "../../state/emptyFigure";
import { et, type EmptyStringKey } from "../../state/emptyStrings";
import { cx } from "../lib/native";
import { FIGURE_GROUND, FIGURE_MIRROR, FIGURE_SIZE, FIGURE_SVG } from "./emptyLook";
import { poseTransform, settleAll, squarePoses, type Pose } from "./tangram";
import { COLOURINGS, FIGURES, FRAME, PIECES, SLIPPED_SQUARE, shapePoints, type Arrangement } from "./tangramFigures";

export type EmptyFigureName = "cat" | "house" | "arrow" | "fish" | "swan" | "slip";

const LABEL: Record<EmptyFigureName, EmptyStringKey> = {
  cat: "figure.cat",
  house: "figure.house",
  arrow: "figure.arrow",
  fish: "figure.fish",
  swan: "figure.swan",
  slip: "figure.slip",
};

const REDUCED = "(prefers-reduced-motion: reduce)";
const prefersLessMotion = () => typeof window !== "undefined" && typeof window.matchMedia === "function" && window.matchMedia(REDUCED).matches;

function arrangementOf(name: EmptyFigureName): Arrangement | null {
  return name === "slip" ? SLIPPED_SQUARE : FIGURES[name]?.places ?? null;
}

/** The figure's poses, each written to turn the least from the square it glides out of. */
function posesOf(name: EmptyFigureName, from: readonly Pose[]): readonly Pose[] {
  const places = arrangementOf(name);
  if (places === null) return from;
  return settleAll(from, places.map(([x, y, a]) => ({ x, y, a, s: 1 as const })));
}

function Figure(props: { name: EmptyFigureName; size: keyof typeof FIGURE_SIZE; ground: keyof typeof FIGURE_GROUND; turn?: number }) {
  const square = squarePoses(0, false);
  const final = () => posesOf(props.name, square);
  const [settled, setSettled] = createSignal(prefersLessMotion());
  onMount(() => {
    if (settled()) return;
    // Two frames: the square is painted first, so the pieces have somewhere to glide from.
    let frame = requestAnimationFrame(() => { frame = requestAnimationFrame(() => setSettled(true)); });
    onCleanup(() => { cancelAnimationFrame(frame); });
  });
  const poses = () => (settled() ? final() : square);
  return (
    <svg
      class={cx(FIGURE_SVG, FIGURE_SIZE[props.size], FIGURE_GROUND[props.ground], props.turn ? FIGURE_MIRROR : undefined)}
      viewBox={`0 0 ${FRAME} ${FRAME}`}
      role="img"
      aria-label={et(LABEL[props.name])}
      data-figure={props.name}
    >
      <g
        stroke="var(--logo-ground)"
        stroke-width="0.22"
        stroke-linejoin="round"
        transform={props.turn ? `rotate(${props.turn} ${FRAME / 2} ${FRAME / 2})` : undefined}
      >
        <For each={PIECES}>
          {(piece, i) => (
            <polygon
              points={shapePoints(piece.shape)}
              fill={COLOURINGS.plumPair.has(piece.id) ? "var(--logo-ink)" : "var(--logo-acc)"}
              style={{ transform: poseTransform(poses()[i()] ?? { x: 0, y: 0, a: 0, s: 1 }) }}
            />
          )}
        </For>
      </g>
    </svg>
  );
}

/**
 * The figure, if this empty state has the screen's figure. `area` is where it sits (a page beats a
 * pane, a pane a popover), `ground` the colour behind it, `turn` degrees to point it (the arrow).
 */
export function EmptyFigure(props: {
  name: EmptyFigureName;
  area: EmptyArea;
  size: keyof typeof FIGURE_SIZE;
  ground: keyof typeof FIGURE_GROUND;
  turn?: number;
}) {
  // An empty state stays in its area for its life: the claim is made once.
  const mine = claimFigure(untrack(() => props.area));
  return (
    <Show when={mine()}>
      <Figure name={props.name} size={props.size} ground={props.ground} turn={props.turn} />
    </Show>
  );
}
