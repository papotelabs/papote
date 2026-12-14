import { describe, expect, it } from "vitest";
import { parseRoute, settingsScopeHref } from "../src/state/routes";

/** Where the Settings pages' workspace picker leads from `path` when `ws` is picked. */
const pick = (path: string, ws: string, q: string | null = null) => settingsScopeHref(parseRoute(path), "workspace/folder", ws, q);

describe("the Settings workspace picker", () => {
  it("stays on the same Settings page, only ?ws changed", () => {
    expect(pick("/settings/workspace/limits", "blog")).toBe("/settings/workspace/limits?ws=blog");
    expect(pick("/settings/agents/agent-defaults", "blog")).toBe("/settings/agents/agent-defaults?ws=blog");
    expect(pick("/settings/papote/keyboard-shortcuts", "diet-plan")).toBe("/settings/papote/keyboard-shortcuts?ws=diet-plan");
    expect(pick("/settings/plugins/plugin/files", "blog")).toBe("/settings/plugins/plugin/files?ws=blog");
    expect(pick("/settings/plugins/plugin/marketplace", "blog")).toBe("/settings/plugins/plugin/marketplace?ws=blog");
    expect(pick("/settings/experimental/mcp-servers/linear", "blog")).toBe("/settings/experimental/mcp-servers/linear?ws=blog");
  });

  it("opens the default page from /settings alone", () => {
    expect(pick("/settings", "blog")).toBe("/settings/workspace/folder?ws=blog");
  });

  it("keeps the Marketplace search", () => {
    expect(pick("/settings/plugins/marketplace", "blog", "git")).toBe("/settings/plugins/marketplace?ws=blog&q=git");
  });

  it("never leads to the workspace itself", () => {
    for (const path of ["/settings/agents/agent-defaults", "/w/dev/files", "/"]) {
      expect(pick(path, "blog").startsWith("/settings/")).toBe(true);
    }
  });
});
