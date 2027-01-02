// @vitest-environment jsdom
// What a power plugin claims of Papote's interface, in words (state/uiClaimLines.ts): the add
// card's and store page's lines from `UiClaims`, read defensively, and an update's new claims
// (`PowerChanges.uiAdded`) in its review.

import type { InstallPlan } from "@bindings/InstallPlan";
import { describe, expect, it } from "vitest";
import { uiAddedText, uiClaimLines, uiClaimsOf } from "../src/state/uiClaimLines";
import { powerLines } from "../src/ui/settings/InstallSections";

describe("uiClaimLines", () => {
  it("says each kind of claim in words, views by their labels and places by their names", () => {
    const lines = uiClaimLines(uiClaimsOf({
      pageViews: ["shell.tab:board"],
      replaces: ["shell.statusBar (wrap)", "ui-chart (replace)"],
      injects: ["header.end", "overlay"],
      styles: ["ui/theme.css"],
      hooks: ["navigation: write", "tabs: read"],
      frames: ["https://grafana.example.com"],
    }));
    expect(lines.map((l) => l.key)).toEqual(["pages", "replaces", "injects", "styles", "hooks", "frames"]);
    const text = lines.map((l) => l.text).join("\n");
    expect(text).toContain("shell.tab:board");
    expect(text).toContain("the status bar (wraps it)");
    expect(text).toContain("the ui-chart component (replaces it)");
    expect(text).toContain("the end of the top bar");
    expect(text).toContain("a layer over the whole window");
    expect(text).toContain("ui/theme.css");
    expect(text).toContain("the address (reads and changes)");
    expect(text).toContain("the workspace's tabs (reads)");
    expect(text).toContain("https://grafana.example.com");
  });

  it("has no line for no claim, an empty one, or one written before claims", () => {
    expect(uiClaimLines(uiClaimsOf(undefined))).toEqual([]);
    expect(uiClaimLines(uiClaimsOf({ pageViews: [], replaces: [], injects: [], styles: [], hooks: [], frames: [] }))).toEqual([]);
    expect(uiClaimLines(uiClaimsOf({ replaces: "shell.home", styles: [3, null] }))).toEqual([]);
  });
});

describe("an update's new claims", () => {
  it("are said in words", () => {
    expect(uiAddedText(["replace:shell.statusBar", "inject:header.end:clock", "hook:theme:write", "style:a.css", "frame:https://x.example", "page:shell.tab:board"])).toBe(
      "draws the status bar instead of Papote, places the view clock in the end of the top bar, drives the theme, adds the style sheet a.css, embeds pages from https://x.example, runs the view shell.tab:board in Papote's window",
    );
    expect(uiAddedText(undefined)).toBe("");
  });

  it("are listed in the update review with the other powers", () => {
    const powers = { agentsAdded: [], noteChanged: false, confirmRemoved: [], slotsAdded: [], sensitiveDropped: [], actingViewsAdded: [], linksAdded: [], fenceLangsAdded: [], globalKeysAdded: [], uiAdded: ["replace:shell.home"] };
    const lines = powerLines({ powers } as unknown as InstallPlan);
    expect(lines).toEqual([{ key: "ui", text: "Changes more of Papote's own interface: draws Home instead of Papote." }]);
  });
});
