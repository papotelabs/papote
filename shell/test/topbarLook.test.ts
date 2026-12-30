// The top bar at compact width (ui/frame/topbarLook.ts): its first row stays one row at 390px
// with a workspace item (the Git branch chip) beside the switcher, the chip cut rather than the
// gear or the bell wrapping.

import { describe, expect, it } from "vitest";
import { BELL_BUTTON } from "../src/ui/frame/bellLook";
import { BAR, HEADER_ITEMS, TB_ICON, WORKSPACE_ITEMS } from "../src/ui/frame/topbarLook";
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

  it("lets each item down to its view's root shrink", () => {
    expect(classes(WORKSPACE_ITEMS)).toEqual(expect.arrayContaining([
      "max-regular:[&_[data-status]]:min-inline-0",
      "max-regular:[&_[data-status]]:shrink",
      "max-regular:[&_.remote-view]:min-inline-0",
      "max-regular:[&_.remote-root]:min-inline-0",
    ]));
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
    for (const prefix of ["", "max-wide:", "max-regular:"]) expect(gapAt(HEADER_ITEMS, prefix), prefix).toBe(gapAt(BAR, prefix));
  });

  it("draws a lent icon button in the bar's own box and icon size, as the bell's", () => {
    const box = classes(TB_ICON).map((c) => c.replace(/^regular:/, ""));
    const sized = classes(HEADER_ITEMS).filter((c) => c.startsWith("regular:[&_.ui-icon-button")).map((c) => c.replace(/^.*\]:/, ""));
    expect(sized.sort()).toEqual(box.sort());
    const iconOf = (list: string) => classes(list).filter((c) => c.includes(".ui-icon]:")).map((c) => c.replace(/^.*\]:/, "")).sort();
    expect(iconOf(HEADER_ITEMS)).toEqual(iconOf(BELL_BUTTON));
  });

  it("keeps a squeezed chip's content inside its border", () => {
    expect(classes(CHIP)).toEqual(expect.arrayContaining(["min-inline-0", "overflow-hidden", "[&>*]:min-inline-0", "[&>*]:overflow-hidden", "[&_.ui-icon]:flex-none"]));
  });
});
