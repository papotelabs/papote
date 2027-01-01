// The turns of a tab's pane and its page in a narrow work area (state/paneTurn.ts says when each
// comes), for WorkArea.tsx: whether the work area is narrow now (under 40rem, Panes.tsx's
// PANE_TURNS_BELOW, measured on its box), the turn the address gives, and the focus that follows a
// turn the person asked for (lib/turnFocus.ts, as a `ui-splitter`'s regions do): to the page when
// it takes over, back to the row it came from when the list returns. Wide, no focus moves.

import { createEffect, createSignal, on, onCleanup, onMount } from "solid-js";
import type { NavigateMessage } from "../../plugins/protocol";
import { routeNamesPane, setPaneTurn, turnOfPath } from "../../state/paneTurn";
import { listFocusTarget, rootRem, turnsAt } from "../lib/turnFocus";

export interface PaneTurns {
  narrow: () => boolean;
  /** The page's turn (a file was opened), the focus moving to it when narrow. */
  toPage: () => void;
  /** The list's turn, the focus going back to the row the page was opened from when narrow. */
  toList: () => void;
  /** A pane's view moved the address: a path named opens the page. */
  paneNavigated: () => void;
  /** The page's view moved the address: a route naming a pane brings its list back. */
  pageNavigated: (m: NavigateMessage) => void;
}

export function createPaneTurns(o: { box: () => HTMLElement | undefined; tab: () => string | null; path: () => readonly string[] }): PaneTurns {
  const [narrow, setNarrow] = createSignal(false);
  onMount(() => {
    const box = o.box();
    if (!box || typeof ResizeObserver !== "function") return;
    const measure = () => { setNarrow(turnsAt(box.clientWidth, rootRem())); };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(box);
    onCleanup(() => { observer.disconnect(); });
  });
  /** The pane's row the page was last opened from. */
  let cameFrom: HTMLElement | null = null;
  const focusSoon = (find: () => HTMLElement | null) => {
    if (!narrow()) return;
    queueMicrotask(() => { find()?.focus({ preventScroll: true }); });
  };
  /** Whether the focus is in the region with that id (the pane's `tab-pane`, the page's `work-area`). */
  const focusIn = (id: string): boolean => {
    const had = document.activeElement;
    return had instanceof HTMLElement && had.closest(`#${id}`) !== null;
  };
  // Another tab, or the address moved under it: the turn the address gives. Narrow, a focus in the
  // region it turns away goes with the turn, as when the person asked for it.
  createEffect(on([o.tab, () => o.path().join("/")], (now, before) => {
    if (before !== undefined && before[0] !== now[0]) cameFrom = null;
    const turn = turnOfPath(o.path());
    if (turn === "page" && focusIn("tab-pane")) toPage();
    else if (turn === "list" && focusIn("work-area")) toList();
    else setPaneTurn(turn);
  }));
  function toPage(): void {
    const had = document.activeElement;
    if (had instanceof HTMLElement && had.closest("#tab-pane") !== null) cameFrom = had;
    setPaneTurn("page");
    focusSoon(() => document.getElementById("work-area"));
  }
  function toList(): void {
    setPaneTurn("list");
    focusSoon(() => listFocusTarget(document.getElementById("tab-pane"), cameFrom));
  }
  return {
    narrow,
    toPage,
    toList,
    paneNavigated: () => { if (o.path().length > 0) toPage(); },
    pageNavigated: (m) => { if (routeNamesPane(m.route, window.location.href)) toList(); },
  };
}
