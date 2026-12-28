// `ui-rail`: a bar of toggle buttons, each showing or hiding a pane (the mockup's pane bars: the
// tab's panes on the start side, the right side's panes at the end, and the compact bottom bar).
// Each item is a button with `aria-pressed`, an icon, a badge, and a tooltip with its name and
// state (vertical) or its label shown under the icon (horizontal). The tooltip waits half a second
// under the pointer, comes at once with keyboard focus and stays until a blur, a press or Escape
// (a pointer passing over does not take it), and stays away after a press until the pointer has
// left: the pane the press opened is where it would be drawn. Every item is a Tab stop; the
// arrow keys along the bar, Home and End move among them too. Calls back with the item's key;
// `menu` gives an item its right-click menu.

import { Index, Show, createSignal, createUniqueId, onCleanup, splitProps, type JSX } from "solid-js";
import type { Tone } from "@papote/plugin";
import { contextMenu, type MenuEntry } from "./contextMenu";
import { Icon } from "./Icon";
import { lib } from "./libStrings";
import { FOCUS_INSET } from "./look";
import { classes, cx, type Native } from "./native";
import { moveIndex, type Orientation } from "./roving";

/** A badge's text is cut to this: a rail button has room for a count. */
export const RAIL_BADGE_MAX = 4;

type Side = "start" | "end";

/** The bar: a column of square buttons on the page's edge, or a row of equal cells (the phone's). */
const RAIL: Record<Orientation, string> = {
  vertical: "ui-rail flex flex-col items-center gap-1 min-block-0 bg-surface-2 px-1 py-2",
  horizontal: "ui-rail grid grid-flow-col auto-cols-[minmax(0,1fr)] gap-0 min-block-0 bg-surface p-0",
};
/** A vertical bar's line toward the page. */
const RAIL_EDGE: Record<Side, string> = { start: "border-e border-border", end: "border-s border-border" };

const ITEM = cx(
  "ui-rail-item group relative flex-none border-0 bg-transparent p-0 text-muted hover:bg-veil hover:text-text",
  "[&_svg]:fill-none [&_svg]:stroke-current [&_svg]:stroke-[1.75] [&_svg]:[stroke-linecap:round] [&_svg]:[stroke-linejoin:round]",
  "aria-pressed:text-accent-text",
  FOCUS_INSET,
);
const ITEM_ORIENTATION: Record<Orientation, string> = {
  vertical: cx(
    "grid place-items-center inline-[2.4rem] block-[2.4rem] rounded-sm [&_svg]:inline-[1.3rem] [&_svg]:block-[1.3rem]",
    "aria-pressed:bg-surface aria-pressed:shadow-[inset_0_0_0_1px_var(--border)]",
  ),
  horizontal: cx(
    "flex flex-col items-center justify-center gap-[2px] min-block-[56px] min-inline-0 rounded-none px-1 text-xs font-semibold",
    "[&_svg]:inline-[1.35rem] [&_svg]:block-[1.35rem] aria-pressed:bg-accent-soft aria-pressed:shadow-[inset_0_3px_0_var(--accent)]",
  ),
};
/** A pressed vertical item's mark, a 3px accent bar on the side away from the page's edge. */
const PRESSED_MARK: Record<Side, string> = {
  start: "before:absolute before:inset-y-1 before:end-[calc(-1*var(--space-1))] before:inline-[3px] before:rounded-pill before:bg-accent before:content-['']",
  end: "before:absolute before:inset-y-1 before:start-[calc(-1*var(--space-1))] before:inline-[3px] before:rounded-pill before:bg-accent before:content-['']",
};
/** Another plugin lends the pane: a faded dot in the corner. */
const LENT =
  "after:absolute after:inset-be-[4px] after:end-[4px] after:inline-[5px] after:block-[5px] after:rounded-[50%] after:bg-plug after:opacity-55 after:content-['']";

const SEPARATOR: Record<Orientation, string> = {
  vertical: "ui-rail-sep flex-none inline-[1.4rem] block-px my-1 bg-border-strong",
  horizontal: "ui-rail-sep flex-none inline-px block-[1.4rem] my-auto bg-border-strong",
};

const BADGE =
  "ui-rail-badge absolute grid place-items-center min-inline-[1.05rem] block-[1.05rem] rounded-pill border-2 px-[3px] text-[0.625rem] font-extrabold leading-none";
