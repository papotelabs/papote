// The spacer of a header led by its tabs (`lead: "tabs"`, PageHeader.tsx), which also says when
// that header draws its meta: the meta gives way before the tabs, which then scroll. Measured, not a
// breakpoint (pageHeaderModel.ts's metaFits): whether the strip's list scrolls, the free room this
// spacer holds, the meta's width. Followed through the strip's `data-more` (stripScroll.ts sets it
// when tabs leave the view), a strip or a meta drawn or gone, and the sizes of the spacer, the meta
// and the list. Drawn only in such a header, so no other header pays for its observers.

import { onCleanup, onMount } from "solid-js";
import { metaFits } from "./pageHeaderModel";

export interface MetaRoomProps {
  class: string;
  /** The space the row puts between its items, in px. */
  gap: number;
  /** The meta's box, when drawn. */
  meta: () => HTMLElement | undefined;
  /** Told whether the meta fits on the row, when that changes. */
  onShown: (shown: boolean) => void;
}

export function MetaRoom(props: MetaRoomProps) {
  let spacer: HTMLElement | undefined;
  onMount(() => {
    const row = spacer?.parentElement;
    if (!spacer || !row) return;
    const self = spacer;
    let shown = true;
    const listOf = () => row.querySelector<HTMLElement>(".ui-tabs-list");
    const read = () => {
      const list = listOf();
      const overflow = list !== null && list.scrollWidth > list.clientWidth + 1;
      const next = metaFits(shown, overflow, self.getBoundingClientRect().width, props.meta()?.getBoundingClientRect().width ?? 0, props.gap);
      if (next !== shown) props.onShown(next);
      shown = next;
    };
    const sizes = typeof ResizeObserver === "function" ? new ResizeObserver(read) : null;
    let watched: (HTMLElement | null | undefined)[] = [];
    /** Watches the sizes of what is drawn now: the spacer, the meta, the list. */
    const observe = () => {
      const now = [self, props.meta(), listOf()];
      if (!sizes || now.every((el, i) => el === watched[i])) return;
      sizes.disconnect();
      for (const el of now) if (el) sizes.observe(el);
      watched = now;
    };
    observe();
    read();
    const changes = new MutationObserver(() => { observe(); read(); });
    changes.observe(row, { childList: true, subtree: true, attributes: true, attributeFilter: ["data-more"] });
    onCleanup(() => {
      sizes?.disconnect();
      changes.disconnect();
      if (!shown) props.onShown(true);
    });
  });
  return <span class={props.class} aria-hidden="true" ref={(el) => { spacer = el; }} />;
}
