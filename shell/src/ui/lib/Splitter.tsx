// The splitter: a bar between two regions that resizes them (`role="separator"`, focusable, with
// `aria-valuenow`). Dragged, or moved by the arrow keys (Shift: ten steps), Home and End; a press
// that does not move, or Enter, is the caller's `onActivate` (the frame's widen-or-narrow).
// `Splitter` is the bar alone, for a layout that sizes its regions itself (the frame's grid);
// `SplitView` is `ui-splitter`: two regions and the bar, the first region's share in percent.

import { Show, children, createEffect, createMemo, createSignal, on, onCleanup, splitProps, untrack, type JSX } from "solid-js";
import { listFocusTarget, rootRem, turnsAt } from "./turnFocus";
import { percentText } from "./libStrings";
import { useKept } from "./useKept";
import { classes, cx, type Native } from "./native";
import { DRAG_SLOP, clampTo, splitterDrag, splitterKey, type Orientation } from "./roving";

/**
 * The bar: a 1px line in the border colour, set against the scrollbar of the region before
 * it so the two read as one edge. It is wider to grab than it looks: an invisible strip (`::after`,
 * --scrollbar-size) lying over the next region's edge rather than taking room of its own. Hovered,
 * pressed or dragged, the line turns the accent and 2px (a 1px shadow); focused, it is outlined.
 */
const BAR = cx(
  "ui-splitter-bar relative z-[1] flex-none touch-none bg-border focus-visible:outline-offset-0",
  "after:absolute after:content-['']",
  "hover:bg-accent active:bg-accent data-dragging:bg-accent",
);
const BAR_ORIENTATION: Record<Orientation, string> = {
  vertical: cx(
    "inline-px cursor-col-resize after:inset-y-0 after:start-0 after:inline-(--scrollbar-size)",
    "hover:shadow-[1px_0_var(--accent)] active:shadow-[1px_0_var(--accent)] data-dragging:shadow-[1px_0_var(--accent)]",
  ),
  horizontal: cx(
    "block-px cursor-row-resize after:inset-x-0 after:inset-bs-[calc(-1*var(--space-1))] after:block-(--scrollbar-size)",
    "hover:shadow-[0_1px_var(--accent)] active:shadow-[0_1px_var(--accent)] data-dragging:shadow-[0_1px_var(--accent)]",
  ),
};

export interface SplitterProps extends Native<HTMLDivElement> {
  /** The accessible name. */
  label: string;
  /** `vertical`: a bar between regions side by side (the default); `horizontal`: between stacked ones. */
  orientation?: Orientation;
  /** The size of the region it sizes, in the caller's unit. */
  value: number;
  min: number;
  max: number;
  /** One arrow press, in the caller's unit. */
  step?: number;
  /** The region it sizes is before the bar (the default) or after it. */
  grows?: "before" | "after";
  /** Units of value per pixel of drag; 1 when the value is in pixels. Read at each press. */
  perPixel?: (() => number);
  /** Each move: drawn at once. */
  onMove: (value: number) => void;
  /** A drag ended, or a key moved the bar: the value to keep or tell. */
  onCommit?: ((value: number) => void);
  /** A press without a drag, or Enter. */
  onActivate?: (() => void);
  /** Text read with the value, as `aria-valuetext` (`22 rem`). */
  valueText?: string;
}

