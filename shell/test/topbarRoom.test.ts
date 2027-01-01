// The top bar's columns from regular width (ui/frame/topbarLook.ts's BAR, BAR_ROOM, BAR_START).
// QA in a workspace "QA look" with the folder chip: at 1280px the name read "QA lo…", at 800px "Q…"
// and the branch "f…", while about 270px stood empty between the search and the right icons, as the
// search stayed centred on the window between two equal columns. The start now takes its parts'
// width first, the search leaving the centre and narrowing to its icon before a name of ordinary
// length is cut. jsdom lays nothing out: this reads the bar's own classes, works out the CSS they
// declare (the custom properties, `calc`, `max`, `clamp`, `cqw`) for each combination of parts, and
// lays the three columns out as the grid does, with the parts' boxes as measured in the preview.

import { describe, expect, it } from "vitest";
import { BAR, BAR_MIDDLE, BAR_ROOM, BAR_START, WORKSPACE_ITEMS } from "../src/ui/frame/topbarLook";
import { CHIP } from "../src/ui/lib/chipLook";

// The parts' widths in CSS pixels, measured in the preview (Chromium, the app's fonts) on 2027-01-01.
const PX = {
  /** One `ch` of the switcher's name (14px, semibold). */
  ch: 8.6,
  /** The brand box at each rail form; the stacked rail's with the dev pill. */
  brand: { labels: 176, stacked: 72, icons: 48 },
  brandDev: { labels: 176, stacked: 106, icons: 106 },
  /** Back and Forward with their 8px margin, and the rule with its margins. */
  history: 74,
  rule: 21,
  /** The switcher's button around its name (icon, gap, padding), and its ▾ button. */
  switchChrome: 39,
  arrow: 22,
  /** "QA look", whole. */
  qaLook: 48,
  /** The slash before the items, the branch chip around its name, a code-font character. */
  slash: 10,
  chipChrome: 43,
  mono: 8.4,
  /** The folder chip as its slash, icon and caret. */
  folder: 52,
  /** A quick button with the bar's 0.25rem padding: Publish (its icon), a count (icon, gap, digit); the gap before each. */
  publish: 26.2,
  count: 37.2,
  quickGap: 4,
  /** The bar's end: the robot, the bell and the gear; one more with the Screenshot plugin's camera. */
  end: 108,
  endCamera: 144,
};

interface State {
  width: number;
  form: "labels" | "stacked" | "icons";
  dev: boolean;
  items: boolean;
  folder: boolean;
  quick: 0 | 1 | 2;
}

/** The `has-[…]` conditions BAR_ROOM reads, by what the bar holds: an unknown one fails the test. */
const HAS: Record<string, (s: State) => boolean> = {
  "[data-part=dev-pill]": (s) => s.dev,
  "[data-area=workspace]_.ui-chip": (s) => s.items,
  "[data-area=workspace]_.ui-chip[data-join=end]": (s) => s.folder,
  "[data-area=workspace]_.ui-row+.ui-row>.ui-button": (s) => s.quick >= 1,
  "[data-area=workspace]_.ui-row+.ui-row>.ui-button~.ui-button": (s) => s.quick >= 2,
};

/** A class's parts split on the colons outside brackets: its variants, then its utility. */
function partsOf(cls: string): string[] {
  const out: string[] = [];
  let depth = 0;
  let at = 0;
  for (let i = 0; i < cls.length; i++) {
    const c = cls[i];
    if (c === "[" || c === "(") depth++;
    else if (c === "]" || c === ")") depth--;
    else if (c === ":" && depth === 0) { out.push(cls.slice(at, i)); at = i + 1; }
  }
  out.push(cls.slice(at));
  return out;
}

function variantHolds(v: string, s: State): boolean {
  if (v === "wide") return s.width >= 1200;
  if (v === "regular") return s.width >= 768;
  const min = /^min-\[(\d+(?:\.\d+)?)rem\]$/.exec(v);
  if (min) return s.width >= Number(min[1]) * 16;
  const form = /^data-\[form=(\w+)\]$/.exec(v);
  if (form) return s.form === form[1];
  if (v.startsWith("supports-[")) return true;
  const has = /^has-\[(.*)\]$/.exec(v);
  if (has) {
    const what = has[1] ?? "";
    const holds = HAS[what];
    if (!holds) throw new Error(`unknown has-[${what}]`);
    return holds(s);
  }
  throw new Error(`unknown variant ${v}`);
}

/** The custom properties a list declares for a state, the last that holds winning. */
function varsOf(list: string, s: State): Map<string, string> {
  const vars = new Map<string, string>();
  for (const cls of list.split(/\s+/)) {
    const parts = partsOf(cls);
    const decl = /^\[(--[\w-]+):(.*)\]$/.exec(parts.at(-1) ?? "");
    const [, name, value] = decl ?? [];
    if (name === undefined || value === undefined) continue;
    if (parts.slice(0, -1).every((v) => variantHolds(v, s))) vars.set(name, value.replaceAll("_", " "));
  }
  return vars;
}

