// Which tag chips the scenario list draws. The view builds element trees for the shell and cannot
// measure a width, so one line of the sidebar is a fixed budget of label characters.

/** Characters one line of the sidebar holds at its default width (about 380 px, about 7 short chips). */
export const LINE_BUDGET = 48;
/** What a chip costs besides its label: its padding and the gap before it. */
const CHIP_EXTRA = 3;
/** What the "+N more" chip costs, reserved when some tags are hidden. */
const MORE_COST = 10;

/** What the chip row shows. */
export interface TagChips {
  /** The tags to draw, in their order. */
  shown: readonly string[];
  /** How many tags are not drawn. */
  hidden: number;
  /** Whether a "+N more" chip (collapsed) or a "Show less" chip (expanded) follows the tags. */
  toggle: "more" | "less" | null;
}

const cost = (tag: string): number => tag.length + CHIP_EXTRA;

/**
 * The tags to draw. Collapsed: the chosen tags, always, and the others in order while they fit on one
 * line, with room kept for the "+N more" chip. Expanded: every tag, and a "Show less" chip. When every
 * tag fits on the line, nothing is hidden and there is no toggle.
 */
export function tagChips(tags: readonly string[], chosen: ReadonlySet<string>, expanded: boolean, budget = LINE_BUDGET): TagChips {
  const total = tags.reduce((sum, tag) => sum + cost(tag), 0);
  if (total <= budget) return { shown: tags, hidden: 0, toggle: null };
  if (expanded) return { shown: tags, hidden: 0, toggle: "less" };
  let room = budget - MORE_COST - tags.filter((tag) => chosen.has(tag)).reduce((sum, tag) => sum + cost(tag), 0);
  let full = false;
  const shown = tags.filter((tag) => {
    if (chosen.has(tag)) return true;
    if (full || cost(tag) > room) {
      full = true;
      return false;
    }
    room -= cost(tag);
    return true;
  });
  return { shown, hidden: tags.length - shown.length, toggle: "more" };
}
