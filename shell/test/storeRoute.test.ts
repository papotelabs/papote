import { describe, expect, it } from "vitest";
import { parseRoute, redirectTarget, settingsRouteHref, storeHref } from "../src/state/routes";

/** The Marketplace's route, to which a store page adds its plugin. */
const market = { name: "settings", category: "plugins", page: "marketplace" };

describe("the store page's address", () => {
  it("reads /settings/plugins/marketplace/<plugin>", () => {
    expect(parseRoute("/settings/plugins/marketplace/demo")).toEqual({ ...market, plugin: "demo" });
    expect(parseRoute("/settings/plugins/marketplace/dice-faces/")).toEqual({ ...market, plugin: "dice-faces" });
    // A refused manifest's key, escaped as storeHref writes it.
    expect(parseRoute("/settings/plugins/marketplace/folder%3Abroken")).toEqual({ ...market, plugin: "folder:broken" });
    expect(parseRoute("/settings/plugins/marketplace")).toEqual({ ...market, plugin: null });
  });

  it("has a plugin only under the Marketplace, and one segment of it", () => {
    expect(parseRoute("/settings/workspace/folder/demo").name).toBe("not-found");
    expect(parseRoute("/settings/plugins/marketplace/demo/more").name).toBe("not-found");
  });

  it("writes it with ?ws, escaping the id", () => {
    expect(storeHref("demo", "dev")).toBe("/settings/plugins/marketplace/demo?ws=dev");
    expect(storeHref("demo")).toBe("/settings/plugins/marketplace/demo");
    expect(storeHref("folder:x", "dev")).toBe("/settings/plugins/marketplace/folder%3Ax?ws=dev");
    expect(storeHref("a/../b?x#y", "a&ws=b")).toBe("/settings/plugins/marketplace/a%2F..%2Fb%3Fx%23y?ws=a%26ws%3Db");
  });

  it("reads back what it writes", () => {
    for (const id of ["demo", "folder:x", "é-plugin", "a.b_c"]) {
      const path = storeHref(id).split("?")[0] ?? "";
      expect(parseRoute(path)).toEqual({ ...market, plugin: id });
    }
  });

  it("keeps the store page when the workspace switches", () => {
    expect(settingsRouteHref({ category: "plugins", page: "marketplace", plugin: "demo" }, "workspace/folder", "work")).toBe("/settings/plugins/marketplace/demo?ws=work");
    expect(settingsRouteHref({ category: null, page: null, plugin: null }, "workspace/folder", "work")).toBe("/settings/workspace/folder?ws=work");
    expect(settingsRouteHref({ category: "plugins", page: "marketplace", plugin: null }, "workspace/folder", null)).toBe("/settings/plugins/marketplace");
  });

  it("leads the earlier address to it, the id escaped again and the query kept", () => {
    expect(parseRoute("/settings/marketplace/demo")).toEqual({ name: "redirect", to: "/settings/plugins/marketplace/demo", keep: true });
    const refused = parseRoute("/settings/marketplace/folder%3Abroken");
    expect(refused).toEqual({ name: "redirect", to: "/settings/plugins/marketplace/folder%3Abroken", keep: true });
    expect(refused.name === "redirect" ? redirectTarget(refused, "?ws=dev&q=dice", "#program-git") : null).toBe("/settings/plugins/marketplace/folder%3Abroken?ws=dev&q=dice#program-git");
    expect(parseRoute("/settings/marketplace/demo/more").name).toBe("not-found");
  });
});

describe("hostile store addresses", () => {
  it("finds no page for an id that escapes its segment, holds controls or spaces, or is too long", () => {
    for (const under of ["/settings/plugins/marketplace", "/settings/marketplace"]) {
      for (const id of ["a%2Fb", "a%5Cb", "a%00b", "a%0Ab", "a%20b", "%E2%80%AEevil", "x".repeat(129), "%E0%A4%A"]) {
        expect(parseRoute(`${under}/${id}`).name, `${under}/${id}`).toBe("not-found");
      }
    }
  });

  it("finds no page for a dot-only id, which a URL resolves as a step", () => {
    for (const path of ["/settings/plugins/marketplace/%2E%2E", "/settings/plugins/marketplace/%2E", "/settings/plugins/marketplace/...", "/settings/marketplace/%2E%2E"]) {
      expect(parseRoute(path).name, path).toBe("not-found");
    }
    expect(parseRoute("/settings/plugins/marketplace/a..b")).toEqual({ ...market, plugin: "a..b" });
  });

  it("takes prototype names as plain ids", () => {
    for (const id of ["constructor", "__proto__", "toString"]) {
      expect(parseRoute(`/settings/plugins/marketplace/${id}`)).toEqual({ ...market, plugin: id });
    }
  });
});
