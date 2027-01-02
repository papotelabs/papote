// A page of the headless browser, drawn from its screencast (wiki: Browser plugin › Piece 9 as
// built): a canvas filling its box, whose frames the server streams while the box is on screen.
// The reader of state/screencast.ts runs the stream; this feeds it the box's size, whether it is
// in sight and whether the socket is up, and says so over the picture when there is none to show.
// `ui-browser` (piece 11) draws this; the input relay (piece 10) reads `reader.state.meta`.
// An agent's page keeps the size its agent set: drawn with `fill: "width"`, it takes the box's
// width and scrolls down to the rest (state/screencastLayout.ts); the notes stay over the box.

import type { BrowserPageOwner } from "@bindings/BrowserPageOwner";
import { Match, Show, Switch, createEffect, createMemo, createSignal, createUniqueId, on, onCleanup, onMount, untrack } from "solid-js";
import { ScreencastReader, sameTarget, type ScreencastPort, type ScreencastTarget } from "../../state/screencast";
import { HeldInput, buttonOf, composedText, isLeaveKey, keyInput, mouseInput, pagePoint, textInput, wheelInput } from "../../state/screencastInput";
import { pageSizeOf, planBox, sameArea, sameSize, wheelScrollsBox, type Area, type PictureFill } from "../../state/screencastLayout";
import { themeMode } from "../../state/theme";
import { observeShown } from "../plugins/viewShown";
import { Button } from "./Button";
import { leaveFocus } from "./focusLeave";
import { Spinner, Text } from "./layout";
import { createPainter } from "./screencastDraw";
import { st } from "./screencastStrings";

export interface ScreencastProps {
  /** The connection (the shell's `connection`); tests pass a fake. */
  port: ScreencastPort;
  workspace: string;
  plugin: string;
  /** `<slot>:<id>` of where the view is mounted. */
  view: string;
  page: BrowserPageOwner;
  quality?: number;
  /** The picture's accessible name; a generic one when absent. */
  label?: string;
  /** Hands the reader to the caller (its state: phase, live, meta). */
  reader?: (reader: ScreencastReader) => void;
  /**
   * The person's pointer, wheel and keys go to the page (piece 10): the box takes the focus,
   * and F6 / Shift+F6 leave it. Only the person's page takes input; the server refuses an
   * agent's page. Read-only when absent.
   */
  interactive?: boolean;
  /**
   * How the picture takes the box: `fit` (when absent) whole, from the top-left corner, for the
   * person's tabs, which the server sizes to the box; `width` the box's width, scrolled down to
   * the rest, for an agent's page, which keeps its own size.
   */
  fill?: PictureFill;
}

/** F6 from the page: the page's own hidden text field (input methods) is not a stop of its own. */
function leave(from: HTMLElement, back: boolean): void {
  leaveFocus(from, back, (el) => el.dataset.screencastIme === undefined);
}

const BOX = "ui-screencast relative inline-full block-full min-block-0 min-inline-0 overflow-hidden bg-surface-2";
const CANVAS = "absolute inset-0 inline-full block-full";
/** `fit`: the picture is whole, nothing scrolls. */
const VIEWPORT = "absolute inset-0 overflow-hidden";
/**
 * `width`: scrolls down only. Its scrollbar's gutter is kept whether or not it scrolls, so a
 * scrollbar coming or going never changes the width the picture is drawn to (no resize loop).
 */
const SCROLLER = "absolute inset-0 overflow-x-hidden overflow-y-auto [scrollbar-gutter:stable] focus-visible:outline-2 focus-visible:outline-accent focus-visible:outline-offset-[-2px]";
const TALL_CANVAS = "block inline-full";
/** The focus ring of a page that takes input: drawn inside, so a box filling its parent shows it. */
const FOCUS = "outline-none focus-visible:shadow-[inset_0_0_0_2px_var(--color-accent)] has-[[data-screencast-ime]:focus-visible]:shadow-[inset_0_0_0_2px_var(--color-accent)] cursor-default";
const NOTE = "absolute inset-0 flex flex-col items-center justify-center gap-3 p-4 text-center";
/** Over a picture kept from before (the page closed): the picture shows through, dimmed. */
const VEIL = "bg-[color-mix(in_srgb,var(--surface)_80%,transparent)]";

