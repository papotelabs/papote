// The turn mark: the wordmark's bubble "o" (a ring with its tail at the bottom left), small, as the
// state of the agent's live turn (logo mockup, chat-o.html). One line weight in a muted plum; tangerine
// only on what is alive. A wait (thinking, a tool running) is one path, tail and ring: a solid pale track
// under a tangerine stroke that leaves the tail's tip, runs up the tail and round the ring, holds the
// whole "o" closed and lets go; writing nods a tangerine tail; done is the bubble's outline, still (the
// person asked for an outline where the mockup fills it); an error leaves the ring open at the top right;
// held (the turn waits for a free process place) is the ring in dots, muted and still.
// Under reduced motion a wait holds the tail and the start of the ring drawn, never closed.

import { Match, Switch } from "solid-js";
import { cx } from "../lib/native";
import * as M from "./markLook";
import type { MarkState } from "./markLook";

export type { MarkState } from "./markLook";

/** The mockup's box: the ring's centre (13, 11), radius 7.5, the tail below left. */
const VIEW_BOX = "0.4 0.7 24 24";
const TAIL = "5,14.7 9.3,19 2.7,23.4";
/** Ring and tail as one line: from where the tail leaves the ring, round the long way, to the tip. */
const OUTLINE = "M6.19 14.15 A7.5 7.5 0 1 1 9.85 17.81 L2.7 23.4 Z";
/** The same line started at the tail's tip, so a stroke drawn along it runs up the tail, then round the ring. */
const WAIT_PATH = "M2.7 23.4 L6.19 14.15 A7.5 7.5 0 1 1 9.85 17.81 Z";

function Ring(props: { class: string }) {
  return <circle class={props.class} cx="13" cy="11" r="7.5" />;
}

/** Decorative: the line beside it says the state in words. 16 px on a name line, 14 in a tool row. */
export function TurnMark(props: { state: MarkState; size?: number; class?: string }) {
  const size = () => props.size ?? 16;
  return (
    <span class={cx(M.MARK, props.class)} aria-hidden="true" data-turn-mark={props.state}>
      <svg class={M.MARK_SVG} width={size()} height={size()} viewBox={VIEW_BOX}>
        <Switch>
          <Match when={props.state === "wait"}>
            <path class={cx(M.MARK_WAIT, M.MARK_TRACK)} d={WAIT_PATH} />
            {/* the same path again, pathLength 100 so the keyframes speak in percent */}
            <path class={cx(M.MARK_WAIT, M.MARK_ARC)} d={WAIT_PATH} pathLength="100" />
          </Match>
          <Match when={props.state === "writing"}>
            <Ring class={M.MARK_RING} />
            <polygon class={M.MARK_TAIL_LIVE} points={TAIL} />
          </Match>
          <Match when={props.state === "done"}>
            <path class={M.MARK_OUTLINE} d={OUTLINE} />
          </Match>
          <Match when={props.state === "held"}>
            {/* pathLength 100: eight dots round the ring */}
            <circle class={M.MARK_HELD} cx="13" cy="11" r="7.5" pathLength="100" />
            <polygon class={M.MARK_TAIL} points={TAIL} />
          </Match>
          <Match when={props.state === "error"}>
            <circle class={M.MARK_BROKEN} cx="13" cy="11" r="7.5" pathLength="100" transform="rotate(-20 13 11)" />
            <polygon class={M.MARK_TAIL} points={TAIL} />
          </Match>
        </Switch>
      </svg>
    </span>
  );
}
