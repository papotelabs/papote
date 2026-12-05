// What a plugin's view is called for a screen reader (plugins/viewLabel.ts), and the badge drawn
// as an element the accessibility tree keeps (ui/lib/layout.tsx).

import { describe, expect, it } from "vitest";
import { hostedViewLabel, lentLabel } from "../src/plugins/viewLabel";
import layoutSource from "../src/ui/lib/layout.tsx?raw";

const demo = { id: "demo", name: "Demo" };
const dashboard = { id: "dashboard", name: "Dashboard" };

describe("a view's region name", () => {
  it("says who lends it only when that is another plugin than the one it is drawn in", () => {
    expect(lentLabel("Dice rolls", demo, "dashboard")).toBe("Dice rolls, lent by Demo");
    expect(lentLabel("Notes", dashboard, "dashboard")).toBe("Notes");
    expect(lentLabel("Dashboard", dashboard, "dashboard")).toBe("Dashboard");
  });

  it("gives a hosted view no name when a labelled panel of its host frames it", () => {
    expect(hostedViewLabel("Dice rolls", demo, "dashboard", { framed: true })).toBeUndefined();
    expect(hostedViewLabel("Dice rolls", demo, "dashboard", { framed: false })).toBe("Dice rolls, lent by Demo");
    expect(hostedViewLabel("Notes", dashboard, "dashboard", { framed: false })).toBe("Notes");
  });

  it("keeps a plugin name with braces as written", () => {
    expect(lentLabel("Runs", { id: "x", name: "{title}" }, "dashboard")).toBe("Runs, lent by {title}");
  });
});

describe("a badge", () => {
  it("is a strong element, so its word stays in the accessibility tree; its icon is hidden", () => {
    const badge = /export function Badge[\s\S]*?\n}\n/.exec(layoutSource.replace(/\r\n/g, "\n"))?.[0] ?? "";
    expect(badge).toMatch(/<strong class=/);
    expect(badge).not.toMatch(/<span/);
  });
});
