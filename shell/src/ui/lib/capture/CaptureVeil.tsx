// The veil of `ui-capture` (wiki: Screenshot plugin, "Behaviour"): the picture of the window,
// dimmed, over the whole window; the person drags across it to select an area, shown clear. Enter
// takes the whole picture, Escape gives up. A native modal `<dialog>`, so it sits in the top layer
// above everything the shell draws and nothing under it takes the clicks. While the picture is
// being taken (`picture` null) it says so, and the capture leaves it out (`data-capture-skip`).

import { Show, createEffect, createSignal, onCleanup, onMount } from "solid-js";
import { areaBetween, clampTo, fitWithin, inPicturePixels, isLargeEnough, wholeOf, type Area, type Point, type Size } from "../../../capture/area";
import { captureText, type CaptureStringKey } from "../../../capture/strings";
import { cx } from "../native";
import { VEIL, VEIL_CAPTURING, VEIL_DIM, VEIL_HINT, VEIL_PICTURE, VEIL_SELECTION } from "./look";

export interface CaptureVeilProps {
  /** The picture, in its own pixels; null while it is being taken. */
  picture: HTMLCanvasElement | null;
  /** What the picture is of, as the hint says what Enter takes. */
  whole: "screen" | "window";
  /** A line under the hint (only the window was captured on this system), or null. */
  note: string | null;
  /** The area chosen, in the picture's own pixels. */
  onSelect: (area: Area) => void;
  onCancel: () => void;
}

/** The veil's line: capturing, then what a drag and Enter do, for a screen or the window. */
function hintKey(ready: boolean, whole: "screen" | "window"): CaptureStringKey {
  if (!ready) return whole === "screen" ? "veil.capturingScreen" : "veil.capturing";
  return whole === "screen" ? "veil.hintScreen" : "veil.hint";
}

const windowSize = (): Size => ({ width: window.innerWidth, height: window.innerHeight });
const px = (n: number) => `${String(n)}px`;

export function CaptureVeil(props: CaptureVeilProps) {
  let dialog: HTMLDialogElement | undefined;
  let shownCanvas: HTMLCanvasElement | undefined;
  const [view, setView] = createSignal<Size>(windowSize());
  const [drag, setDrag] = createSignal<{ start: Point; end: Point } | null>(null);
  // Where the picture is drawn; a drag stays within it.
  const shown = (): Area | null => {
    const p = props.picture;
    return p === null ? null : fitWithin({ width: p.width, height: p.height }, view());
  };
  const pointer = (e: PointerEvent): Point => {
    const s = shown();
    const p = { x: e.clientX, y: e.clientY };
    return s === null ? p : clampTo(p, s);
  };

  onMount(() => {
    if (dialog && !dialog.open) dialog.showModal();
    dialog?.focus();
    const resize = () => { setView(windowSize()); };
    window.addEventListener("resize", resize);
    onCleanup(() => {
      window.removeEventListener("resize", resize);
      if (dialog?.open) dialog.close();
    });
  });

  // The picture, drawn at its shown size on the screen's pixels.
  createEffect(() => {
    const picture = props.picture;
    const s = shown();
    if (!shownCanvas || picture === null || s === null) return;
    const density = window.devicePixelRatio || 1;
    shownCanvas.width = Math.max(1, Math.round(s.width * density));
    shownCanvas.height = Math.max(1, Math.round(s.height * density));
    shownCanvas.getContext("2d")?.drawImage(picture, 0, 0, shownCanvas.width, shownCanvas.height);
  });

  const onKeyDown = (e: KeyboardEvent) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      props.onCancel();
    } else if (e.key === "Enter") {
      e.preventDefault();
      e.stopPropagation();
      const p = props.picture;
      if (p !== null) props.onSelect(wholeOf({ width: p.width, height: p.height }));
    }
  };

  const area = () => {
    const d = drag();
    return d === null ? null : areaBetween(d.start, d.end);
  };

  return (
    <dialog
      ref={(el) => { dialog = el; }}
      data-capture-skip=""
      class={cx(VEIL, props.picture === null && VEIL_CAPTURING)}
      aria-label={captureText("veil.label")}
      aria-busy={props.picture === null}
      data-capture="veil"
      data-dragging={drag() !== null}
      onKeyDown={onKeyDown}
      // The browser's own Escape would close the dialog behind the widget's back.
      onCancel={(e) => { e.preventDefault(); }}
      onContextMenu={(e) => { e.preventDefault(); }}
      onPointerDown={(e) => {
        if (e.button !== 0 || props.picture === null) return;
        // Kept by the veil until the button is let go, wherever the pointer goes meanwhile.
        e.currentTarget.setPointerCapture(e.pointerId);
        const p = pointer(e);
        setDrag({ start: p, end: p });
      }}
      onPointerMove={(e) => {
        const d = drag();
        if (d !== null) setDrag({ start: d.start, end: pointer(e) });
      }}
      onPointerUp={(e) => {
        const d = drag();
        const s = shown();
        const p = props.picture;
        if (d === null || s === null || p === null) return;
        const dragged = areaBetween(d.start, pointer(e));
        setDrag(null);
        if (isLargeEnough(dragged)) props.onSelect(inPicturePixels(dragged, s, { width: p.width, height: p.height }));
      }}
      onPointerCancel={() => { setDrag(null); }}
    >
      <Show when={shown()}>
        {(s) => (
          <canvas
            ref={(el) => { shownCanvas = el; }}
            class={VEIL_PICTURE}
            role="presentation"
            style={{ left: px(s().x), top: px(s().y), width: px(s().width), height: px(s().height) }}
          />
        )}
      </Show>
      <Show
        when={area()}
        fallback={
          <>
            <Show when={props.picture !== null}><div class={VEIL_DIM} /></Show>
            <output class={cx(VEIL_HINT, "block")}>
              {captureText(hintKey(props.picture !== null, props.whole))}
              <Show when={props.picture !== null && props.note}>{(note) => <><br />{note()}</>}</Show>
            </output>
          </>
        }
      >
        {(a) => (
          <div
            class={VEIL_SELECTION}
            data-capture="selection"
            style={{ left: px(a().x), top: px(a().y), width: px(a().width), height: px(a().height) }}
          />
        )}
      </Show>
    </dialog>
  );
}
