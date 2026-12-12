// One tangram figure per screen (logo mockup, in-app.html screen 3, "the rule I'd add"): every empty
// state that would show a figure claims it with the size of its area, and only the largest area's
// claim draws one; the others show their words and action alone. A page beats a pane, a pane beats a
// popover; between equals, the first to appear keeps it. A claim ends when its empty state goes.

import { createMemo, createRoot, createSignal, onCleanup, type Accessor } from "solid-js";

/** Where an empty state sits, from the largest area to the smallest. */
export type EmptyArea = "page" | "pane" | "popover";

const RANK: Record<EmptyArea, number> = { page: 3, pane: 2, popover: 1 };

export interface FigureClaim {
  readonly id: number;
  readonly area: EmptyArea;
}

/** The claim that draws its figure: the largest area's, the earliest among equals; null for none. */
export function figureWinner(claims: readonly FigureClaim[]): number | null {
  let best: FigureClaim | null = null;
  for (const claim of claims) {
    if (best === null || RANK[claim.area] > RANK[best.area] || (RANK[claim.area] === RANK[best.area] && claim.id < best.id)) best = claim;
  }
  return best?.id ?? null;
}

const [claims, setClaims] = createSignal<readonly FigureClaim[]>([]);
let nextId = 0;
// One memo for the whole app, made once and kept as long as it runs.
const winner = createRoot(() => createMemo(() => figureWinner(claims())));

/** Claims the screen's figure for an empty state in `area`, until the calling scope ends; answers whether it has it. */
export function claimFigure(area: EmptyArea): Accessor<boolean> {
  const id = nextId++;
  setClaims((list) => [...list, { id, area }]);
  onCleanup(() => { setClaims((list) => list.filter((c) => c.id !== id)); });
  return () => winner() === id;
}
