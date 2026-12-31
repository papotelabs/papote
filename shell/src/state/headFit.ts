// Which parts of the open conversation's status line (its header's second row) are drawn at a
// width (mockups: conversation/header-redo, 2 and 3). Row 2 keeps one line of whole items: as it
// narrows, parts leave whole in one order (`RANK`), never cut mid-word, and stay one hover or one
// press away (the chips' tooltips and panels, the usage meter's Details). With room they may come
// back from the widths of `COME_BACK`, and only once the row really holds them: the view measures
// (ui/dock/headFit.tsx) and asks `fitLevel` for the first level whose parts fit.

/** A part of the status line that may leave it. The state, the avatar, the folder icon and the context ring never do. */
export type FitPart = "tags" | "approval" | "effort" | "context" | "branch" | "cost" | "model" | "agent";

/** Each part's rank: a level of n leaves out every part ranked n or lower. "context" is the word after the percent. */
const RANK: Readonly<Record<FitPart, number>> = {
  tags: 1,
  approval: 2,
  effort: 3,
  context: 3,
  branch: 4,
  cost: 5,
  model: 6,
  agent: 7,
};

/** The level at which every part that may leave has left. */
export const FIT_MOST = 7;

/** From which width, in rem, a level may be reached: the tags and approval level at 48, effort and "context" at 40, the branch at 34, the cost at 28. */
const COME_BACK: readonly { from: number; level: number }[] = [
  { from: 48, level: 0 },
  { from: 40, level: 2 },
  { from: 34, level: 3 },
  { from: 28, level: 4 },
];
/** Under 28rem: the cost has left too. */
const NARROW_LEVEL = 5;

/** The least level a row this wide (in rem) may show; 0 for a row not laid out (no width yet). */
export function leastLevel(widthRem: number): number {
  if (!(widthRem > 0)) return 0;
  return COME_BACK.find((step) => widthRem >= step.from)?.level ?? NARROW_LEVEL;
}

/**
 * The level the row is drawn at: the least its width allows, then one more while `overflowsAt`
 * says the row drawn at that level does not hold its parts whole, up to FIT_MOST.
 */
export function fitLevel(widthRem: number, overflowsAt: (level: number) => boolean): number {
  let level = leastLevel(widthRem);
  while (level < FIT_MOST && overflowsAt(level)) level += 1;
  return level;
}

/** Whether `part` is drawn at `level`. */
export function shownAt(part: FitPart, level: number): boolean {
  return RANK[part] > level;
}