const BADGE_ORIENTATION: Record<Orientation, string> = {
  vertical: "inset-bs-[-4px] end-[-4px] border-surface-2",
  horizontal: "inset-bs-[-5px] end-[-12px] border-surface",
};
/** The badge colours of the mockup's bars, by tone. */
const BADGE_TONE: Record<Tone, string> = {
  danger: "bg-need text-white",
  warning: "bg-review text-white",
  primary: "bg-accent text-on-accent",
  success: "bg-accent text-on-accent",
  neutral: "bg-plug-fill text-white",
};

/** A vertical item's tooltip shows this long after the pointer came over it. */
export const RAIL_TIP_DELAY_MS = 500;

/** Whether `el` has the keyboard's focus (a pointer's press focuses it too, without the ring). */
function keyboardFocused(el: Element): boolean {
  try {
    return el.matches(":focus-visible");
  } catch {
    return true;
  }
}

/**
 * Which button's tooltip shows (its place in the bar, as `Index` keeps the buttons): after
 * RAIL_TIP_DELAY_MS under the pointer, at once with keyboard focus, and not after a press until
 * the pointer has left it. The pointer's and the keyboard's are kept apart: the pointer leaving
 * takes its own tooltip away, and the focused button's comes back until a blur, a press or Escape.
 * A button that goes away (its pane did) takes its tooltip and its pending wait with it.
 */
function createRailTips() {
  const [hovered, setHovered] = createSignal<number | null>(null);
  const [focused, setFocused] = createSignal<number | null>(null);
  let timer: ReturnType<typeof setTimeout> | undefined;
  /** The button the pending wait is for. */
  let waiting: number | null = null;
  let pressed: number | null = null;
  const wait = () => {
    clearTimeout(timer);
    waiting = null;
  };
  onCleanup(wait);
  return {
    shown: (): number | null => hovered() ?? focused(),
    enter: (at: number) => {
      wait();
      if (pressed === at) return;
      waiting = at;
      timer = setTimeout(() => {
        waiting = null;
        setHovered(at);
      }, RAIL_TIP_DELAY_MS);
    },
    leave: (at: number) => {
      wait();
      pressed = null;
      if (hovered() === at) setHovered(null);
    },
    press: (at: number) => {
      wait();
      pressed = at;
      setHovered(null);
      setFocused(null);
    },
    focus: (at: number, el: Element) => {
      if (keyboardFocused(el)) setFocused(at);
    },
    blur: (at: number) => {
      if (focused() === at) setFocused(null);
    },
    hide: () => {
      wait();
      setHovered(null);
      setFocused(null);
    },
    gone: (at: number) => {
      if (waiting === at) wait();
      if (pressed === at) pressed = null;
      if (hovered() === at) setHovered(null);
      if (focused() === at) setFocused(null);
    },
  };
}

/** A vertical item's name and state, beside the bar, pointing at it; shown while `data-shown` (createRailTips). */
const TIP = cx(
  "ui-rail-tip pointer-events-none absolute inset-bs-[50%] z-40 hidden -translate-y-1/2 rounded-sm bg-tip-bg px-[0.65rem] py-[0.4rem]",
  "text-start font-sans text-xs leading-[1.4] font-normal whitespace-nowrap text-tip-text shadow-card data-shown:block",
  "after:absolute after:inset-bs-[50%] after:mbs-[-5px] after:border-[5px] after:border-transparent after:content-['']",
);
const TIP_SIDE: Record<Side, string> = {
  start: "start-[calc(100%+10px)] after:end-full after:border-e-tip-bg",
  end: "end-[calc(100%+10px)] after:start-full after:border-s-tip-bg",
};

export interface RailEntry {
  key: string;
  /** The tooltip's title (or the label under the icon) and the accessible name. */
  label: string;
  /** A Lucide name. */
  icon?: string;
  /** Drawn instead of `icon` (the shell's own glyphs). Not in the plugin contract. */
  glyph?: (() => JSX.Element);
  /** The tooltip's second line: the item's state. */
  detail?: string;
  badge?: string;
  badgeTone?: Tone;
  pressed?: boolean;
  /** Another plugin lends the pane: the plugins' mark. */
  lent?: boolean;
  /** A divider stands before it. */
  separated?: boolean;
  /** The accessible name, when it says more than the label and badge (the shell's own). */
  name?: string;
  /** The id of the region it shows, while pressed. */
  controls?: string;
}

export interface RailProps extends Native<HTMLElement> {
  /** The bar's accessible name. */
  label: string;
  /** The page edge it stands on: the pressed mark and tooltips point away from it. */
  side?: "start" | "end";
  orientation?: Orientation;
  items: readonly RailEntry[];
  onSelect?: (key: string, el: HTMLButtonElement) => void;
  /** An item's right-click menu (contextMenu.ts), asked as it opens; none, or null: the next one out. */
  menu?: ((key: string) => readonly MenuEntry[] | null);
}

