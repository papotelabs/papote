// The sketch modal of `ui-capture` (wiki: Screenshot plugin, "Behaviour"): the selected area on a
// canvas, to draw on with a pen, rectangles, ellipses, arrows and texts in four colours; Undo takes
// the last one off, Cancel or Escape throws it all away, Copy copies a PNG of it and closes (the
// caller says it worked: capture/copied.ts). A failed copy shows why and keeps the drawing. The canvas is pointer-only (decision 10): the tools, colours and
// actions are labelled buttons. Annotations are a list, painted whole again on each change. The
// tool and the colour chosen are kept on this machine; the marks go with the modal.

import { For, Show, createEffect, createSignal, createUniqueId, onCleanup, onMount } from "solid-js";
import {
  MIN_SHAPE_LENGTH, PEN_WIDTH, PENS, TEXT_SIZE, TOOLS,
  begin, extend, haloFor, keep, paint, undo,
  type Annotation, type Pen, type Shape, type Stroke, type Tool,
} from "../../../capture/annotations";
import type { Point } from "../../../capture/area";
import { keptRead, keptSignal } from "../../../state/kept";
import { captureText, penName, toolName } from "../../../capture/strings";
import { Button } from "../Button";
import { cx } from "../native";
import {
  SKETCH, SKETCH_BAR, SKETCH_CANVAS, SKETCH_GROUP, SKETCH_HEAD, SKETCH_HELP, SKETCH_PRESSED,
  SKETCH_ACTIONS, SKETCH_PROBLEM, SKETCH_STAGE, SKETCH_TEXT, SWATCH,
} from "./look";

export interface SketchModalProps {
  /** The selected area, in its own pixels. */
  picture: HTMLCanvasElement;
  /** Picture pixels per CSS pixel of the window it came from: lines and texts are that much thicker. */
  density: number;
  /** Copies the painted canvas; throws with the reason, in the person's words, when it cannot. */
  copy: (painted: HTMLCanvasElement) => Promise<void>;
  /** The copy failed: `message` is shown in the modal, which stays open. */
  onCopyFailed: (message: string) => void;
  onDone: () => void;
  onCancel: (reason: "escape" | "button") => void;
}

/** A text being typed: where it goes in the picture, and where its box is on the stage. */
interface TextEdit {
  at: Point;
  left: number;
  top: number;
  /** CSS pixels per picture pixel, as the canvas is drawn: the box matches the painted text. */
  scale: number;
  color: string;
  value: string;
}

const px = (n: number) => `${String(n)}px`;

/** The tool and the colour last chosen: preferences of this machine. The marks drawn go with the modal. */
const keptTool = keptSignal<Tool>("lib.sketch.tool", "pen", keptRead.oneOf(TOOLS.map((t) => t.tool)));
const keptPen = keptSignal<Pen>("lib.sketch.pen", "red", keptRead.oneOf(PENS.map((p) => p.pen)));

/** Where `e` is on `canvas`, in the picture's pixels: the canvas is drawn smaller to fit. */
function pointOn(canvas: HTMLCanvasElement, e: PointerEvent): Point {
  const r = canvas.getBoundingClientRect();
  return {
    x: ((e.clientX - r.left) * canvas.width) / (r.width || canvas.width),
    y: ((e.clientY - r.top) * canvas.height) / (r.height || canvas.height),
  };
}

