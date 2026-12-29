import { describe, expect, it } from "vitest";
import type { MockupSummary } from "../shared/types.ts";
import { asCardData, asListing } from "../shared/types.ts";
import { allFolders, crumbs, findFolder, folderPath } from "@papote/plugin/view";
import { findMockup, matches, mockupHref, mockupPath, mockupTree, normalDir, routeOf, shortName, takenIn } from "../views/model.ts";

const m = (id: string, kind: MockupSummary["kind"] = "ui"): MockupSummary => {
  const at = id.lastIndexOf("/");
  return { id, name: id.slice(at + 1), dir: at === -1 ? "" : id.slice(0, at), kind, path: `.papote/mockups/${id}.ui.json`, bytes: 1 };
};

describe("a name in a folder", () => {
  it("files the folder as the backend does, finds a name taken there ignoring case, but the one renamed", () => {
    expect(normalDir(" a \\ b// ")).toBe("a/b");
    const all = [m("Home"), m("auth/Sign in")];
    expect(takenIn(all, "auth/", " sign IN ")?.id).toBe("auth/Sign in");
    expect(takenIn(all, "", "Sign in")).toBeUndefined();
    expect(takenIn(all, "", "home", "Home")).toBeUndefined();
    expect(shortName("x".repeat(41))).toBe(`${"x".repeat(40)}…`);
    expect(shortName("Home")).toBe("Home");
  });
});

describe("the tab's addresses", () => {
  it("tells a folder from a mockup", () => {
    expect(routeOf([])).toEqual({ kind: "listing", folder: "" });
    expect(routeOf(["~folder", "auth", "forms"])).toEqual({ kind: "listing", folder: "auth/forms" });
    expect(routeOf(["auth", "Sign in"])).toEqual({ kind: "mockup", id: "auth/Sign in" });
    expect(routeOf(folderPath("a/b"))).toEqual({ kind: "listing", folder: "a/b" });
    expect(routeOf(mockupPath("a/b/C"))).toEqual({ kind: "mockup", id: "a/b/C" });
    expect(mockupHref("auth/Sign in")).toBe("papote:mockups/auth/Sign%20in");
  });
});

describe("the folder tree", () => {
  const all = [m("auth/Sign in"), m("Home"), m("auth/forms/Reset"), m("auth/Account")];

  it("files mockups in folders, by name", () => {
    const tree = mockupTree(all);
    expect(tree.items.map((x) => x.id)).toEqual(["Home"]);
    expect(findFolder(tree, "auth")?.items.map((x) => x.name)).toEqual(["Account", "Sign in"]);
    expect(findFolder(tree, "auth/forms")?.items.map((x) => x.name)).toEqual(["Reset"]);
    expect(findFolder(tree, "nope")).toBeUndefined();
    expect(allFolders(tree)).toEqual(["auth", "auth/forms"]);
    expect(crumbs("a/b")).toEqual([{ name: "a", path: "a" }, { name: "b", path: "a/b" }]);
  });

  it("finds a mockup ignoring case, and filters by words", () => {
    expect(findMockup(all, "AUTH/sign in")?.id).toBe("auth/Sign in");
    expect(all.filter((x) => matches(x, "auth res")).map((x) => x.id)).toEqual(["auth/forms/Reset"]);
  });
});

describe("answers are checked", () => {
  it("keeps the mockups it can read", () => {
    expect(asListing({ state: "no-folder" })).toEqual({ state: "no-folder" });
    const listing = asListing({ state: "ok", folder: ".papote/mockups", mockups: [m("a"), { id: 1 }, { ...m("b"), kind: "svg" }] });
    expect(listing?.state === "ok" && listing.mockups.map((x) => x.id)).toEqual(["a"]);
    expect(asListing({ state: "ok" })).toBeNull();
    expect(asCardData({ id: "a", name: "a", kind: "html", path: "p", source: "<p>" })?.kind).toBe("html");
    expect(asCardData({ id: "a", name: "a", kind: "html", path: "p" })).toBeNull();
  });
});
