import { describe, expect, it } from "vitest";
import { parseRoute, settingsScopeHref } from "../src/state/routes";

/** Where the Settings pages' workspace picker leads from `path` when `ws` is picked. */
const pick = (path: string, ws: string, q: string | null = null) => settingsScopeHref(parseRoute(path), "this-workspace", ws, q);

describe("the Settings workspace picker", () => {
  it("stays on the same Settings page, only ?ws changed", () => {
    expect(pick("/settings/this-workspace", "blog")).toBe("/settings/this-workspace?ws=blog");
    expect(pick("/settings/agents", "blog")).toBe("/settings/agents?ws=blog");
    expect(pick("/settings/keyboard-shortcuts", "diet-plan")).toBe("/settings/keyboard-shortcuts?ws=diet-plan");
    expect(pick("/settings/plugins/files", "blog")).toBe("/settings/plugins/files?ws=blog");
  });

  it("opens the default category from /settings alone", () => {
    expect(pick("/settings", "blog")).toBe("/settings/this-workspace?ws=blog");
  });

  it("keeps the Marketplace search", () => {
    expect(pick("/settings/marketplace", "blog", "git")).toBe("/settings/marketplace?ws=blog&q=git");
  });

  it("never leads to the workspace itself", () => {
    for (const path of ["/settings/agents", "/w/dev/files", "/"]) {
      expect(pick(path, "blog").startsWith("/settings/")).toBe(true);
    }
  });
});
