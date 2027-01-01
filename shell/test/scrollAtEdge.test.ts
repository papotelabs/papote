// A plugin tab's or pane's box that scrolls reaches the pane's edges (ui/plugins/viewLook.ts's
// SCROLL_AT_EDGE): each stack hands down its inline padding as `--pad-inline` (ui/lib/layout.tsx),
// and a Markdown document, a `ui-scroll` or a list runs out through it and pads its content inside
// by as much, so the scroll bar is on the pane's border and the text stays where it was.

import { describe, expect, it } from "vitest";
import { edgePad } from "../src/ui/lib/layout";
import { SCROLL_AT_EDGE, TAB_PAGE } from "../src/ui/plugins/viewLook";

const classes = (s: string) => s.split(/\s+/);

describe("a stack's --pad-inline", () => {
  it("is its own inline padding, padInline before pad", () => {
    expect(edgePad({ pad: 3 })).toBe("[--pad-inline:var(--space-3)]");
    expect(edgePad({ pad: 3, padInline: 5 })).toBe("[--pad-inline:var(--space-5)]");
    expect(edgePad({ padBlock: 2, padInline: 1 })).toBe("[--pad-inline:var(--space-1)]");
  });

  it("is its parent's, passed on, when it pads nothing inline", () => {
    expect(edgePad({})).toBe("[--pad-inline:inherit]");
    expect(edgePad({ pad: 0 })).toBe("[--pad-inline:inherit]");
    expect(edgePad({ padBlock: 4 })).toBe("[--pad-inline:inherit]");
  });

  it("is none when the stack aligns its items: they do not stretch to its padding", () => {
    expect(edgePad({ pad: 3, align: "start" })).toBeUndefined();
    expect(edgePad({ align: "center" })).toBeUndefined();
  });
});

describe("SCROLL_AT_EDGE", () => {
  const c = classes(SCROLL_AT_EDGE);

  it("runs a Markdown document and a list out through the stacks' padding", () => {
    expect(c).toEqual(expect.arrayContaining([
      "[&_.ui-markdown]:[--pad-inline:inherit]", "[&_.ui-markdown]:-mx-[var(--pad-inline)]",
      "[&_.ui-list]:[--pad-inline:inherit]", "[&_.ui-list]:-mx-[var(--pad-inline)]",
      "[&_.ui-list>.ui-virtual-list]:[--pad-inline:inherit]", "[&_.ui-list>.ui-virtual-list]:px-[var(--pad-inline)]",
    ]));
  });

  it("moves a ui-scroll only in a view that fills, where it is the box that scrolls", () => {
    const scroll = c.filter((k) => k.includes(".ui-scroll"));
    expect(scroll).toHaveLength(3);
    for (const k of scroll) expect(k.startsWith("fills:")).toBe(true);
    expect(scroll).toContain("fills:[&_.ui-scroll]:px-[var(--pad-inline)]");
  });
});

describe("TAB_PAGE", () => {
  const c = classes(TAB_PAGE);

  it("holds SCROLL_AT_EDGE", () => {
    expect(c).toEqual(expect.arrayContaining(classes(SCROLL_AT_EDGE)));
  });

  it("pads a Markdown document's text by the stacks' padding it ran through, then its own", () => {
    expect(c).toContain("[&_.ui-markdown]:px-[calc(var(--pad-inline)_+_var(--space-5))]");
    expect(c).not.toContain("[&_.ui-markdown]:px-5");
  });

  it("keeps a content view's padding, and drops it for a view that fills or opens with its header", () => {
    expect(c).toEqual(expect.arrayContaining(["p-5", "fills:p-0", "headed:p-0"]));
  });

  it("lays the view out from the page when it fills, so a page-level scroll box counts", () => {
    // `fills:` first: the page is what fills. `[&>.remote-view]:fills:` would ask the view's own box, which a page-level shape never matches.
    expect(c).toEqual(expect.arrayContaining(["fills:[&>.remote-view]:flex", "fills:[&>.remote-view]:flex-[1_1_0]", "fills:[&>.remote-view>.remote-root]:flex-col", "fills:[&>.remote-view>.remote-root]:min-block-0"]));
    expect(c.filter((k) => k.startsWith("[&>.remote-view"))).toEqual(c.filter((k) => k.startsWith("[&>.remote-view>.remote-root>.ui-s")));
  });

  it("gives the page's own scroll box the room left, uncapped, under the root or under a stack of it", () => {
    for (const box of ["[&>.remote-view>.remote-root>.ui-scroll]", "[&>.remote-view>.remote-root>.ui-stack>.ui-scroll]"]) {
      expect(c).toEqual(expect.arrayContaining([`${box}:flex-[1_1_auto]`, `${box}:[--scroll-max:none]`]));
    }
    // The stack that holds it takes the page's height and may shrink: the header and the footer keep theirs.
    const stack = "[&>.remote-view>.remote-root>.ui-stack:has(>.ui-scroll)]";
    expect(c).toEqual(expect.arrayContaining([`${stack}:min-block-0`, `${stack}:flex-[1_1_auto]`]));
    // No deeper scroll box is uncapped for being in the page.
    expect(c).not.toContain("[&_.ui-scroll]:[--scroll-max:none]");
  });

  it("is the box that scrolls, so the header it opens with has it to stick to", () => {
    expect(c).toEqual(expect.arrayContaining(["overflow-auto", "page-head:sticky", "page-head:inset-bs-0"]));
  });

  it("shrinks the stacks of a view that fills, but one that holds a grid of fixed rows", () => {
    expect(c).toEqual(expect.arrayContaining(["[&_.ui-stack]:fills:min-block-0", "[&_.ui-stack:has(.ui-grid-fixed)]:fills:min-block-[auto]"]));
  });

  it("keeps a diff that fills 12rem high, and the stacks around it theirs, so a short page scrolls", () => {
    // `fills:` first for the diff: the page fills, not the diff's own box (which holds no diff).
    expect(c).toEqual(expect.arrayContaining(["fills:[&_.ui-diff]:min-block-[12rem]", "[&_.ui-stack:has(.ui-diff)]:fills:min-block-[auto]"]));
  });
});