/** Works out a CSS length in px: numbers in px, rem, ch, cqw (the bar's width); + - * /; calc, min, max, clamp, var. */
function lengthOf(text: string, vars: Map<string, string>, s: State): number {
  const tokens = text.match(/-?\d*\.?\d+(?:px|rem|ch|cqw)?|--[\w-]+|[a-z-]+\(|[()+\-*/,]/g) ?? [];
  let i = 0;
  const peek = () => tokens[i];
  const next = () => tokens[i++];
  const args = (): number[] => {
    const out = [sum()];
    while (peek() === ",") { next(); out.push(sum()); }
    if (next() !== ")") throw new Error(`no ) in ${text}`);
    return out;
  };
  const atom = (): number => {
    const t = next();
    if (t === undefined) throw new Error(`short: ${text}`);
    if (t === "(" || t === "calc(") { const v = sum(); next(); return v; }
    if (t === "max(") return Math.max(...args());
    if (t === "min(") return Math.min(...args());
    if (t === "clamp(") { const [lo = 0, v = 0, hi = 0] = args(); return Math.max(lo, Math.min(v, hi)); }
    if (t === "var(") {
      const name = next() ?? "";
      let fallback: number | null = null;
      if (peek() === ",") { next(); fallback = sum(); }
      next();
      const value = vars.get(name);
      if (value !== undefined) return lengthOf(value, vars, s);
      if (fallback === null) throw new Error(`${name} unset`);
      return fallback;
    }
    const n = /^(-?\d*\.?\d+)(px|rem|ch|cqw)?$/.exec(t);
    if (!n) throw new Error(`token ${t} in ${text}`);
    const unit = { px: 1, rem: 16, ch: PX.ch, cqw: s.width / 100, "": 1 }[n[2] ?? ""] ?? 1;
    return Number(n[1]) * unit;
  };
  const product = (): number => {
    let v = atom();
    while (peek() === "*" || peek() === "/") v = next() === "*" ? v * atom() : v / atom();
    return v;
  };
  function sum(): number {
    let v = product();
    while (peek() === "+" || peek() === "-") v = next() === "+" ? v + product() : v - product();
    return v;
  }
  return sum();
}

/** The value of the one class of `list` whose utility is `utility-[…]` at `prefix`. */
function arbitrary(list: string, prefix: string, utility: string): string {
  const found = list.split(/\s+/).filter((c) => c.startsWith(`${prefix}${utility}-[`));
  if (found.length !== 1) throw new Error(`${String(found.length)} ${prefix}${utility}`);
  return (found[0] ?? "").slice(prefix.length + utility.length + 2, -1).replaceAll("_", " ");
}

/**
 * The bar laid out as its grid does: the start at its parts' width (no wider than BAR_START's cap),
 * the search grown from its icon to its usual width in what is left, the outer columns then sharing
 * the rest equally, each no narrower than its parts. `name` and `items`: the parts' whole widths.
 */
function bar(s: State, name: number, items: number, end: number) {
  const vars = varsOf(BAR_ROOM, s);
  vars.set("--bar-end-w", `${String(end)}px`);
  const px = (v: string) => lengthOf(`var(${v})`, vars, s);
  const gap = px("--bar-gap");
  const avail = s.width - 8 - 2 * gap;
  const cap = lengthOf(arbitrary(BAR_START, "regular:", "max-inline"), vars, s);
  const lead = (s.dev ? PX.brandDev : PX.brand)[s.form] + PX.history + PX.rule + PX.switchChrome + PX.arrow;
  const need = lead + Math.min(name, 24 * PX.ch) + items;
  const start = Math.min(need, cap);
  const search = Math.max(px("--search-min"), Math.min(avail - start - end, px("--search-max")));
  const half = (avail - search) / 2;
  const startCol = Math.max(start, half);
  return { cap, need, start, search, centred: start <= half && end <= half, cut: need - start, endRoom: avail - search - startCol - end };
}

const branch = (name: string) => PX.slash + PX.chipChrome + Math.min(name.length, 22) * PX.mono;
const publish = PX.quickGap + PX.publish;
const counts = 2 * (PX.quickGap + PX.count);
const FORMS = ["labels", "stacked", "icons"] as const;

describe("the top bar's columns from regular width", () => {
  it("gives the start its parts' width first, the search from its icon to its usual width, the end its buttons", () => {
    expect(BAR).toContain("regular:grid-cols-[minmax(max-content,1fr)_minmax(var(--search-min),var(--search-max))_minmax(min-content,1fr)]");
    expect(BAR).toContain("@container/bar");
    expect(BAR_MIDDLE).toContain("inline-full");
    expect(BAR_ROOM).toContain("[--search-min:2.25rem]");
    expect(BAR).toContain("gap-3");
    expect(BAR).toContain("max-wide:gap-2");
    expect(BAR).toContain("regular:pe-2");
  });

  for (const form of FORMS) {
    for (const dev of [true, false]) {
      it(`keeps "QA look" and feature/one whole at 1280px beside the folder chip and Publish (${form} rail${dev ? ", dev pill" : ""})`, () => {
        const s: State = { width: 1280, form, dev, items: true, folder: true, quick: 1 };
        const b = bar(s, PX.qaLook, branch("feature/one") + PX.folder + publish, PX.endCamera);
        expect(b.cut).toBe(0);
        expect(b.search).toBeGreaterThanOrEqual(160);
      });
    }
  }

  it("keeps the search centred at 1280px while the start fits in its half", () => {
    const s: State = { width: 1280, form: "stacked", dev: false, items: true, folder: false, quick: 2 };
    const b = bar(s, PX.qaLook, branch("main") + counts, PX.end);
    expect(b.centred).toBe(true);
    expect(b.search).toBe(300);
  });

  it("lets a start wider than its half take the end's empty room, the search after it, before cutting anything", () => {
    const s: State = { width: 1280, form: "labels", dev: true, items: true, folder: true, quick: 2 };
    const b = bar(s, PX.qaLook, branch("feature/one") + PX.folder + counts, PX.endCamera);
    expect(b.centred).toBe(false);
    expect(b.cut).toBe(0);
    // The search keeps its usual width: the room left stands after it, nothing cut for it.
    expect(b.search).toBe(300);
    expect(b.endRoom).toBeGreaterThan(0);
  });

  for (const form of ["stacked", "icons"] as const) {
    it(`at 800px keeps "QA look" and feature/one whole beside the folder chip, the search narrowed (${form} rail)`, () => {
      const s: State = { width: 800, form, dev: false, items: true, folder: true, quick: 1 };
      const b = bar(s, PX.qaLook, branch("feature/one") + PX.folder + publish, PX.endCamera);
      expect(b.cut).toBe(0);
      expect(b.search).toBeGreaterThanOrEqual(36);
      expect(b.search).toBeLessThan(240);
    });
  }

  it("at 800px beside the labelled rail, narrows the search to its icon first and leaves the branch readable", () => {
    const s: State = { width: 800, form: "labels", dev: false, items: true, folder: true, quick: 1 };
    const whole = bar(s, PX.qaLook, branch("feature/one") + PX.folder + publish, PX.end);
    expect(whole.cut).toBe(0);
    const camera = bar(s, PX.qaLook, branch("feature/one") + PX.folder + publish, PX.endCamera);
    expect(camera.search).toBe(36);
    // What is cut comes off the branch (the items give way first): nine of its eleven characters, then "…".
    expect(11 - camera.cut / PX.mono).toBeGreaterThanOrEqual(9);
  });

  it("cuts a long branch at 22 characters rather than take the search's room at 1280px", () => {
    const s: State = { width: 1280, form: "labels", dev: true, items: true, folder: true, quick: 1 };
    const b = bar(s, PX.qaLook, branch("papote/add-qa-scenarios-for-file-and-git-plugin") + PX.folder + publish, PX.endCamera);
    expect(b.cut).toBe(0);
    expect(b.search).toBeGreaterThanOrEqual(160);
    expect(WORKSPACE_ITEMS).toContain("regular:[&_.ui-chip-label]:max-inline-[22ch]");
  });

  it("caps the start by the end's measured width and the search's icon, never wider than the bar", () => {
    const s: State = { width: 900, form: "labels", dev: true, items: true, folder: true, quick: 2 };
    const b = bar(s, 24 * PX.ch, branch("feature/a-rather-long-name") + PX.folder + counts, PX.endCamera);
    expect(b.start).toBe(b.cap);
    expect(b.start + b.search + PX.endCamera).toBeLessThanOrEqual(900 - 8 - 16 + 0.01);
  });

  it("floors the items on the bar's own properties, nesting no :has() in another", () => {
    const all = `${BAR_ROOM} ${WORKSPACE_ITEMS}`.split(/\s+/);
    expect(all.filter((c) => /has-\[[^\]]*:has\(/.test(c))).toEqual([]);
    expect(WORKSPACE_ITEMS).toContain("regular:has-[.ui-chip]:min-inline-[var(--items-floor)]");
    expect(WORKSPACE_ITEMS).toContain("min-inline-[calc-size(max-content,min(size,var(--items-cap)))]");
  });

  it("cuts a chip's note with an ellipsis, as its label", () => {
    expect(CHIP.split(/\s+/)).toContain("[&>*]:text-ellipsis");
  });
});
