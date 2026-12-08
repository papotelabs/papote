// The tangram configurator's board (AvatarMaker.tsx): the avatar's 13×13 frame, dashed, and the
// seven pieces in the chosen colouring. A piece is dragged with the pointer (mouse, pen or touch,
// the pointer captured) and stays exactly where it is dropped; each piece is focusable, by Tab in piece order, and its keys move, turn and flip it (avatarBoard.ts does the
// geometry). The caller owns the places; the board calls `onPlace` with each new one.

import type { AvatarPlace } from "@bindings/AvatarPlace";
import { For, Show } from "solid-js";
import { PARALLELOGRAM, dragged, flipped, moved, rotated, startDrag, toBoard, type DragStart, type Point } from "../brand/avatarBoard";
import type { AvatarColouring } from "../brand/avatarFace";
import { AVATAR_PAINT } from "../brand/avatarLook";
import { COLOURINGS, FRAME, PIECES, shapePoints } from "../brand/tangramFigures";
import { cx } from "../lib/native";
import { BOARD, BOARD_FRAME, BOARD_PIECE, BOARD_SELECTED } from "./avatarMakerLook";
import { MAKER_TEXT, pieceName } from "./avatarMakerText";

/** The board's view: the frame with room round it for the range the server takes (-1 to 14). */
const VIEW = "-2.5 -2.5 18 18";
/** An arrow key's step, and Shift+arrow's, in figure units. */
const STEP = 0.5;
const FINE_STEP = 0.1;
/** The gap drawn between pieces, as the 64 px avatar draws it. */
const GAP = 0.15;

const ARROWS: Record<string, readonly [number, number]> = {
  ArrowLeft: [-1, 0],
  ArrowRight: [1, 0],
  ArrowUp: [0, -1],
  ArrowDown: [0, 1],
};

export interface AvatarBoardProps {
  places: readonly AvatarPlace[];
  colouring: AvatarColouring;
  selected: number | null;
  /** The ids of the hint about overlapping pieces, for the board's description. */
  describedBy: string;
  onSelect: (index: number) => void;
  onPlace: (index: number, place: AvatarPlace) => void;
}

/** A piece's transform, as the avatar draws it. */
function transformOf(index: number, p: AvatarPlace): string {
  const mirror = p.mirrored && index === PARALLELOGRAM ? " scale(-1 1)" : "";
  return `translate(${p.x} ${p.y}) rotate(${p.angle})${mirror}`;
}

export function AvatarBoard(props: AvatarBoardProps) {
  let svg: SVGSVGElement | undefined;
  /** The drag under way: the piece, its pointer, and where it started (a copy: the store's object follows each move). */
  let drag: { index: number; pointer: number; start: DragStart } | null = null;

  /** A pointer's position in the board's units, from the board's matrix now (the dialog may have moved since the drag began). */
  const boardPoint = (e: PointerEvent): Point | null => {
    const matrix = svg?.getScreenCTM();
    return matrix ? toBoard(matrix, e.clientX, e.clientY) : null;
  };

  const down = (index: number, e: PointerEvent & { currentTarget: SVGPolygonElement }) => {
    if (e.button !== 0 || drag) return;
    const from = props.places[index];
    const at = boardPoint(e);
    if (!from || !at) return;
    e.preventDefault();
    e.currentTarget.focus();
    e.currentTarget.setPointerCapture(e.pointerId);
    props.onSelect(index);
    drag = { index, pointer: e.pointerId, start: startDrag(from, at) };
  };

  const move = (e: PointerEvent) => {
    if (e.pointerId !== drag?.pointer) return;
    const at = boardPoint(e);
    if (at) props.onPlace(drag.index, dragged(drag.start, at));
  };

  const up = (e: PointerEvent) => {
    if (e.pointerId === drag?.pointer) drag = null;
  };

  const key = (index: number, e: KeyboardEvent) => {
    const place = props.places[index];
    if (!place || e.altKey || e.ctrlKey || e.metaKey) return;
    const arrow = ARROWS[e.key];
    if (arrow) {
      const step = e.shiftKey ? FINE_STEP : STEP;
      props.onPlace(index, moved(place, arrow[0] * step, arrow[1] * step));
    } else if (e.key.toLowerCase() === "r") {
      props.onPlace(index, rotated(index, place, e.shiftKey ? -45 : 45));
    } else if (e.key.toLowerCase() === "e" || e.key.toLowerCase() === "q") {
      props.onPlace(index, rotated(index, place, e.key.toLowerCase() === "e" ? 45 : -45));
    } else if (e.key.toLowerCase() === "f" && index === PARALLELOGRAM) {
      props.onPlace(index, flipped(index, place));
    } else if (e.key === "Enter" || e.key === " ") {
      // A piece is a toggle button: Enter and Space pick it (and Space does not scroll the dialog).
      props.onSelect(index);
    } else return;
    e.preventDefault();
  };

  const fillOf = (index: number) => (COLOURINGS.plumPair.has(PIECES[index]?.id ?? "m") ? "var(--av-pair)" : "var(--av-pieces)");
  const selectedPlace = () => {
    const i = props.selected;
    const place = i === null ? undefined : props.places[i];
    return i === null || !place ? null : { index: i, place };
  };

  return (
    <svg
      ref={svg}
      class={cx(BOARD, AVATAR_PAINT[props.colouring])}
      viewBox={VIEW}
      role="group"
      aria-label={MAKER_TEXT.board}
      aria-describedby={props.describedBy}
      data-avatar-board=""
      onPointerMove={move}
      onPointerUp={up}
      onPointerCancel={up}
    >
      <rect class={BOARD_FRAME} x="0" y="0" width={FRAME} height={FRAME} rx="0.3" stroke-width="0.06" />
      <g stroke="var(--av-tile)" stroke-width={GAP} stroke-linejoin="round">
        <For each={PIECES}>
          {(piece, i) => (
            <polygon
              class={BOARD_PIECE}
              points={shapePoints(piece.shape)}
              transform={transformOf(i(), props.places[i()] ?? { x: 0, y: 0, angle: 0, mirrored: false })}
              fill={fillOf(i())}
              tabindex="0"
              role="button"
              aria-label={pieceName(i())}
              aria-pressed={props.selected === i()}
              data-piece={piece.id}
              onPointerDown={(e) => { down(i(), e); }}
              onFocus={() => { props.onSelect(i()); }}
              onKeyDown={(e) => { key(i(), e); }}
            />
          )}
        </For>
      </g>
      <Show when={selectedPlace()}>
        {(s) => (
          <polygon
            class={BOARD_SELECTED}
            points={shapePoints(PIECES[s().index]?.shape ?? "s")}
            transform={transformOf(s().index, s().place)}
            stroke-width="0.12"
            stroke-linejoin="round"
            aria-hidden="true"
          />
        )}
      </Show>
    </svg>
  );
}