export function Rail(props: RailProps) {
  const [own, rest] = splitProps(props, ["label", "side", "orientation", "items", "onSelect", "menu", "class", "onKeyDown"]);
  const orientation = (): Orientation => own.orientation ?? "vertical";
  const prefix = createUniqueId();
  const tips = createRailTips();
  const onKey = (e: KeyboardEvent & { currentTarget: HTMLElement; target: Element }) => {
    if (typeof own.onKeyDown === "function") own.onKeyDown(e);
    if (e.key === "Escape") tips.hide();
    if (e.defaultPrevented || e.altKey || e.ctrlKey || e.metaKey || e.shiftKey) return;
    const buttons = [...e.currentTarget.querySelectorAll<HTMLButtonElement>("button.ui-rail-item")];
    const at = buttons.indexOf(document.activeElement as HTMLButtonElement);
    if (at < 0) return;
    const rtl = getComputedStyle(e.currentTarget).direction === "rtl";
    const to = moveIndex(buttons.length, at, e.key, orientation(), (i) => buttons[i]?.disabled !== true, rtl);
    if (to === null) return;
    e.preventDefault();
    buttons[to]?.focus();
  };
  return (
    <nav
      {...rest}
      class={classes(cx(RAIL[orientation()], orientation() === "vertical" && RAIL_EDGE[own.side ?? "start"]), own.class)}
      aria-label={own.label}
      data-side={own.side ?? "start"}
      data-orientation={orientation()}
      onKeyDown={onKey}
    >
      <Index each={own.items}>
        {(item, i) => {
          const tip = `${prefix}-${i}`;
          // The button goes (a pane went away): its tooltip and its wait go with it.
          onCleanup(() => { tips.gone(i); });
          const badge = () => item().badge?.trim().slice(0, RAIL_BADGE_MAX) ?? "";
          const name = () => item().name ?? (badge() !== "" ? lib("rail.badge", { label: item().label, badge: badge() }) : item().label);
          const horizontal = () => orientation() === "horizontal";
          return (
            <>
              <Show when={item().separated && i > 0}><span class={SEPARATOR[orientation()]} aria-hidden="true" /></Show>
              <button
                ref={(el) => { if (own.menu) contextMenu(el, () => own.menu?.(item().key) ?? null); }}
                type="button"
                class={cx(
                  ITEM,
                  ITEM_ORIENTATION[orientation()],
                  item().pressed === true && !horizontal() && PRESSED_MARK[own.side ?? "start"],
                  item().lent === true && LENT,
                )}
                data-lent={item().lent === true ? "" : undefined}
                aria-pressed={item().pressed === true}
                aria-controls={item().pressed === true ? item().controls : undefined}
                aria-label={horizontal() ? undefined : name()}
                aria-describedby={!horizontal() && item().detail ? tip : undefined}
                data-key={item().key}
                onClick={(e) => { own.onSelect?.(item().key, e.currentTarget); }}
                onPointerEnter={() => { tips.enter(i); }}
                onPointerLeave={() => { tips.leave(i); }}
                onPointerDown={() => { tips.press(i); }}
                onFocus={(e) => { tips.focus(i, e.currentTarget); }}
                onBlur={() => { tips.blur(i); }}
              >
                <span class={horizontal() ? "ui-rail-icon relative inline-flex items-center justify-center" : "ui-rail-icon contents"}>
                  <Show when={item().glyph} fallback={<Icon name={item().icon ?? "panel-left"} />}>{(g) => g()()}</Show>
                  <Show when={badge() !== ""}>
                    <span
                      class={cx(BADGE, BADGE_ORIENTATION[orientation()], BADGE_TONE[item().badgeTone ?? "neutral"])}
                      aria-hidden={horizontal() ? undefined : "true"}
                    >
                      <Show when={horizontal()}><span class="sr-only">: </span></Show>
                      {badge()}
                    </span>
                  </Show>
                </span>
                <Show
                  when={horizontal()}
                  fallback={
                    <span class={cx(TIP, TIP_SIDE[own.side ?? "start"])} id={tip} aria-hidden="true" data-shown={tips.shown() === i ? "" : undefined}>
                      <b class="block text-sm font-semibold text-white">{item().label}</b>
                      <Show when={item().detail}>{(d) => <span class="block">{d()}</span>}</Show>
                    </span>
                  }
                >
                  <span class="ui-rail-label max-inline-full truncate">{item().label}</span>
                </Show>
              </button>
            </>
          );
        }}
      </Index>
    </nav>
  );
}
