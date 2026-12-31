// The top bar at compact width (ui/frame/topbarLook.ts): its first row stays one row at 390px
// with a workspace item (the Git branch chip) beside the switcher, the chip cut rather than the
// gear or the bell wrapping.

import { describe, expect, it } from "vitest";
import { AGENTS_DOT, AGENTS_NEED } from "../src/ui/frame/agentsLook";
import { BELL_BADGE, BELL_BUTTON } from "../src/ui/frame/bellLook";
import { BAR, BAR_END, HEADER_ITEMS, SWITCHER_BOX, TB_ICON, WORKSPACE_ITEMS } from "../src/ui/frame/topbarLook";
import { CHIP } from "../src/ui/lib/chipLook";

const classes = (s: string) => s.split(/\s+/);

describe("the top bar at compact width", () => {
  it("spaces its items 4px apart and keeps the row gap for the tabs' row", () => {
    const c = classes(BAR);
    expect(c).toContain("max-regular:gap-x-1");
    expect(c).not.toContain("max-regular:gap-1");
    expect(c).toContain("max-regular:flex-wrap");
  });

  it("gives the workspace items a zero basis, so the row never wraps for them, grown into what is left", () => {
    const c = classes(WORKSPACE_ITEMS);
    expect(c).toContain("max-regular:flex-[1_1_0%]");
    expect(c).not.toContain("max-regular:flex-initial");
  });

  it("lets each item down to its view's root shrink, at every width", () => {
    expect(classes(WORKSPACE_ITEMS)).toEqual(expect.arrayContaining([
      "[&_[data-status]]:min-inline-0",
      "[&_[data-status]]:shrink",
      "[&_.remote-view]:min-inline-0",
      "[&_.remote-root]:min-inline-0",
      "[&_.remote-root]:overflow-clip",
    ]));
  });

  it("from regular width, cuts the checkout before the branch and keeps Pull and Push whole", () => {
    const c = classes(WORKSPACE_ITEMS);
    expect(c).toEqual(expect.arrayContaining([
      "regular:[&_.remote-root_*]:min-inline-0",
      "regular:[&_.remote-root_.ui-row:not(:has(.ui-chip))]:flex-none",
      "regular:[&_.ui-chip[data-join=end]]:shrink-[100000]",
      // From 110rem only a branch joined to a checkout keeps its width; one alone still gives way.
      "min-[110rem]:[&_.ui-chip[data-join=start]]:shrink-0",
    ]));
    expect(c).not.toContain("min-[110rem]:[&_.ui-chip:not([data-join=end])]:shrink-0");
    // Each chip keeps room for its icon and caret (the checkout's slash too).
    expect(c).toContain("regular:[&_.ui-chip]:min-inline-[3rem]!");
    expect(c).toContain("regular:[&_.ui-chip[data-join=end]]:min-inline-[4rem]!");
  });

  it("where the start column is short, draws the checkout as its icon, its name kept for assistive software", () => {
    const c = classes(WORKSPACE_ITEMS);
    // Each condition of the mockup's narrow header: the labelled rail under 96rem, the stacked one, the icons alone under 84rem.
    for (const when of ["regular:max-[96rem]:group-data-[form=labels]/bar:", "regular:group-data-[form=stacked]/bar:", "regular:max-[84rem]:group-data-[form=icons]/bar:"]) {
      expect(c, when).toEqual(expect.arrayContaining([
        `${when}[&_.ui-chip[data-join=end]_.ui-chip-label]:sr-only`,
        `${when}[&_.ui-chip[data-join=end]]:min-inline-0!`,
        `${when}[&_.ui-chip[data-join=end]]:shrink-0`,
      ]));
    }
    // Never at compact width, where the plugin draws its own chips.
    expect(c.filter((x) => x.includes("sr-only")).every((x) => x.startsWith("regular:"))).toBe(true);
    // The slashes are not read in a name.
    expect(c.filter((x) => x.includes("content-['/'")).every((x) => x.endsWith("content-['/'_/_'']"))).toBe(true);
  });

  it("draws no box for the header items while there is none, so no gap", () => {
    expect(classes(HEADER_ITEMS)).toContain("empty:hidden");
  });

  it("spaces the header items as the bar spaces its own icons, at every width", () => {
    // The step of a horizontal gap (`gap-N` or `gap-x-N`) a list sets at a width's prefix.
    const gapAt = (list: string, prefix: string) => {
      const found = classes(list).filter((c) => new RegExp(`^${prefix}gap-(x-)?\\d$`).test(c));
      return found.at(-1)?.replace(/^.*gap-(x-)?/, "");
    };
    // From regular width they sit in the bar's end, which has no gap (the buttons' own 36px make the pitch).
    expect(gapAt(HEADER_ITEMS, "regular:")).toBe("0");
    expect(gapAt(BAR_END, "regular:")).toBe("0");
    // Below it, the bar's own 4px between its items.
    expect(gapAt(HEADER_ITEMS, "")).toBe(gapAt(BAR, "max-regular:"));
  });

  it("draws a lent icon button in the bar's own box and icon size, as the bell's", () => {
    const box = classes(TB_ICON).map((c) => c.replace(/^regular:/, ""));
    const sized = classes(HEADER_ITEMS).filter((c) => c.startsWith("regular:[&_.ui-icon-button")).map((c) => c.replace(/^.*\]:/, ""));
    expect(sized.sort()).toEqual(box.sort());
    const iconOf = (list: string) => classes(list).filter((c) => c.includes(".ui-icon]:")).map((c) => c.replace(/^.*\]:/, "")).sort();
    expect(iconOf(HEADER_ITEMS)).toEqual(iconOf(BELL_BUTTON));
  });

  it("marks an open robot or bell by its icon's colour alone, a box on hover only", () => {
    expect(classes(BELL_BUTTON).filter((c) => c.startsWith("aria-expanded:"))).toEqual(["aria-expanded:text-[var(--core)]"]);
  });

  it("draws the bell's count and the robot's dots above the next button's hover box", () => {
    for (const list of [BELL_BADGE.run, BELL_BADGE.need, AGENTS_NEED, AGENTS_DOT]) expect(classes(list)).toContain("z-1");
  });

  it("keeps a squeezed chip's content inside its border", () => {
    expect(classes(CHIP)).toEqual(expect.arrayContaining(["min-inline-0", "overflow-hidden", "[&>*]:min-inline-0", "[&>*]:overflow-hidden", "[&_.ui-icon]:flex-none"]));
  });
});