export function Screencast(props: ScreencastProps) {
  let box: HTMLDivElement | undefined;
  let scroller: HTMLDivElement | undefined;
  let canvas: HTMLCanvasElement | undefined;
  const hintId = `screencast-hint-${createUniqueId()}`;
  const fill = (): PictureFill => props.fill ?? "fit";
  const painter = createPainter(() => canvas);
  // The port and the `reader` callback are read once: a reader listens to one connection for
  // the component's life, and is handed over once.
  // eslint-disable-next-line solid/reactivity
  const reader = new ScreencastReader(props.port, (frame) => painter.draw(frame.data, frame.mime, pageSizeOf(frame.meta)));
  // eslint-disable-next-line solid/reactivity
  props.reader?.(reader);

  // The box's client area: in `width`, the scroller's, less its scrollbar's gutter.
  const [area, setArea] = createSignal<Area | null>(null, { equals: sameArea });
  let shown: ScreencastTarget | null = null;
  createEffect(() => {
    const target: ScreencastTarget = {
      workspace: props.workspace,
      plugin: props.plugin,
      view: props.view,
      page: props.page,
      quality: props.quality,
    };
    // Another page starts at the box's size, not at the size the last page's own asked for.
    const at = untrack(area);
    if (shown && at && !sameTarget(shown, target)) reader.setSize(planBox(at, null, untrack(fill)).stream);
    shown = target;
    reader.setTarget(target);
  });
  // A new page forgets the old one's picture, and where the box was scrolled to.
  createEffect(on(() => reader.state.hasPicture, (has) => {
    if (has) return;
    painter.clear();
    if (scroller) scroller.scrollTop = 0;
  }, { defer: true }));
  createEffect(() => { reader.setReady(props.port.isReady()); });
  createEffect(() => { reader.setColorScheme(themeMode()); });

  const measure = () => {
    const el = box;
    if (!el) return;
    const rect = el.getBoundingClientRect();
    const dpr = window.devicePixelRatio;
    const inner = fill() === "width" && scroller && scroller.clientWidth > 0 ? { width: scroller.clientWidth, height: scroller.clientHeight } : rect;
    setArea(inner.width > 0 && inner.height > 0 ? { width: inner.width, height: inner.height, dpr } : null);
  };
  createEffect(on(fill, measure, { defer: true }));
  // The page's own size, which an agent's page is drawn and streamed by; not every frame's meta.
  const page = createMemo(() => pageSizeOf(reader.state.meta), null, { equals: sameSize });
  const [contentHeight, setContentHeight] = createSignal<number | null>(null);
  createEffect(() => {
    const at = area();
    // `fit` does not hang on the page's size: its stream and canvas follow the box alone.
    const plan = at ? planBox(at, fill() === "width" ? page() : null, fill()) : null;
    setContentHeight(plan?.contentHeight ?? null);
    if (plan?.canvas) painter.resize(plan.canvas.width, plan.canvas.height, { fill: plan.canvas.fill, ratio: plan.canvas.ratio });
    // The stream restarts only when this size changes (the reader compares), so never per frame.
    reader.setSize(plan?.stream ?? null);
  });

  onMount(() => {
    const el = box;
    if (!el) return;
    measure();
    const resizes = typeof ResizeObserver === "function" ? new ResizeObserver(measure) : null;
    resizes?.observe(el);
    // In sight (`observeShown`, which waits a second before telling "hidden", so scrolling past
    // does not restart the stream) and the document shown, told at once.
    let inSight = true;
    const tell = () => { reader.setVisible(inSight && document.visibilityState !== "hidden"); };
    const unshown = observeShown(el, (shown) => {
      inSight = shown;
      tell();
    });
    const onVisibility = tell;
    tell();
    document.addEventListener("visibilitychange", onVisibility);
    onCleanup(() => {
      resizes?.disconnect();
      unshown();
      document.removeEventListener("visibilitychange", onVisibility);
    });
  });

  // The input relay (piece 10). A point maps to the page through the last drawn frame's meta, by
  // the placement the picture was drawn with (centred and scrolled in `width`).
  const pointOf = (e: MouseEvent) => {
    const el = box;
    if (!el) return null;
    const rect = el.getBoundingClientRect();
    const x = e.clientX - rect.left;
    const y = e.clientY - rect.top;
    const at = area();
    if (fill() === "width" && scroller && at) return pagePoint(reader.state.meta, at.width, at.height, x, y, { fill: "width", scrollTop: scroller.scrollTop });
    return pagePoint(reader.state.meta, rect.width, rect.height, x, y);
  };
  /** Whether the pointer is on the scroller's scrollbar, which is the box's, not the page's. */
  const onScrollbar = (e: MouseEvent) => {
    const el = scroller;
    if (fill() !== "width" || !el || el.clientWidth <= 0) return false;
    return e.clientX - el.getBoundingClientRect().left >= el.clientWidth;
  };
  // Moves wait for the next animation frame, so a fast pointer sends one a frame at most.
  let pendingMove: MouseEvent | null = null;
  let moveFrame = 0;
  const flushMove = () => {
    moveFrame = 0;
    const e = pendingMove;
    pendingMove = null;
    const at = e && pointOf(e);
    const input = e && at ? mouseInput("move", at, e) : null;
    if (input) reader.send("screencast.mouse", input);
  };
  onCleanup(() => { if (moveFrame) cancelAnimationFrame(moveFrame); });
  // Input methods (IME) need an editable element to compose in: a hidden text field inside the
  // box takes the focus, and only what an input method composed is read from it (keys are
  // relayed as keys and prevented, so the field never holds plain typing).
  let ime: HTMLTextAreaElement | undefined;
  const clearIme = () => { if (ime) ime.value = ""; };
  const onCompositionEnd = (e: CompositionEvent) => {
    const text = composedText(e.data);
    clearIme();
    if (text !== null) reader.send("screencast.text", { text });
  };
  const held = new HeldInput();
  const releaseHeld = () => {
    const up = held.releaseAll();
    for (const input of up.keys) reader.send("screencast.key", input);
    for (const input of up.mouse) reader.send("screencast.mouse", input);
  };
  const onMouse = (kind: "down" | "up") => (e: MouseEvent) => {
    if (!props.interactive) return;
    if (kind === "down") {
      if (onScrollbar(e)) return;
      e.preventDefault();
      box?.focus({ preventScroll: true });
    }
    // A move waiting goes first, so the button lands where the pointer is.
    if (pendingMove) flushMove();
    const at = pointOf(e);
    let input = at ? mouseInput(kind, at, e) : null;
    if (kind === "down") {
      if (input) held.mouseDown(input);
    } else {
      // Only a button sent down goes up, wherever the (captured) pointer is by now.
      const button = buttonOf(e.button);
      const down = button ? held.mouseUp(button) : undefined;
      input = down ? (input ?? mouseInput("up", down, e)) : null;
    }
    if (input) reader.send("screencast.mouse", input);
  };
  const handlers = {
    onMouseDown: onMouse("down"),
    onMouseUp: onMouse("up"),
    onMouseMove: (e: MouseEvent) => {
      if (!props.interactive) return;
      pendingMove = e;
      if (!moveFrame) moveFrame = requestAnimationFrame(flushMove);
    },
    onPointerDown: (e: PointerEvent) => {
      // A drag keeps reaching the page outside the box.
      if (props.interactive && e.pointerType === "mouse" && !onScrollbar(e)) box?.setPointerCapture(e.pointerId);
    },
    onContextMenu: (e: MouseEvent) => { if (props.interactive) e.preventDefault(); },
    onKeyDown: (e: KeyboardEvent) => {
      if (!props.interactive) return;
      if (isLeaveKey(e)) {
        e.preventDefault();
        if (box) leave(box, e.shiftKey);
        return;
      }
      // Ctrl/Cmd+V: the shell's clipboard comes as `paste`, below.
      if ((e.ctrlKey || e.metaKey) && !e.altKey && e.key.toLowerCase() === "v") return;
      const input = keyInput("down", e);
      if (!input) return;
      e.preventDefault();
      e.stopPropagation();
      held.keyDown(input);
      reader.send("screencast.key", input);
    },
    // The focus goes on to the hidden text field an input method types into, which is still the page.
    onFocus: (e: FocusEvent) => {
      if (props.interactive && e.target === box) ime?.focus({ preventScroll: true });
    },
    onFocusOut: (e: FocusEvent) => {
      if (e.relatedTarget instanceof Node && box?.contains(e.relatedTarget)) return;
      releaseHeld();
    },
    onKeyUp: (e: KeyboardEvent) => {
      if (!props.interactive) return;
      const input = keyInput("up", e);
      if (!input) return;
      e.preventDefault();
      e.stopPropagation();
      if (held.keyUp(input)) reader.send("screencast.key", input);
    },
    onPaste: (e: ClipboardEvent) => {
      if (!props.interactive) return;
      const text = textInput(e.clipboardData?.getData("text/plain") ?? "");
      e.preventDefault();
      if (text !== null) reader.send("screencast.text", { text });
    },
  };
  onMount(() => {
    // Not passive, so the shell does not scroll while the page does.
    const el = box;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      if (!props.interactive) return;
      // An agent's page taller than the box: the box scrolls first (the browser does it), so the
      // bottom of the picture stays in reach; once it is at its edge, the page takes the wheel.
      const s = scroller;
      if (fill() === "width" && s && wheelScrollsBox(e.deltaY, { top: s.scrollTop, client: s.clientHeight, height: s.scrollHeight })) return;
      const at = pointOf(e);
      const meta = reader.state.meta;
      const input = at && meta ? wheelInput(at, e, meta.deviceHeight, meta.pageScaleFactor) : null;
      if (!input) return;
      e.preventDefault();
      reader.send("screencast.mouse", input);
    };
    el.addEventListener("wheel", onWheel, { passive: false });
    onCleanup(() => { el.removeEventListener("wheel", onWheel); });
  });

  // One cleanup, in this order: a held key or button goes up while the reader can still send it
  // (Solid runs an owner's cleanups last first, and a disposed reader sends nothing).
  onCleanup(() => {
    releaseHeld();
    reader.dispose();
    painter.dispose();
  });

  return (
    <div
      ref={box}
      class={props.interactive ? `${BOX} ${FOCUS}` : BOX}
      tabIndex={props.interactive ? 0 : undefined}
      role={props.interactive ? "application" : undefined}
      aria-label={props.interactive ? props.label ?? st("picture") : undefined}
      aria-roledescription={props.interactive ? st("roledescription") : undefined}
      aria-describedby={props.interactive ? hintId : undefined}
      {...handlers}
      data-screencast=""
      data-interactive={props.interactive ? "" : undefined}
      data-fill={fill()}
      data-phase={reader.state.phase}
      data-live={reader.state.live === null ? undefined : String(reader.state.live)}
    >
      {/* In `width`, read-only, the keyboard scrolls the picture: the scroller is a named stop.
          Held, the keys go to the page, so it is none. The notes below stay over the box. */}
      <div
        ref={scroller}
        class={fill() === "width" ? SCROLLER : VIEWPORT}
        data-part="screencast-scroller"
        tabIndex={fill() === "width" ? (props.interactive ? -1 : 0) : undefined}
        role={fill() === "width" && !props.interactive ? "region" : undefined}
        aria-label={fill() === "width" && !props.interactive ? st("scroller") : undefined}
      >
        <canvas
          ref={canvas}
          class={fill() === "width" ? TALL_CANVAS : CANVAS}
          style={contentHeight() === null ? undefined : { "block-size": `${contentHeight()}px` }}
          role={props.interactive ? undefined : "img"}
          aria-label={props.interactive ? undefined : props.label ?? st("picture")}
        />
      </div>
      <Show when={props.interactive}>
        <span id={hintId} class="sr-only">{st("hint")}</span>
        <textarea
          ref={ime}
          data-screencast-ime=""
          class="absolute start-0 inset-be-0 inline-px block-px resize-none overflow-hidden border-0 p-0 opacity-0 outline-none"
          tabIndex={-1}
          aria-hidden="true"
          autocomplete="off"
          autocapitalize="off"
          spellcheck={false}
          rows={1}
          onCompositionEnd={onCompositionEnd}
        />
      </Show>
      <Show when={props.interactive && reader.state.inputError}>
        {(error) => (
          <output class="absolute inset-x-2 inset-be-2 rounded-md bg-surface px-3 py-2 shadow" data-part="screencast-input-error">
            <Text tone="danger">{error()}</Text>
          </output>
        )}
      </Show>
      <Switch>
        <Match when={reader.state.phase === "disconnected"}>
          <div class={`${NOTE} ${VEIL}`} data-part="screencast-note">
            <Text tone="neutral">{st("disconnected")}</Text>
          </div>
        </Match>
        <Match when={reader.state.phase === "refused"}>
          <div class={`${NOTE} ${VEIL}`} data-part="screencast-note" role="alert">
            <Text tone="danger" emphasis="high">{st("refused")}</Text>
            <Show when={reader.state.error}>{(error) => <Text tone="neutral">{error()}</Text>}</Show>
            <Button onPress={() => { reader.retry(); }} data-action="screencast-retry">{st("retry")}</Button>
          </div>
        </Match>
        <Match when={reader.state.phase === "streaming" && reader.state.live === false}>
          <output class={`${NOTE} ${VEIL}`} data-part="screencast-note">
            <Text tone="neutral">{st("closed")}</Text>
          </output>
        </Match>
        <Match when={reader.state.phase === "starting" && !reader.state.hasPicture}>
          <div class={NOTE} data-part="screencast-note">
            <Spinner label={st("starting")} />
          </div>
        </Match>
      </Switch>
    </div>
  );
}