export function Splitter(props: SplitterProps) {
  const [own, rest] = splitProps(props, [
    "label", "orientation", "value", "min", "max", "step", "grows", "perPixel", "onMove", "onCommit", "onActivate", "valueText", "class",
  ]);
  const orientation = (): Orientation => own.orientation ?? "vertical";
  const grows = () => own.grows ?? "before";
  const [dragging, setDragging] = createSignal(false);
  let press: { at: number; value: number; perPixel: number; moved: boolean; rtl: boolean } | null = null;
  const along = (e: PointerEvent) => (orientation() === "vertical" ? e.clientX : e.clientY);

  const onDown = (e: PointerEvent & { currentTarget: HTMLDivElement }) => {
    if (e.button !== 0) return;
    e.preventDefault();
    // Focused, so the keys move it next; not ringed, as a pointer put it there (the ring is the keyboard's).
    e.currentTarget.focus({ focusVisible: false });
    e.currentTarget.setPointerCapture(e.pointerId);
    const rtl = orientation() === "vertical" && getComputedStyle(e.currentTarget).direction === "rtl";
    press = { at: along(e), value: own.value, perPixel: own.perPixel?.() ?? 1, moved: false, rtl };
  };
  const onPointerMove = (e: PointerEvent) => {
    if (!press) return;
    const moved = (along(e) - press.at) * (press.rtl ? -1 : 1);
    if (!press.moved && Math.abs(moved) < DRAG_SLOP) return;
    if (!press.moved) setDragging(true);
    press.moved = true;
    own.onMove(splitterDrag(own, press.value, moved, press.perPixel, grows()));
  };
  const onUp = (e: PointerEvent & { currentTarget: HTMLDivElement }) => {
    if (!press) return;
    const was = press;
    press = null;
    setDragging(false);
    if (e.currentTarget.hasPointerCapture(e.pointerId)) e.currentTarget.releasePointerCapture(e.pointerId);
    if (was.moved) own.onCommit?.(own.value);
    else own.onActivate?.();
  };
  const onKey = (e: KeyboardEvent & { currentTarget: HTMLDivElement }) => {
    if (e.altKey || e.ctrlKey || e.metaKey) return;
    if (e.key === "Enter" && own.onActivate) {
      e.preventDefault();
      own.onActivate();
      return;
    }
    const rtl = getComputedStyle(e.currentTarget).direction === "rtl";
    const range = { value: own.value, min: own.min, max: own.max, step: own.step ?? 1 };
    const next = splitterKey(range, e, orientation(), grows(), rtl);
    if (next === null) return;
    e.preventDefault();
    if (next === own.value) return;
    own.onMove(next);
    own.onCommit?.(next);
  };
  return (
    <div
      {...rest}
      class={classes(cx(BAR, BAR_ORIENTATION[orientation()]), own.class)}
      data-dragging={dragging() ? "" : undefined}
      role="separator"
      tabindex="0"
      aria-label={own.label}
      aria-orientation={orientation()}
      aria-valuenow={Math.round(own.value)}
      aria-valuemin={Math.round(own.min)}
      aria-valuemax={Math.round(own.max)}
      aria-valuetext={own.valueText}
      data-orientation={orientation()}
      onPointerDown={onDown}
      onPointerMove={onPointerMove}
      onPointerUp={onUp}
      onPointerCancel={onUp}
      onKeyDown={onKey}
    />
  );
}

/** A `ui-splitter`'s share and bounds, in percent, as drawn. */
export interface SplitShare {
  value: number;
  min: number;
  max: number;
}

export interface SplitViewProps extends Native<HTMLDivElement> {
  label: string;
  /** `row`: side by side (the default); `column`: stacked. */
  direction?: "row" | "column";
  share: SplitShare;
  /** A drag ended or a key moved the bar: the first region's share, in percent. */
  onChange?: (value: number) => void;
  /**
   * The owner's name for this splitter (useKept.ts): the share the person set is kept under it and
   * wins over `share.value` when drawn again; a later `share.value` of the owner wins over it.
   */
  keep?: string;
  first: JSX.Element;
  second?: JSX.Element;
  /**
   * Under 40rem of its own width (lib/turnFocus.ts), the region that shows alone, filling it, the
   * bar not drawn; the other stays mounted, not drawn (out of the tab order and the accessibility
   * tree). Without it, both always stand beside the bar.
   */
  narrow?: "first" | "second";
  /** With `narrow`: whether it is under 40rem now, once first measured and at each crossing. */
  onNarrow?: (narrow: boolean) => void;
}