// The breadcrumb from regular width: at 1024px the switcher shrank to 0 while its avatar and 4ch
// name kept their width, drawn under the branch chip; at 1440px a fixed 10.5rem floor left empty
// room after "/ master" and cut the workspace's name. jsdom lays nothing out: the classes' contract
// is checked here, the boxes were looked at in a browser.
describe("the top bar's breadcrumb from regular width", () => {
  const floorsOf = (list: string) => classes(list).filter((x) => x.includes("has-[") && /min-inline-\[|--(checkout|quick)-floor/.test(x));

  it("gives the items a floor of what they hold, never a fixed width wider than \"/ master\"", () => {
    const c = classes(WORKSPACE_ITEMS);
    expect(c.some((x) => x.includes("min-inline-[10.5rem]"))).toBe(false);
    expect(floorsOf(WORKSPACE_ITEMS)).toEqual([
      // The slash and the branch chip at its narrowest, plus each part there is.
      "regular:has-[.ui-chip]:min-inline-[calc(4rem+var(--checkout-floor,0rem)+var(--quick-floor,0rem))]",
      // From wide width, what they hold up to 7rem for the branch, where the engine can say it.
      "wide:has-[.ui-chip]:supports-[min-inline-size:calc-size(max-content,size)]:min-inline-[calc-size(max-content,min(size,calc(7rem+var(--checkout-floor,0rem)+var(--quick-floor,0rem))))]",
      "regular:has-[.ui-chip[data-join=end]]:[--checkout-floor:3.25rem]",
      "regular:has-[.ui-row:not(:has(.ui-chip))_.ui-button]:[--quick-floor:2.25rem]",
    ]);
  });

  it("makes the items give way before the switcher, whose name stays whole while they can", () => {
    expect(classes(WORKSPACE_ITEMS)).toContain("regular:flex-[0_100000_auto]");
    expect(classes(WORKSPACE_ITEMS)).not.toContain("regular:flex-[0_4_auto]");
    expect(classes(SWITCHER_BOX)).toContain("flex-[0_1_auto]");
  });

  it("never lets the switcher shrink below its buttons, so they are not drawn over the branch chip", () => {
    const c = classes(SWITCHER_BOX);
    // Below its whole name at every width (a long name is cut, #364)...
    expect(c).toContain("min-inline-0");
    expect(c).not.toContain("flex-none");
    // ...but from regular width not below its buttons' narrowest (Topbar.tsx's SWITCH_BUTTON).
    expect(c).toContain("regular:min-inline-auto");
  });
});
