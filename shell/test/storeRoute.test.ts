import { describe, expect, it } from "vitest";
import { parseRoute, settingsRouteHref, storeHref } from "../src/state/routes";

describe("the store page's address", () => {
  it("reads /settings/marketplace/<plugin>", () => {
    expect(parseRoute("/settings/marketplace/demo")).toEqual({ name: "settings", category: "marketplace", plugin: "demo" });
    expect(parseRoute("/settings/marketplace/dice-faces/")).toEqual({ name: "settings", category: "marketplace", plugin: "dice-faces" });
    // A refused manifest's key, escaped as storeHref writes it.
    expect(parseRoute("/settings/marketplace/folder%3Abroken")).toEqual({ name: "settings", category: "marketplace", plugin: "folder:broken" });
    expect(parseRoute("/settings/marketplace")).toEqual({ name: "settings", category: "marketplace", plugin: null });
  });

  it("has a plugin only under marketplace, and one segment of it", () => {
    expect(parseRoute("/settings/this-workspace/demo").name).toBe("not-found");
    expect(parseRoute("/settings/marketplace/demo/more").name).toBe("not-found");
  });

  it("writes it with ?ws, escaping the id", () => {
    expect(storeHref("demo", "dev")).toBe("/settings/marketplace/demo?ws=dev");
    expect(storeHref("demo")).toBe("/settings/marketplace/demo");
    expect(storeHref("folder:x", "dev")).toBe("/settings/marketplace/folder%3Ax?ws=dev");
    expect(storeHref("a/../b?x#y", "a&ws=b")).toBe("/settings/marketplace/a%2F..%2Fb%3Fx%23y?ws=a%26ws%3Db");
  });

  it("reads back what it writes", () => {
    for (const id of ["demo", "folder:x", "é-plugin", "a.b_c"]) {
      const path = storeHref(id).split("?")[0] ?? "";
      expect(parseRoute(path)).toEqual({ name: "settings", category: "marketplace", plugin: id });
    }
  });

  it("keeps the store page when the workspace switches", () => {
    expect(settingsRouteHref({ category: "marketplace", plugin: "demo" }, "this-workspace", "work")).toBe("/settings/marketplace/demo?ws=work");
    expect(settingsRouteHref({ category: null, plugin: null }, "this-workspace", "work")).toBe("/settings/this-workspace?ws=work");
    expect(settingsRouteHref({ category: "marketplace", plugin: null }, "this-workspace", null)).toBe("/settings/marketplace");
  });
});

describe("hostile store addresses", () => {
  it("finds no page for an id that escapes its segment, holds controls or spaces, or is too long", () => {
    for (const path of [
      "/settings/marketplace/a%2Fb",
      "/settings/marketplace/a%5Cb",
      "/settings/marketplace/a%00b",
      "/settings/marketplace/a%0Ab",
      "/settings/marketplace/a%20b",
      "/settings/marketplace/%E2%80%AEevil",
      `/settings/marketplace/${"x".repeat(129)}`,
      "/settings/marketplace/%E0%A4%A",
    ]) {
      expect(parseRoute(path).name, path).toBe("not-found");
    }
  });

  it("finds no page for a dot-only id, which a URL resolves as a step", () => {
    for (const path of ["/settings/marketplace/%2E%2E", "/settings/marketplace/%2E", "/settings/marketplace/..."]) {
      expect(parseRoute(path).name, path).toBe("not-found");
    }
    expect(parseRoute("/settings/marketplace/a..b")).toEqual({ name: "settings", category: "marketplace", plugin: "a..b" });
  });

  it("takes prototype names as plain ids", () => {
    for (const id of ["constructor", "__proto__", "toString"]) {
      expect(parseRoute(`/settings/marketplace/${id}`)).toEqual({ name: "settings", category: "marketplace", plugin: id });
    }
  });
});
