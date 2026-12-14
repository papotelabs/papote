import { describe, expect, it } from "vitest";
import { marketplaceHref, parseRoute, parseShowAdded, settingsRouteHref, settingsScopeHref, storeHref } from "../src/state/routes";

describe("the workspace's Plugins page", () => {
  it("leads /w/<ws>/plugins and /w/<ws>/plugins/catalogue to the Marketplace, this workspace's plugins only", () => {
    const to = "/settings/plugins/marketplace?ws=dev&show=added";
    expect(parseRoute("/w/dev/plugins")).toEqual({ name: "redirect", to });
    expect(parseRoute("/w/dev/plugins/")).toEqual({ name: "redirect", to });
    expect(parseRoute("/w/dev/plugins/catalogue")).toEqual({ name: "redirect", to });
  });

  it("knows no other page under plugins, and leaves other tabs to the workspace", () => {
    expect(parseRoute("/w/dev/plugins/other")).toEqual({ name: "workspace", slug: "dev", tab: "plugins", path: ["other"] });
    expect(parseRoute("/w/dev/plugins/catalogue/x").name).toBe("workspace");
    expect(parseRoute("/w/dev/files/plugins")).toEqual({ name: "workspace", slug: "dev", tab: "files", path: ["plugins"] });
    expect(parseRoute("/w/Dev/plugins").name).toBe("not-found");
  });

  it("writes the filter after ws and q, only when on", () => {
    expect(marketplaceHref("dev")).toBe("/settings/plugins/marketplace?ws=dev");
    expect(marketplaceHref("dev", "dice game", true)).toBe("/settings/plugins/marketplace?ws=dev&q=dice%20game&show=added");
    expect(marketplaceHref("dev", "  ", true)).toBe("/settings/plugins/marketplace?ws=dev&show=added");
    expect(storeHref("demo", "dev", null, true)).toBe("/settings/plugins/marketplace/demo?ws=dev&show=added");
  });

  it("reads only show=added as the filter; the first show wins", () => {
    expect(parseShowAdded("?ws=dev&show=added")).toBe(true);
    expect(parseShowAdded("?show=added&show=all")).toBe(true);
    expect(parseShowAdded("?show=all&show=added")).toBe(false);
    expect(parseShowAdded("?show=ADDED")).toBe(false);
    expect(parseShowAdded("?show")).toBe(false);
    expect(parseShowAdded("")).toBe(false);
  });

  it("keeps the filter when the workspace switches, on the Marketplace and its store pages only", () => {
    expect(settingsRouteHref({ category: "plugins", page: "marketplace", plugin: null }, "workspace/folder", "work", null, true)).toBe(
      "/settings/plugins/marketplace?ws=work&show=added",
    );
    expect(settingsScopeHref({ name: "settings", category: "plugins", page: "marketplace", plugin: "demo" }, "workspace/folder", "work", "x", true)).toBe(
      "/settings/plugins/marketplace/demo?ws=work&q=x&show=added",
    );
    expect(settingsRouteHref({ category: "agents", page: "agent-defaults", plugin: null }, "workspace/folder", "work", null, true)).toBe("/settings/agents/agent-defaults?ws=work");
  });
});
