// A conversation's messages keep to their end while text streams in, unless the person scrolled up
// to read (`createFollowEnd`); two buttons at the end of a strip under them (`ScrollEnds`): Go to the
// top, which stops the following, and Go to the latest message, which starts it again. Each fades
// out where it has nowhere to go; the strip goes while the messages fit without scrolling. Shown,
// it makes the messages shorter, so they still scroll: it never comes and goes at one size.

import { createSignal, onCleanup, onMount, type Accessor } from "solid-js";
import { cvt } from "../../state/conversationStrings";
import { IconButton } from "../lib";
import * as L from "./endsLook";

/** How near an end counts as at it, in px; near the bottom one, new text keeps the list at its end. */
export const EDGE = 48;

/** Where the list stands: at its top, at its end, and whether it scrolls at all. */
export interface Ends {
  top: boolean;
  end: boolean;
  overflows: boolean;
}

interface Box {
  scrollTop: number;
  scrollHeight: number;
  clientHeight: number;
}

/** Where `box` stands. A box with no height (a panel hidden) neither scrolls nor has anywhere to go. */
export function endsOf(box: Box): Ends {
  const overflows = box.clientHeight > 0 && box.scrollHeight - box.clientHeight > 1;
  return {
    overflows,
    top: !overflows || box.scrollTop < EDGE,
    end: !overflows || box.scrollHeight - box.scrollTop - box.clientHeight < EDGE,
  };
}

const sameEnds = (a: Ends, b: Ends): boolean => a.top === b.top && a.end === b.end && a.overflows === b.overflows;

export interface FollowEnd {
  ends: Accessor<Ends>;
  /** Whether new content brings the list to its end. */
  following: () => boolean;
  /** Stops following the end (the page brought a message into view). */
  unstick: () => void;
  toTop: () => void;
  toEnd: () => void;
}

/**
 * Marks what the list shows from its top, not its end, when following brings it in taller than the
 * view: a card that waits for the person (CardView.tsx), whose first question must not be scrolled
 * past. Each is shown so once; after that, or once the person scrolls or types, the end is followed.
 */
export const SHOW_TOP = "data-show-top";

/** Where `item` starts in `list`'s scroll, less its own scroll margin. */
function topIn(list: HTMLElement, item: HTMLElement): number {
  const margin = Number.parseFloat(getComputedStyle(item).scrollMarginBlockStart) || 0;
  return item.getBoundingClientRect().top - list.getBoundingClientRect().top + list.scrollTop - margin;
}

/** The first marked item not shown yet that is taller than the view; null when none. */
function tallNew(list: HTMLElement, shown: WeakSet<Element>): HTMLElement | null {
  for (const item of Array.from(list.querySelectorAll<HTMLElement>(`[${SHOW_TOP}]`))) {
    if (!shown.has(item) && item.getBoundingClientRect().height > list.clientHeight) return item;
  }
  return null;
}

/** A glide, unless the OS asks for less motion (or the page cannot say: jsdom has no `matchMedia`). */
const smooth = (): ScrollBehavior =>
  typeof window.matchMedia !== "function" || window.matchMedia("(prefers-reduced-motion: reduce)").matches ? "auto" : "smooth";

/** How long a scroll counts as the person's after their wheel, key or touch, in ms: a glide or a fling outlasts the event. */
const GESTURE_MS = 1000;

/** A key that scrolls the list up. */
const upKey = (e: KeyboardEvent): boolean =>
  e.key === "ArrowUp" || e.key === "PageUp" || e.key === "Home" || (e.key === " " && e.shiftKey);

/** A field's keys move its caret, not the list. */
const inField = (target: EventTarget | null): boolean =>
  target instanceof Element && target.closest("input, textarea, select, [contenteditable]:not([contenteditable='false'])") !== null;

/**
 * Runs `change`, which mounts or removes content above the view, and keeps what is read in place: the
 * same distance from the list's end. Reading the size lays the list out, so where the browser anchors
 * scrolling the view has already been kept and nothing moves twice; WebKit, which may not, is moved here.
 */
