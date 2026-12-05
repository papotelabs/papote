// The tangram loader: the logo's seven pieces glide from a square (random colouring, quarter turn
// and flip) to a random figure and back, forever (logo mockup, card 3c). The choreography is
// tangram.ts's; this component only shows its frames, and the CSS transitions of LOADER_SVG glide
// each piece's transform and fill between them. Under prefers-reduced-motion it is the still
// plum-pair square. Its timers stop when it is unmounted.

import { For, Show, createEffect, createSignal, on, onCleanup } from "solid-js";
import { GLIDE_MS, createLoaderSequence, inked, poseTransform, type LoaderFrame } from "./tangram";
import { FRAME, PIECES, shapePoints } from "./tangramFigures";
import { cx } from "../lib/native";

/** Inline with the text; `tg-loader` marks it for a loading line (ui/look.ts's LOADING_LINE). */
const LOADER = "tg-loader inline-flex flex-none align-middle";
/** Each piece is placed by its own transform about the frame's origin; a new frame glides it there, and its colour, in 0.6 s. */
const LOADER_SVG = cx(
  "block [&_polygon]:origin-[0_0] [&_polygon]:[transform-box:view-box]",
  "[&_polygon]:transition-[transform,fill] [&_polygon]:duration-600 [&_polygon]:ease-[cubic-bezier(0.65,0,0.35,1)] motion-reduce:[&_polygon]:transition-none",
);

const REDUCED = "(prefers-reduced-motion: reduce)";

/** Whether the OS asks for less motion, live. */
function reducedMotion() {
  const query = typeof window !== "undefined" && typeof window.matchMedia === "function" ? window.matchMedia(REDUCED) : null;
  const [reduced, setReduced] = createSignal(query?.matches ?? false);
  if (query) {
    const onChange = (e: MediaQueryListEvent) => { setReduced(e.matches); };
    query.addEventListener("change", onChange);
    onCleanup(() => { query.removeEventListener("change", onChange); });
  }
  return reduced;
}

/**
 * A busy indicator. With `decorative`, hidden from assistive software (for a spot whose visible text
 * already says what loads); otherwise a status region named by `label` ("Loading" by default).
 */
export function Loader(props: { size?: number; label?: string; decorative?: boolean; class?: string }) {
  const reduced = reducedMotion();
  // The first sequence is made now, so the first frame draws without a glide into it.
  let sequence = createLoaderSequence({ reducedMotion: reduced() });
  const [frame, setFrame] = createSignal<LoaderFrame>(sequence.first);

  createEffect(
    on(reduced, (isReduced, wasReduced) => {
      if (wasReduced !== undefined) {
        sequence = createLoaderSequence({ reducedMotion: isReduced });
        setFrame(sequence.first);
      }
      let timer: ReturnType<typeof setTimeout> | undefined;
      const wait = (ms: number) => {
        if (!Number.isFinite(ms)) return;
        timer = setTimeout(() => {
          const next = sequence.next();
          if (next === null) return;
          setFrame(next);
          wait(GLIDE_MS + next.holdMs);
        }, ms);
      };
      wait(frame().holdMs);
      onCleanup(() => { clearTimeout(timer); });
    }),
  );

  const size = () => props.size ?? 24;
  // The gaps between pieces, in the colour behind: none at spinner sizes, where they would blur.
  const gap = () => (size() >= 48 ? 0.22 : 0);
  const svg = () => (
    <svg
      class={LOADER_SVG}
      width={size()}
      height={size()}
      viewBox={`0 0 ${FRAME} ${FRAME}`}
      aria-hidden="true"
      data-figure={frame().figure ?? "square"}
    >
      <g stroke="var(--logo-ground, var(--surface))" stroke-width={gap()} stroke-linejoin="round">
        <For each={PIECES}>
          {(piece, i) => (
            <polygon
              points={shapePoints(piece.shape)}
              data-piece={piece.id}
              style={{
                transform: poseTransform(frame().poses[i()] ?? { x: 0, y: 0, a: 0, s: 1 }),
                fill: inked(frame().colouring, piece.id) ? "var(--logo-ink)" : "var(--logo-acc)",
              }}
            />
          )}
        </For>
      </g>
    </svg>
  );
  return (
    <Show
      when={!props.decorative}
      fallback={<span class={cx(LOADER, props.class)} aria-hidden="true" data-loader>{svg()}</span>}
    >
      <output class={cx(LOADER, props.class)} data-loader>
        {svg()}
        <span class="sr-only">{props.label ?? "Loading"}</span>
      </output>
    </Show>
  );
}
