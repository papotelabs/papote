import { describe, expect, it } from "vitest";
import { MAX_QUERY_KEYS, checkPath, checkQuery, checkWorktree, hrefWithWorktree, parseEndAction, parsePluginQuery, parseWorktree, tabHref } from "../src/state/pluginAddress";
import { parsePane, parseRightPane, parseRoute } from "../src/state/routes";
import { parseWorkerMessage } from "../src/plugins/protocol";

describe("a plugin's part of the address", () => {
  it("reads every segment after the tab as the plugin path, decoded", () => {
    expect(parseRoute("/w/dev/files/server/src/main.rs")).toEqual({ name: "workspace", slug: "dev", tab: "files", path: ["server", "src", "main.rs"] });
    expect(parseRoute("/w/dev/files/a%2Fb/c%20d")).toEqual({ name: "workspace", slug: "dev", tab: "files", path: ["a/b", "c d"] });
    expect(parseRoute("/w/dev/files/a/")).toEqual({ name: "workspace", slug: "dev", tab: "files", path: ["a"] });
  });

  it("refuses dot segments, empty segments and control characters", () => {
    expect(parseRoute("/w/dev/files/%2E%2E/x").name).toBe("not-found");
    expect(parseRoute("/w/dev/files/./x").name).toBe("not-found");
    expect(parseRoute("/w/dev/files/a//b").name).toBe("not-found");
    expect(parseRoute("/w/dev/files/a%0Ab").name).toBe("not-found");
  });

  it("reads the plugin's query: not the shell's keys, the first of a repeated one, at most 20", () => {
    expect(parsePluginQuery("?c=c_1&line=15&pane=files:explorer&line=3&find=a%20b&q=x")).toEqual({ line: "15", find: "a b" });
    const many = Array.from({ length: 30 }, (_, i) => `k${i}=v`).join("&");
    expect(Object.keys(parsePluginQuery(`?${many}`))).toHaveLength(MAX_QUERY_KEYS);
    expect(parsePluginQuery(`?long=${"x".repeat(3000)}&ok=1`)).toEqual({ ok: "1" });
    expect(parsePluginQuery("?hl=a%E2%80%AEb%07")).toEqual({ hl: "ab" });
  });

  it("keeps __proto__ as a plain key, never the object's prototype", () => {
    const q = parsePluginQuery("?__proto__=x&line=1");
    expect(Object.getPrototypeOf(q)).toBe(Object.prototype);
    expect(Object.keys(q)).toEqual(["__proto__", "line"]);
  });

  it("writes a tab's address with its path and query, keeping the shell's own parameters", () => {
    expect(tabHref("dev", "files", ["server", "a b.rs"], { line: "3" }, "?c=c_1&line=9&pane=files:explorer")).toBe(
      "/w/dev/files/server/a%20b.rs?c=c_1&pane=files%3Aexplorer&line=3",
    );
    expect(tabHref("dev", "files", ["a/b"], {})).toBe("/w/dev/files/a%2Fb");
    expect(tabHref("dev", "files", [], { c: "c_evil" }, "?c=c_1")).toBe("/w/dev/files?c=c_1");
  });

  it("reads what parseRoute writes back", () => {
    const href = tabHref("dev", "files", ["x?y#z", "é"], {});
    expect(parseRoute(href)).toEqual({ name: "workspace", slug: "dev", tab: "files", path: ["x?y#z", "é"] });
  });

  it("checks a view's path and query", () => {
    expect(checkPath(["a", "b.rs"])).toEqual(["a", "b.rs"]);
    expect(checkPath(["a", ".."])).toBeNull();
    expect(checkPath(["", "b"])).toBeNull();
    expect(checkPath("a/b")).toBeNull();
    expect(checkPath(["a\u0000"])).toBeNull();
    expect(checkQuery({ line: "3", c: "c_x", n: 4, "bad key": "x" })).toEqual({ line: "3" });
    expect(checkQuery(["x"])).toBeNull();
  });

  it("reads ?pane and ?rpane", () => {
    expect(parsePane("files:explorer")).toBe("files:explorer");
    expect(parsePane("none")).toBe("none");
    expect(parsePane("javascript:alert(1)")).toBeNull();
    expect(parseRightPane("git:history")).toBe("git:history");
    expect(parseRightPane("activity")).toBe("activity");
    expect(parseRightPane("nope")).toBeNull();
  });
});

describe("navigate from a view", () => {
  it("reads a path and query, or a checked in-app route", () => {
    expect(parseWorkerMessage({ t: "navigate", path: ["a.rs"], query: { line: "2" }, replace: true })).toEqual({
      t: "navigate", path: ["a.rs"], query: { line: "2" }, replace: true,
    });
    expect(parseWorkerMessage({ t: "navigate", route: "/w/dev/files/a.rs" })).toEqual({ t: "navigate", route: "/w/dev/files/a.rs" });
  });

  it("refuses a malformed or empty one, and a route to another site, so the view is answered", () => {
    for (const data of [
      { t: "navigate" },
      { t: "navigate", path: ["..", "etc"] },
      { t: "navigate", route: "//evil.example" },
      { t: "navigate", route: "https://evil.example" },
      { t: "navigate", route: "/w/dev", path: ["a"] },
      { t: "navigate", query: "line=1" },
    ]) {
      expect(parseWorkerMessage(data)).toMatchObject({ t: "navigate-refused" });
    }
  });
});

describe("the shell keys wt and end", () => {
  it("are the shell's own: kept by a tab's navigate, never the plugin's", () => {
    expect(parsePluginQuery("?wt=fix&end=merge&line=3")).toEqual({ line: "3" });
    expect(tabHref("dev", "git", ["log"], { wt: "x", end: "y", sel: "1" }, "?c=c_1&wt=fix&end=merge&sel=old")).toBe("/w/dev/git/log?c=c_1&wt=fix&end=merge&sel=1");
  });

  it("reads a worktree slug, null for the main checkout or a malformed one", () => {
    expect(parseWorktree("fix-runner")).toBe("fix-runner");
    expect(parseWorktree("con-wt")).toBe("con-wt");
    expect(parseWorktree("a")).toBe("a");
    for (const bad of [null, "", "Fix", "-a", "a-", "..", "a/b", "a%2Fb", "x".repeat(65)]) expect(parseWorktree(bad)).toBeNull();
    expect(checkWorktree(null)).toBeNull();
    expect(checkWorktree("fix")).toBe("fix");
    expect(checkWorktree("../fix")).toBeUndefined();
  });

  it("reads an end action id", () => {
    expect(parseEndAction("merge")).toBe("merge");
    expect(parseEndAction("push-branch")).toBe("push-branch");
    for (const bad of [null, "", "1merge", "Merge", "a_b", "x".repeat(33)]) expect(parseEndAction(bad)).toBeNull();
  });

  it("sets or removes wt on an address, keeping the rest", () => {
    expect(hrefWithWorktree("/w/dev/files/a.rs?c=c_1&line=2#L2", "fix")).toBe("/w/dev/files/a.rs?c=c_1&line=2&wt=fix#L2");
    expect(hrefWithWorktree("/w/dev/files?wt=old&q=a%20b", null)).toBe("/w/dev/files?q=a%20b");
    expect(hrefWithWorktree("/w/dev/files?wt=old", "new")).toBe("/w/dev/files?wt=new");
  });
});