export function keepPlace(el: HTMLElement | undefined, change: () => void): void {
  if (!el) { change(); return; }
  const fromEnd = el.scrollHeight - el.scrollTop;
  change();
  const top = el.scrollHeight - fromEnd;
  if (Math.abs(el.scrollTop - top) > 1) el.scrollTop = top;
}

/** Keeps the list `list()` gives at mount at its end as it grows, until the person scrolls up. */
export function createFollowEnd(list: () => HTMLElement | undefined): FollowEnd {
  let stick = true;
  /**
   * The next frame brings the list to its end: decided when the change comes, not in that frame. A
   * conversation just opened settles its messages' sizes (content-visibility) between the two; only
   * the person scrolling up cancels it.
   */
  let pin = false;
  /** Where a button sent the list, until it lands or the person scrolls: its scroll events do not stop the following. */
  let heading: "top" | "end" | null = null;
  /** The items marked {@link SHOW_TOP} already shown from their top, or left to the person. */
  const shownTop = new WeakSet<Element>();
  const [ends, setEnds] = createSignal<Ends>({ top: true, end: true, overflows: false }, { equals: sameEnds });
  /** The person scrolls up: no more following, and a frame already asked for leaves the list where it is. */
  const leave = () => { stick = false; pin = false; };
  const go = (top: "top" | "end", following: boolean) => {
    const el = list();
    if (!el) return;
    stick = following;
    pin = false;
    heading = top;
    el.scrollTo({ top: top === "top" ? 0 : el.scrollHeight, behavior: smooth() });
  };

  onMount(() => {
    const el = list();
    if (!el) return;
    const place = () => ({ top: el.scrollTop, fromEnd: el.scrollHeight - el.clientHeight - el.scrollTop });
    /** Where the view stood after the last scroll or frame. */
    let last = place();
    /** When the person last turned the wheel, pressed a key or touched; whether a pointer is down on the list (its scroll bar dragged, text selected). */
    let inputAt = -Infinity;
    let held = false;
    const theirs = () => held || performance.now() - inputAt < GESTURE_MS;
    // Only the person stops the following, by moving away from the end; the browser's own scrolls
    // (anchoring, sizes settling, a clamp as the list shrinks) keep the distance to it, or reach it.
    // A panel shown after being hidden (the phone's other tab; a collapsed one keeps its size) has
    // no height until then: its size change brings it to the end too.
    const onScroll = () => {
      const at = endsOf(el);
      const was = last;
      last = place();
      if (heading !== null) {
        if (at[heading]) heading = null;
      } else if (el.clientHeight > 0) {
        const up = last.top < was.top - 0.5 && last.fromEnd > was.fromEnd + 0.5;
        const down = last.top > was.top + 0.5 && last.fromEnd < was.fromEnd - 0.5;
        if (up && theirs()) leave();
        else if (last.fromEnd <= 1 || (down && theirs() && last.fromEnd < EDGE)) stick = true;
      }
      setEnds(at);
    };
    // The person scrolls themself: a button's scroll under way gives way to theirs, and one up stops
    // the following before it lands (a glide's first step comes a frame or more later). What was to
    // be shown from its top is theirs to place now (typing in a card that grows moves nothing).
    const input = () => {
      heading = null;
      inputAt = performance.now();
      for (const item of Array.from(el.querySelectorAll(`[${SHOW_TOP}]`))) shownTop.add(item);
    };
    const canRise = () => el.scrollTop > 0;
    const wheel = (e: WheelEvent) => {
      input();
      if (e.deltaY < 0 && !e.ctrlKey && canRise()) leave();
    };
    const key = (e: KeyboardEvent) => {
      input();
      if (upKey(e) && !inField(e.target) && canRise()) leave();
    };
    let touchY: number | null = null;
    const touch = (e: TouchEvent) => {
      input();
      // A synthetic touch may carry no fingers.
      const y = (e as Partial<TouchEvent>).touches?.item(0)?.clientY ?? null;
      // A finger moving down brings the messages down: the list scrolls up.
      if (e.type === "touchmove" && touchY !== null && y !== null && y > touchY + 0.5 && canRise()) leave();
      touchY = y;
    };
    const press = () => { input(); held = true; };
    const release = () => { if (held) { held = false; inputAt = performance.now(); } };
    let queued = false;
    const update = () => {
      pin ||= stick;
      if (queued) return;
      queued = true;
      requestAnimationFrame(() => {
        queued = false;
        const tall = pin ? tallNew(el, shownTop) : null;
        if (tall) {
          // Its top in view: the following stops there, as if the person had scrolled up to it.
          shownTop.add(tall);
          el.scrollTop = topIn(el, tall);
          stick = false;
        } else if (pin) {
          el.scrollTop = el.scrollHeight;
          stick = true;
        }
        pin = false;
        last = place();
        setEnds(endsOf(el));
      });
    };
    // The list's own size, and each message's: one that grows late (an image loads, markdown or a
    // tool card settles, a block opens) moves the end without any node being added.
    const sizes = new ResizeObserver(update);
    sizes.observe(el);
    for (const child of Array.from(el.children)) sizes.observe(child);
    const mutations = new MutationObserver((records) => {
      for (const record of records) {
        if (record.target !== el) continue;
        for (const node of Array.from(record.addedNodes)) if (node instanceof Element) sizes.observe(node);
      }
      update();
    });
    mutations.observe(el, { childList: true, subtree: true, characterData: true });
    const touches = ["touchstart", "touchmove", "touchend"] as const;
    const releases = ["pointerup", "pointercancel"] as const;
    el.addEventListener("scroll", onScroll, { passive: true });
    el.addEventListener("wheel", wheel, { passive: true });
    el.addEventListener("keydown", key);
    el.addEventListener("pointerdown", press, { passive: true });
    for (const name of touches) el.addEventListener(name, touch, { passive: true });
    for (const name of releases) window.addEventListener(name, release);
    el.scrollTop = el.scrollHeight;
    last = place();
    setEnds(endsOf(el));
    onCleanup(() => {
      mutations.disconnect();
      sizes.disconnect();
      el.removeEventListener("scroll", onScroll);
      el.removeEventListener("wheel", wheel);
      el.removeEventListener("keydown", key);
      el.removeEventListener("pointerdown", press);
      for (const name of touches) el.removeEventListener(name, touch);
      for (const name of releases) window.removeEventListener(name, release);
    });
  });

  return {
    ends,
    following: () => stick,
    unstick: () => { leave(); heading = null; },
    toTop: () => { go("top", false); },
    toEnd: () => { go("end", true); },
  };
}

/** Go to the top and Go to the latest message, in their strip under the messages. */
export function ScrollEnds(props: { follow: FollowEnd; list: () => HTMLElement | undefined }) {
  // The pressed button fades out once there: the focus goes to the messages, which read on with the keys.
  const press = (to: () => void) => {
    to();
    props.list()?.focus({ preventScroll: true });
  };
  const look = (away: boolean) => L.END[away ? "hidden" : "shown"];
  return (
    <div class={L.ENDS[props.follow.ends().overflows ? "shown" : "hidden"]} data-scroll-ends="">
      <IconButton
        icon="arrow-up-to-line"
        label={cvt("ends.top")}
        class={look(props.follow.ends().top)}
        data-action="to-top"
        data-away={props.follow.ends().top ? "" : undefined}
        onPress={() => { press(props.follow.toTop); }}
      />
      <IconButton
        icon="arrow-down-to-line"
        label={cvt("ends.bottom")}
        class={look(props.follow.ends().end)}
        data-action="to-end"
        data-away={props.follow.ends().end ? "" : undefined}
        onPress={() => { press(props.follow.toEnd); }}
      />
    </div>
  );
}
