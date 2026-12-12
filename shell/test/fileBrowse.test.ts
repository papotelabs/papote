import type { FsEntry } from "@bindings/FsEntry";
import { describe, expect, it } from "vitest";
import { extensionsOf, pathModeOf, pathPropOf } from "../src/plugins/components";
import {
  baseName,
  choosable,
  collapseCrumbs,
  crumbsOf,
  dirName,
  enterable,
  joinPath,
  nameCompare,
  pickOf,
  relativeTo,
  resolveIn,
  sortEntries,
  splitPath,
} from "../src/ui/lib/fileBrowse";

const folder = (name: string, extra: Partial<FsEntry> = {}): FsEntry => ({ name, kind: "folder", ...extra });
const file = (name: string, extra: Partial<FsEntry> = {}): FsEntry => ({ name, kind: "file", ...extra });
const LABELS = { computer: "This computer", granted: "Granted folders" };

describe("paths in the server's form", () => {
  it("splits a drive, a share, a Unix path", () => {
    expect(splitPath("C:\\Users\\ben")).toEqual({ root: "C:\\", parts: ["Users", "ben"] });
    expect(splitPath("C:\\")).toEqual({ root: "C:\\", parts: [] });
    expect(splitPath("\\\\box\\share\\x")).toEqual({ root: "\\\\box\\share", parts: ["x"] });
    expect(splitPath("/home/ben/")).toEqual({ root: "/", parts: ["home", "ben"] });
  });

  it("joins and climbs with the path's own separator", () => {
    expect(joinPath("C:\\Users", "ben")).toBe("C:\\Users\\ben");
    expect(joinPath("C:\\", "Users")).toBe("C:\\Users");
    expect(joinPath("/", "home")).toBe("/home");
    expect(joinPath("/home", "ben")).toBe("/home/ben");
    // At the top an entry's name is its whole path.
    expect(joinPath("", "D:\\")).toBe("D:\\");
    expect(dirName("C:\\Users\\ben")).toBe("C:\\Users");
    expect(dirName("C:\\Users")).toBe("C:\\");
    expect(dirName("C:\\")).toBeNull();
    expect(dirName("/home")).toBe("/");
    expect(baseName("C:\\Users\\ben\\Cargo.toml")).toBe("Cargo.toml");
  });

  it("makes a path relative to a folder, folder by folder, ignoring case on Windows", () => {
    expect(relativeTo("C:\\work\\papote", "C:\\work\\papote\\target")).toBe("target");
    expect(relativeTo("C:\\work\\papote", "c:\\Work\\Papote\\crates\\core")).toBe("crates/core");
    expect(relativeTo("C:\\work\\papote", "C:\\work\\papote")).toBe("");
    // A sibling whose name starts the same is outside.
    expect(relativeTo("C:\\work\\papote", "C:\\work\\papote-old\\x")).toBeNull();
    expect(relativeTo("C:\\work\\papote", "D:\\work\\papote\\x")).toBeNull();
    expect(relativeTo("/srv/app", "/srv/App/x")).toBeNull();
    expect(relativeTo("/srv/app", "/srv/app/src/main.rs")).toBe("src/main.rs");
  });

  it("resolves `.` and `..` before it compares, so a path that climbs out is outside", () => {
    expect(relativeTo("C:\\ws", "C:\\ws\\..\\x")).toBeNull();
    expect(relativeTo("C:\\ws", "C:\\ws\\..\\..\\..")).toBeNull();
    expect(relativeTo("/srv/app", "/srv/app/../other/x")).toBeNull();
    expect(relativeTo("C:\\ws", "C:\\ws\\sub\\..\\.\\x")).toBe("x");
    expect(relativeTo("C:\\ws\\sub\\..", "C:\\ws\\x")).toBe("x");
  });

  it("resolves a setting's relative path in the workspace folder", () => {
    expect(resolveIn("C:\\work\\papote", "target/debug")).toBe("C:\\work\\papote\\target\\debug");
    expect(resolveIn("/srv/app", ".cache/")).toBe("/srv/app/.cache");
    expect(resolveIn("/srv/app", "/etc/passwd")).toBe("/etc/passwd");
  });
});

describe("the listing", () => {
  it("shows folders first, then names in the locale's order, numbers by value", () => {
    const sorted = sortEntries([file("b10.txt"), folder("zeta"), file("B2.txt"), folder("Alpha"), file("a.txt")], nameCompare());
    expect(sorted.map((e) => e.name)).toEqual(["Alpha", "zeta", "a.txt", "B2.txt", "b10.txt"]);
  });

  it("enters folders only, and never a garbled name or a plugin's link", () => {
    expect(enterable(folder("src"))).toBe(true);
    expect(enterable(file("a"))).toBe(false);
    expect(enterable(folder("bad\uFFFDname"))).toBe(false);
    expect(enterable({ name: "out", kind: "other", link: true })).toBe(false);
  });

  it("chooses by mode and extension", () => {
    expect(choosable(file("a.json"), "file", ["json"])).toBe(true);
    expect(choosable(file("a.JSON"), "file", ["json"])).toBe(true);
    expect(choosable(file("a.toml"), "file", ["json"])).toBe(false);
    expect(choosable(folder("src"), "file", [])).toBe(false);
    expect(choosable(file("a"), "folder", [])).toBe(false);
    expect(choosable(file("a"), "any", [])).toBe(true);
    expect(choosable({ name: "x", kind: "other" }, "any", [])).toBe(false);
  });
});

