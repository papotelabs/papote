// An option's label beside the Recommended badge (state/questionForm.ts shownLabel): the badge says
// "recommended", so the label does not say it twice.

import { describe, expect, it } from "vitest";
import { shownLabel } from "../src/state/questionForm";

describe("an option's shown label", () => {
  it("drops a trailing \"(recommended)\" in any case or bracket, beside the badge", () => {
    expect(shownLabel("Grid (recommended)", true)).toBe("Grid");
    expect(shownLabel("Unit (Recommended)  ", true)).toBe("Unit");
    expect(shownLabel("Fast [RECOMMENDED]", true)).toBe("Fast");
    expect(shownLabel("Keep ( recommended )", true)).toBe("Keep");
  });

  it("keeps the label as written without the badge, or when it says something else, or nothing else", () => {
    expect(shownLabel("Grid (recommended)", false)).toBe("Grid (recommended)");
    expect(shownLabel("Grid (fast)", true)).toBe("Grid (fast)");
    expect(shownLabel("Recommended plan", true)).toBe("Recommended plan");
    expect(shownLabel("(recommended)", true)).toBe("(recommended)");
    expect(shownLabel("Grid", true)).toBe("Grid");
    expect(shownLabel("Grid)", true)).toBe("Grid)");
  });
});
