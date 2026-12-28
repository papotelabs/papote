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

/** Keeps the list `list()` gives at mount at its end as it grows, until the person scrolls up. */
export function createFollowEnd(list: () => HTMLElement | undefined): FollowEnd {
  let stick = true;
  /**
   * The next frame brings the list to its end: decided when the change comes, not in that frame. A
   * conversation just opened settles its messages' sizes (content-visibility) between the two, and
   * the scroll that keeps the view in place meanwhile would otherwise stop the following.
   */
  let pin = false;
  /** Where a button sent the list, until it lands or the person scrolls: its scroll events do not stop the following. */
  let heading: "top" | "end" | null = null;
  /** The items marked {@link SHOW_TOP} already shown from their top, or left to the person. */
  const shownTop = new WeakSet<Element>();
  const [ends, setEnds] = createSignal<Ends>({ top: true, end: true, overflows: false }, { equals: sameEnds });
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
    // A panel shown after being hidden (the phone's other tab; a collapsed one keeps its size) has
    // no height until then: its size change brings it to the end too.
    const onScroll = () => {
      const at = endsOf(el);
      if (heading !== null) {
        if (at[heading]) heading = null;
      } else if (el.clientHeight > 0) {
        stick = el.scrollHeight - el.scrollTop - el.clientHeight < EDGE;
      }
      setEnds(at);
    };
    // The person scrolls themself: a button's scroll under way gives way to theirs, and what was
    // to be shown from its top is theirs to place now (typing in a card that grows moves nothing).
    const manual = () => {
      heading = null;
      for (const item of Array.from(el.querySelectorAll(`[${SHOW_TOP}]`))) shownTop.add(item);
    };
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
    const input = ["wheel", "touchstart", "pointerdown", "keydown"] as const;
    el.addEventListener("scroll", onScroll, { passive: true });
    for (const name of input) el.addEventListener(name, manual, { passive: true });
    el.scrollTop = el.scrollHeight;
    setEnds(endsOf(el));
    onCleanup(() => {
      mutations.disconnect();
      sizes.disconnect();
      el.removeEventListener("scroll", onScroll);
      for (const name of input) el.removeEventListener(name, manual);
    });
  });

  return {
    ends,
    following: () => stick,
    unstick: () => { stick = false; pin = false; heading = null; },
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
