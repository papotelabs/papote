// The keyboard rules the library's lists of buttons share (Listbox, Rail) and the splitter's
// arithmetic, as plain functions: which item an arrow key, Home, End or a typed letter moves to,
// and where a key or a drag puts a splitter. No DOM here, so they are tested alone.

export type Orientation = "vertical" | "horizontal";

/** The keys that move back and forth in a list of this orientation; ← and → swap in a right-to-left one. */
function arrowsOf(orientation: Orientation, rtl: boolean): [back: string, forth: string] {
  if (orientation === "vertical") return ["ArrowUp", "ArrowDown"];
  return rtl ? ["ArrowRight", "ArrowLeft"] : ["ArrowLeft", "ArrowRight"];
}

/** The keys that move a bar toward its start and toward its end (a horizontal bar moves up and down). */
function splitterArrows(orientation: Orientation, rtl: boolean): [toStart: string, toEnd: string] {
  if (orientation !== "vertical") return ["ArrowUp", "ArrowDown"];
  return rtl ? ["ArrowRight", "ArrowLeft"] : ["ArrowLeft", "ArrowRight"];
}

/**
 * The index focus moves to from `from` for `key`, skipping the items `enabled` refuses, wrapping
 * at the ends; null for a key that moves nothing. `rtl` swaps ← and → in a horizontal list.
 */
export function moveIndex(
  count: number,
  from: number,
  key: string,
  orientation: Orientation,
  enabled: (i: number) => boolean = () => true,
  rtl = false,
): number | null {
  const [back, forth] = arrowsOf(orientation, rtl);
  // A position that is not a number (a lookup that failed) is no position: as none focused.
  const origin = Number.isFinite(from) ? from : -1;
  let start: number;
  let step: number;
  switch (key) {
    case forth: start = origin + 1; step = 1; break;
    case back: start = origin < 0 ? count - 1 : origin - 1; step = -1; break;
    case "Home": start = 0; step = 1; break;
    case "End": start = count - 1; step = -1; break;
    default: return null;
  }
  const wraps = key === forth || key === back;
  for (let n = 0; n < count; n += 1) {
    const at = start + n * step;
    if (!wraps && (at < 0 || at >= count)) return null;
    const i = wraps ? ((at % count) + count) % count : at;
    if (enabled(i)) return i;
  }
  return null;
}

/** The next item after `from` whose label starts with `typed` (case and accents aside), or null. */
export function typeaheadIndex(labels: readonly string[], from: number, typed: string, enabled: (i: number) => boolean = () => true): number | null {
  const want = fold(typed);
  if (want === "") return null;
  for (let n = 1; n <= labels.length; n += 1) {
    const i = (from + n + labels.length) % labels.length;
    if (enabled(i) && fold(labels[i] ?? "").startsWith(want)) return i;
  }
  return null;
}

/** Letters typed within this many milliseconds make one type-ahead search. */
export const TYPEAHEAD_MS = 700;

/**
 * The letters of one type-ahead search (Listbox, VirtualList): a letter typed within
 * {@link TYPEAHEAD_MS} of the last adds to it, a later one starts a new search.
 */
export class Typeahead {
  private typed = "";
  private at = Number.NEGATIVE_INFINITY;
  private readonly now: () => number;

  constructor(now: () => number = () => performance.now()) {
    this.now = now;
  }

  /** Adds `char` to the search under way, or starts one with it; answers the whole search. */
  type(char: string): string {
    const t = this.now();
    this.typed = this.typingAt(t) ? this.typed + char : char;
    this.at = t;
    return this.typed;
  }

  /** Whether a search is under way: a letter was typed less than {@link TYPEAHEAD_MS} ago. */
  typing(): boolean {
    return this.typingAt(this.now());
  }

  private typingAt(t: number): boolean {
    return this.typed !== "" && t - this.at < TYPEAHEAD_MS;
  }
}

function fold(text: string): string {
  return text.normalize("NFD").replace(/\p{Diacritic}/gu, "").toLocaleLowerCase().trim();
}

/** A splitter's value, its bounds and its key step. */
export interface SplitRange {
  value: number;
  min: number;
  max: number;
  /** One arrow press; Shift multiplies it by {@link BIG_STEP}. */
  step: number;
}

export const BIG_STEP = 10;

export function clampTo(range: Pick<SplitRange, "min" | "max">, value: number): number {
  return Math.min(range.max, Math.max(range.min, value));
}

/**
 * The value a key moves a splitter to, or null for a key it ignores. The value is the size of the
 * region `grows` names: `before` the bar (left or above), or `after` it. → (or ↓) moves the bar
 * toward the end, which grows the region before it; `rtl` mirrors ← and →.
 */
export function splitterKey(
  range: SplitRange,
  e: { key: string; shiftKey: boolean },
  orientation: Orientation,
  grows: "before" | "after",
  rtl = false,
): number | null {
  const step = range.step * (e.shiftKey ? BIG_STEP : 1);
  const [toStart, toEnd] = splitterArrows(orientation, rtl);
  const sign = grows === "before" ? 1 : -1;
  switch (e.key) {
    case toEnd: return clampTo(range, range.value + sign * step);
    case toStart: return clampTo(range, range.value - sign * step);
    case "Home": return range.min;
    case "End": return range.max;
    default: return null;
  }
}

/**
 * The value a drag puts a splitter at: `moved` pixels along its axis since the press (toward the
 * end positive), `perPixel` units of value per pixel.
 */
export function splitterDrag(range: Pick<SplitRange, "min" | "max">, startValue: number, moved: number, perPixel: number, grows: "before" | "after"): number {
  return clampTo(range, startValue + (grows === "before" ? 1 : -1) * moved * perPixel);
}

/** A press that moved less than this, in pixels, is a click, not a drag. */
export const DRAG_SLOP = 3;