/** A kept share: a percent. */
const readShare = (v: unknown): number | undefined => (typeof v === "number" && Number.isFinite(v) && v >= 0 && v <= 100 ? v : undefined);

/**
 * With `narrow`, the splitter is the container its regions and bar read (`split`), laid out around
 * the region not shown. Under 40rem: the region shown fills it (its share's basis set aside), the
 * other is laid over it and not drawn (`invisible`: its scroll and its view kept), the bar hidden.
 */
const SPLIT_TURNS = "@container/split relative";
const REGION_SHOWN = "outline-none @max-[40rem]/split:flex-[1_1_0]!";
const REGION_AWAY = "outline-none @max-[40rem]/split:invisible @max-[40rem]/split:absolute @max-[40rem]/split:inset-0";
const BAR_TURNS = "@max-[40rem]/split:hidden";

/**
 * A region: a column that scrolls. A `ui-scroll` in it fills it, uncapped (not displayLook's 24rem):
 * the region already gives it its height and scrolls, so a capped box would stop short of it. So
 * does one in a column (a header, the `ui-scroll`, a footer row) that is the region's stack, or a
 * stack of that stack: those stacks take the region's height and may shrink, the box takes the room
 * left, and the footer stays in sight instead of scrolling away with the region.
 */
const REGION = cx(
  "ui-splitter-region flex flex-col min-block-0 min-inline-0 overflow-auto",
  "[&_.ui-scroll]:[--scroll-max:none] [&>.ui-scroll]:flex-[1_1_auto]",
  "[&>.ui-stack:has(>.ui-scroll,>.ui-stack>.ui-scroll)]:min-block-0 [&>.ui-stack:has(>.ui-scroll,>.ui-stack>.ui-scroll)]:flex-[1_1_auto]",
  "[&>.ui-stack>.ui-stack:has(>.ui-scroll)]:min-block-0 [&>.ui-stack>.ui-stack:has(>.ui-scroll)]:flex-[1_1_auto]",
  "[&>.ui-stack>.ui-scroll]:flex-[1_1_auto] [&>.ui-stack>.ui-stack>.ui-scroll]:flex-[1_1_auto]",
);

/**
 * `ui-splitter`: two regions and the bar between them; the first region's share is shown at once
 * while it moves. Each region is a column, so a child that grows (a plugin tab's, TAB_PAGE) fills it.
 */