export function SketchModal(props: SketchModalProps) {
  const titleId = `capture-sketch-${createUniqueId()}`;
  let dialog: HTMLDialogElement | undefined;
  let canvas: HTMLCanvasElement | undefined;
  let stage: HTMLDivElement | undefined;
  const [tool, setTool] = keptTool;
  const [pen, setPen] = keptPen;
  const [list, setList] = createSignal<readonly Annotation[]>([]);
  const [drawing, setDrawing] = createSignal<Stroke | Shape | null>(null);
  const [editing, setEditing] = createSignal<TextEdit | null>(null);
  const [copying, setCopying] = createSignal(false);
  const [problem, setProblem] = createSignal<string | null>(null);
  let pressed = false;
  const color = () => (PENS.find((p) => p.pen === pen()) ?? PENS[0])?.color ?? "";

  onMount(() => {
    if (dialog && !dialog.open) dialog.showModal();
    onCleanup(() => { if (dialog?.open) dialog.close(); });
  });

  // Painted whole again on each change: a few strokes over one picture is cheap, and undo is free.
  createEffect(() => {
    const d = drawing();
    const all = d === null ? list() : [...list(), d];
    const context = canvas?.getContext("2d");
    if (canvas && context) paint(context, props.picture, all);
  });

  const commitText = () => {
    const current = editing();
    if (current === null) return;
    setEditing(null);
    setList((all) => keep(all, { kind: "text", color: current.color, size: TEXT_SIZE * props.density, at: current.at, text: current.value }, 0));
  };
  const chooseTool = (next: Tool) => {
    commitText();
    setTool(next);
  };
  const copy = async () => {
    if (!canvas || copying()) return;
    commitText();
    setCopying(true);
    setProblem(null);
    try {
      await props.copy(canvas);
      props.onDone();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      setProblem(message);
      setCopying(false);
      props.onCopyFailed(message);
    }
  };

  return (
    <dialog
      ref={(el) => { dialog = el; }}
      data-capture-skip=""
      class={SKETCH}
      aria-labelledby={titleId}
      data-capture="sketch"
      onCancel={(e) => { e.preventDefault(); }}
      onKeyDown={(e) => {
        // Escape in the text box throws the text away only: its own handler does that.
        if (e.key !== "Escape" || e.target instanceof HTMLInputElement) return;
        e.preventDefault();
        e.stopPropagation();
        props.onCancel("escape");
      }}
    >
      <header class={SKETCH_HEAD}>
        <h2 id={titleId}>{captureText("sketch.title")}</h2>
        <p class={SKETCH_HELP}>{captureText("sketch.help")}</p>
      </header>
      <div class={SKETCH_STAGE} ref={(el) => { stage = el; }}>
        <canvas
          ref={(el) => { canvas = el; }}
          class={SKETCH_CANVAS}
          width={props.picture.width}
          height={props.picture.height}
          // At most the size it had on screen, and the room the modal has: both sides auto, so the
          // browser keeps its proportions under the two maxima.
          style={{ "max-inline-size": `min(100%, ${px(props.picture.width / props.density)})` }}
          aria-label={captureText("sketch.canvas")}
          role="img"
          data-tool={tool()}
          onPointerDown={(e) => {
            if (e.button !== 0) return;
            e.currentTarget.setPointerCapture(e.pointerId);
            pressed = true;
            const t = tool();
            if (t !== "text") setDrawing(begin(t, color(), PEN_WIDTH * props.density, pointOn(e.currentTarget, e)));
          }}
          onPointerMove={(e) => {
            const d = drawing();
            if (d !== null) setDrawing(extend(d, pointOn(e.currentTarget, e)));
          }}
          onPointerUp={(e) => {
            if (!pressed) return;
            pressed = false;
            const el = e.currentTarget;
            if (tool() === "text") {
              // On release, not press: the press moves the focus, which would take it from the box placed here.
              commitText();
              const r = el.getBoundingClientRect();
              const s = stage?.getBoundingClientRect();
              setEditing({
                at: pointOn(el, e),
                left: e.clientX - (s?.left ?? 0),
                top: e.clientY - (s?.top ?? 0),
                scale: r.width / el.width || 1,
                color: color(),
                value: "",
              });
              return;
            }
            const d = drawing();
            if (d === null) return;
            setDrawing(null);
            setList((all) => keep(all, extend(d, pointOn(el, e)), MIN_SHAPE_LENGTH * props.density));
          }}
          onPointerCancel={() => { pressed = false; setDrawing(null); }}
        />
        <Show when={editing()}>
          {(edit) => (
            <input
              ref={(el) => { requestAnimationFrame(() => { el.focus(); }); }}
              type="text"
              class={SKETCH_TEXT}
              aria-label={captureText("sketch.text")}
              value={edit().value}
              size={Math.max(edit().value.length, 4)}
              data-capture="text"
              // Geometry and the chosen colour, not a look: where it was clicked, as large as the painted text.
              style={{
                left: px(edit().left),
                top: px(edit().top),
                color: edit().color,
                "font-size": px(TEXT_SIZE * props.density * edit().scale),
                "text-shadow": `0 0 3px ${haloFor(edit().color)}, 0 0 3px ${haloFor(edit().color)}`,
              }}
              onInput={(e) => { const value = e.currentTarget.value; setEditing((cur) => (cur === null ? null : { ...cur, value })); }}
              onBlur={commitText}
              onKeyDown={(e) => {
                if (e.key === "Enter") {
                  e.preventDefault();
                  commitText();
                } else if (e.key === "Escape") {
                  e.preventDefault();
                  e.stopPropagation();
                  setEditing(null);
                }
              }}
            />
          )}
        </Show>
      </div>
      <div class={SKETCH_BAR}>
        <fieldset class={SKETCH_GROUP} aria-label={captureText("sketch.tools")}>
          <For each={TOOLS}>
            {(t) => (
              <Button class={SKETCH_PRESSED} icon={t.icon} aria-pressed={tool() === t.tool} data-tool={t.tool} onPress={() => { chooseTool(t.tool); }}>
                {toolName(t.tool)}
              </Button>
            )}
          </For>
        </fieldset>
        <fieldset class={SKETCH_GROUP} aria-label={captureText("sketch.pens")}>
          <For each={PENS}>
            {(p) => (
              <Button
                class={cx(SKETCH_PRESSED, "px-[0.45rem]!")}
                label={penName(p.pen)}
                title={penName(p.pen)}
                aria-pressed={pen() === p.pen}
                data-pen={p.pen}
                onPress={() => { setPen(p.pen); }}
              >
                <span class={SWATCH} style={{ background: p.color }} aria-hidden="true" />
              </Button>
            )}
          </For>
        </fieldset>
        <Button icon="undo-2" disabled={list().length === 0} data-action="undo" onPress={() => { setList(undo); }}>
          {captureText("sketch.undo")}
        </Button>
        <span class={SKETCH_ACTIONS}>
          <Button data-action="cancel" onPress={() => { props.onCancel("button"); }}>{captureText("sketch.cancel")}</Button>
          <Button tone="primary" title={captureText("sketch.copyHint")} disabled={copying()} aria-busy={copying()} data-action="copy" onPress={() => void copy()}>
            {copying() ? captureText("sketch.copying") : captureText("sketch.copy")}
          </Button>
        </span>
        <Show when={problem()}>{(p) => <p class={SKETCH_PROBLEM} role="alert">{p()}</p>}</Show>
      </div>
    </dialog>
  );
}