describe("Choose", () => {
  const rules = { extensions: [] as string[], writable: false };
  it("takes the highlighted folder, else the folder shown, in folder mode", () => {
    const at = { folder: "C:\\work", access: "write" as const, highlighted: folder("papote") };
    expect(pickOf(at, { ...rules, mode: "folder" })).toEqual({ ok: true, path: "C:\\work\\papote", kind: "folder" });
    expect(pickOf({ ...at, highlighted: null }, { ...rules, mode: "folder" })).toEqual({ ok: true, path: "C:\\work", kind: "folder" });
    // Nothing is shown at the top: nothing to choose there without a highlight.
    expect(pickOf({ ...at, folder: "", highlighted: null }, { ...rules, mode: "folder" })).toEqual({ ok: false, why: "none" });
  });

  it("waits for a highlighted file in file mode, an entry in any mode", () => {
    const at = { folder: "/srv", access: "write" as const, highlighted: null };
    expect(pickOf(at, { ...rules, mode: "file" })).toEqual({ ok: false, why: "need-file" });
    expect(pickOf({ ...at, highlighted: folder("x") }, { ...rules, mode: "file" })).toEqual({ ok: false, why: "need-file" });
    expect(pickOf(at, { ...rules, mode: "any" })).toEqual({ ok: false, why: "need-entry" });
    expect(pickOf({ ...at, highlighted: folder("target") }, { ...rules, mode: "any" })).toEqual({ ok: true, path: "/srv/target", kind: "folder" });
  });

  it("refuses a read-only place for a writable pick, and what the caller refuses", () => {
    const at = { folder: "/srv", access: "read" as const, highlighted: null };
    expect(pickOf(at, { ...rules, writable: true, mode: "folder" })).toEqual({ ok: false, why: "read-only" });
    const accept = (path: string) => (path.startsWith("/srv/app") ? null : "Pick something inside the workspace folder.");
    expect(pickOf({ ...at, highlighted: file("x") }, { ...rules, mode: "any", accept })).toEqual({ ok: false, why: { custom: "Pick something inside the workspace folder." } });
  });
});

describe("the breadcrumbs", () => {
  it("start at This computer in the shell's use", () => {
    expect(crumbsOf("", { kind: "machine" }, LABELS)).toEqual([{ label: "This computer", path: "" }]);
    expect(crumbsOf("C:\\Users\\ben", { kind: "machine" }, LABELS)).toEqual([
      { label: "This computer", path: "" },
      { label: "C:\\", path: "C:\\" },
      { label: "Users", path: "C:\\Users" },
      { label: "ben", path: "C:\\Users\\ben" },
    ]);
  });

  it("start at the granted folder's own name in a plugin's, after the list of them when several", () => {
    const one = { kind: "roots" as const, roots: ["C:\\work\\papote"] };
    expect(crumbsOf("C:\\work\\papote\\crates", one, LABELS)).toEqual([
      { label: "papote", path: "C:\\work\\papote" },
      { label: "crates", path: "C:\\work\\papote\\crates" },
    ]);
    const two = { kind: "roots" as const, roots: ["/srv/app", "/srv/app/data"] };
    // The innermost root holding the path.
    expect(crumbsOf("/srv/app/data/x", two, LABELS)).toEqual([
      { label: "Granted folders", path: "" },
      { label: "data", path: "/srv/app/data" },
      { label: "x", path: "/srv/app/data/x" },
    ]);
  });

  it("collapse their middle when long", () => {
    const crumbs = crumbsOf("/a/b/c/d/e/f", { kind: "machine" }, LABELS);
    expect(collapseCrumbs(crumbs).map((c) => c.label)).toEqual(["This computer", "…", "d", "e", "f"]);
    expect(collapseCrumbs(crumbs)[1]?.path).toBeNull();
  });
});

describe("a view's selector props", () => {
  it("keep a mode, a path within 4,096 characters, and sane extensions", () => {
    expect(pathModeOf("folder")).toBe("folder");
    expect(pathModeOf("drive")).toBe("any");
    expect(pathPropOf("C:\\x")).toBe("C:\\x");
    expect(pathPropOf("x".repeat(4097))).toBe("");
    expect(pathPropOf(42)).toBe("");
    expect(extensionsOf(["json", "toml"])).toEqual(["json", "toml"]);
    expect(extensionsOf([".json"])).toEqual([]);
    expect(extensionsOf(["JSON"])).toEqual([]);
    expect(extensionsOf(Array.from({ length: 21 }, (_, i) => `e${String(i)}`))).toEqual([]);
    expect(extensionsOf(["x".repeat(17)])).toEqual([]);
  });
});