export function SplitView(props: SplitViewProps) {
  const [own, rest] = splitProps(props, ["label", "direction", "share", "onChange", "keep", "first", "second", "class", "narrow", "onNarrow"]);
  const [moving, setMoving] = createSignal<number | null>(null);
  // The share the person set: kept under `keep`, else for as long as this is drawn.
  const [kept, setKept] = useKept<number | null>(() => own.keep, "share", null, readShare);
  // The owner's value as last seen, and the share last committed (which the owner may echo back).
  let owners = untrack(() => own.share.value);
  let committed: number | null = null;
  createEffect(on(() => own.share.value, (next) => {
    if (next === owners) return;
    owners = next;
    // The owner set another share itself: it wins, and replaces the kept one.
    if (next !== committed) setKept(null);
  }, { defer: true }));
  const value = () => clampTo(own.share, moving() ?? kept() ?? own.share.value);
  const row = () => (own.direction ?? "row") === "row";
  // Built once: `second` is made anew each time it is read, and it is read twice below (whether
  // there is one, then to draw it). Read bare, everything in it existed twice, one copy off screen.
  const second = children(() => own.second);
  let box: HTMLDivElement | undefined;
  let firstBox: HTMLDivElement | undefined;
  let secondBox: HTMLDivElement | undefined;
  // Whether it takes turns at all, not which region: a turn changes no observer and tells nothing.
  const turns = createMemo(() => own.narrow !== undefined);
  const narrowNow = createRegionTurns({ box: () => box, on: turns, onNarrow: (n) => { untrack(() => own.onNarrow?.(n)); } });
  // The region shown changed while narrow: the focus goes with it (lib/turnFocus.ts).
  const cameFrom: { first: HTMLElement | null; second: HTMLElement | null } = { first: null, second: null };
  createEffect(on(() => own.narrow, (next, before) => {
    if (next === undefined || before === undefined || next === before || !narrowNow()) return;
    const leaving = before === "first" ? firstBox : secondBox;
    const had = document.activeElement;
    // The body: the focused control was removed by the same update (the last file tab closed from
    // the keyboard), so the focus has left the region turned away, with nowhere to go back to.
    const lost = had === null || had === document.body;
    if (!lost && !(had instanceof HTMLElement && leaving?.contains(had) === true)) return;
    if (!lost && had instanceof HTMLElement) cameFrom[before] = had;
    const shown = next === "first" ? firstBox : secondBox;
    queueMicrotask(() => {
      const to = next === "first" ? listFocusTarget(shown ?? null, cameFrom.first) : (cameFrom.second?.isConnected === true && shown?.contains(cameFrom.second) === true ? cameFrom.second : shown);
      to?.focus({ preventScroll: true });
    });
  }));
  const regionLook = (which: "first" | "second") => (own.narrow === undefined ? undefined : own.narrow === which ? REGION_SHOWN : REGION_AWAY);
  /** Percent per pixel: the box's length along the bar's axis. */
  const perPixel = () => {
    const r = box?.getBoundingClientRect();
    const length = (row() ? r?.width : r?.height) ?? 0;
    return length > 0 ? 100 / length : 0;
  };
  return (
    <div
      {...rest}
      ref={box}
      class={classes(cx("ui-splitter flex min-block-0 min-inline-0", !row() && "flex-col", turns() && SPLIT_TURNS), own.class)}
      data-direction={row() ? "row" : "column"}
      data-narrow={own.narrow}
    >
      <div ref={firstBox} class={cx(REGION, "flex-none", regionLook("first"))} style={{ "flex-basis": `${value()}%` }} tabindex={turns() ? "-1" : undefined} data-region="first">{own.first}</div>
      <Splitter
        class={turns() ? BAR_TURNS : undefined}
        label={own.label}
        orientation={row() ? "vertical" : "horizontal"}
        value={value()}
        min={own.share.min}
        max={own.share.max}
        valueText={percentText(value())}
        perPixel={perPixel}
        onMove={setMoving}
        onCommit={(v) => {
          setMoving(null);
          const share = Math.round(v * 10) / 10;
          committed = share;
          setKept(share);
          own.onChange?.(share);
        }}
      />
      <Show when={second()}>
        <div ref={secondBox} class={cx(REGION, "flex-[1_1_0]", regionLook("second"))} tabindex={turns() ? "-1" : undefined} data-region="second">{second()}</div>
      </Show>
    </div>
  );
}

/**
 * While `on`, whether the box is under 40rem wide (lib/turnFocus.ts), following it, and
 * `onNarrow` once first measured and at each crossing. Off (no `narrow` prop), nothing is measured
 * nor sent. Without ResizeObserver (jsdom), never narrow.
 */
function createRegionTurns(o: { box: () => HTMLElement | undefined; on: () => boolean; onNarrow: (narrow: boolean) => void }): () => boolean {
  const [narrow, setNarrow] = createSignal(false);
  createEffect(() => {
    const box = o.box();
    if (!o.on() || box === undefined || typeof ResizeObserver !== "function") return;
    let told: boolean | null = null;
    const measure = () => {
      const now = turnsAt(box.getBoundingClientRect().width, rootRem());
      setNarrow(now);
      if (now !== told) {
        told = now;
        o.onNarrow(now);
      }
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(box);
    onCleanup(() => { observer.disconnect(); setNarrow(false); });
  });
  return narrow;
}
