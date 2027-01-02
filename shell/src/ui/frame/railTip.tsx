// The tabs rail's tooltip (TabsRail.tsx): a control's name beside the rail, for the collapse
// button always and for every tab, Marketplace and All tabs while the rail shows its icons alone. As `ui-rail`'s
// (ui/lib/Rail.tsx): after RAIL_TIP_DELAY_MS under the pointer, at once on keyboard focus, gone on
// a blur, a press, Escape or the pointer leaving, and not again after a press until the pointer has
// left. Drawn `fixed` beside the control rather than inside it, for the rail's list scrolls and would
// clip it; on the rail's end side (the right, the left in right-to-left). The control keeps its own
// accessible name: the tip is aria-hidden.

import { Show, createSignal, onCleanup } from "solid-js";
import { RAIL_TIP_DELAY_MS } from "../lib/Rail";
import { cx } from "../lib/native";

/** The tip's box, from `ui-rail`'s: the tooltip colours, a small arrow toward the rail. */
const TIP = cx(
  "ui-rail-tip pointer-events-none fixed z-40 -translate-y-1/2 rounded-sm bg-tip-bg px-[0.65rem] py-[0.4rem]",
  "text-start font-sans text-sm leading-[1.4] font-semibold whitespace-nowrap text-white shadow-card",
  "after:absolute after:inset-bs-[50%] after:mbs-[-5px] after:border-[5px] after:border-transparent after:content-['']",
  // Logical sides: the arrow is on the tip's edge toward the rail in either direction.
  "after:end-full after:border-e-tip-bg",
);

/** The gap between the control and its tip, in px. */
const GAP_PX = 10;

interface Shown {
  key: string;
  text: string;
  el: Element;
  /** Where the tip stands: the control's middle, and its edge toward the page. */
  top: number;
  side: { left: number } | { right: number };
}

/** Whether `el` has the keyboard's focus (a pointer's press focuses it too, without the ring). */
function keyboardFocused(el: Element): boolean {
  try {
    return el.matches(":focus-visible");
  } catch {
    return true;
  }
}

function placeOf(key: string, text: string, el: Element): Shown {
  const r = el.getBoundingClientRect();
  const rtl = getComputedStyle(el).direction === "rtl";
  return { key, text, el, top: r.top + r.height / 2, side: rtl ? { right: window.innerWidth - r.left + GAP_PX } : { left: r.right + GAP_PX } };
}

export function createRailTip() {
  const [hovered, setHovered] = createSignal<Shown | null>(null);
  const [focused, setFocused] = createSignal<Shown | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  let pressed: string | null = null;
  const wait = () => { clearTimeout(timer); };
  onCleanup(wait);
  const shown = () => hovered() ?? focused();
  const hide = () => {
    wait();
    setHovered(null);
    setFocused(null);
  };
  /** The list scrolled: the pointer's tip goes, the focused control's follows it. */
  const moved = () => {
    wait();
    setHovered(null);
    const f = focused();
    if (f) setFocused(f.el.isConnected ? placeOf(f.key, f.text, f.el) : null);
  };
  /** The handlers a control spreads to have the tip `text` (none while `on` says no). */
  const handlers = (key: string, text: () => string, on: () => boolean = () => true) => ({
    onPointerEnter: (e: PointerEvent & { currentTarget: HTMLElement }) => {
      wait();
      if (!on() || pressed === key) return;
      const el = e.currentTarget;
      timer = setTimeout(() => { setHovered(placeOf(key, text(), el)); }, RAIL_TIP_DELAY_MS);
    },
    onPointerLeave: () => {
      wait();
      pressed = null;
      if (hovered()?.key === key) setHovered(null);
    },
    onPointerDown: () => {
      pressed = key;
      hide();
    },
    onFocus: (e: FocusEvent & { currentTarget: HTMLElement }) => {
      if (on() && keyboardFocused(e.currentTarget)) setFocused(placeOf(key, text(), e.currentTarget));
    },
    onBlur: () => {
      if (focused()?.key === key) setFocused(null);
    },
  });
  /** The tip itself, drawn once in the rail. */
  const view = () => (
    <Show when={shown()}>
      {(s) => (
        <span class={TIP} style={{ top: `${String(s().top)}px`, ...pixels(s().side) }} aria-hidden="true" data-part="rail-tip" data-tip-for={s().key}>
          {s().text}
        </span>
      )}
    </Show>
  );
  return { handlers, hide, moved, shown, view };
}

function pixels(side: Shown["side"]): Record<string, string> {
  return "left" in side ? { left: `${String(side.left)}px` } : { right: `${String(side.right)}px` };
}

export type RailTip = ReturnType<typeof createRailTip>;
