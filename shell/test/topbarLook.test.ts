// The top bar at compact width (ui/frame/topbarLook.ts): its first row stays one row at 390px
// with a workspace item (the Git branch chip) beside the switcher, the chip cut rather than the
// gear or the bell wrapping.

import { describe, expect, it } from "vitest";
import { BAR, HEADER_ITEMS, WORKSPACE_ITEMS } from "../src/ui/frame/topbarLook";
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

  it("keeps a squeezed chip's content inside its border", () => {
    expect(classes(CHIP)).toEqual(expect.arrayContaining(["min-inline-0", "overflow-hidden", "[&>*]:min-inline-0", "[&>*]:overflow-hidden", "[&_.ui-icon]:flex-none"]));
  });
});
