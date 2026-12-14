import { describe, expect, it } from "vitest";
import { parseNavigate, resolveNavigate } from "../src/plugins/navigate";

const refused = { t: "navigate-refused", message: expect.stringMatching(/^navigate: /) as unknown };

describe("reading a view's navigate", () => {
  it("keeps a path and query, an in-app route, and a papote: address as written", () => {
    expect(parseNavigate({ path: ["a.rs"], query: { line: "2", c: "x" }, replace: true })).toEqual({ t: "navigate", path: ["a.rs"], query: { line: "2" }, replace: true });
    expect(parseNavigate({ route: "/w/dev/wiki" })).toEqual({ t: "navigate", route: "/w/dev/wiki" });
    expect(parseNavigate({ route: "papote:files/a.rs?line=12" })).toEqual({ t: "navigate", route: "papote:files/a.rs?line=12" });
  });

  it("refuses, with a reason, what it cannot follow", () => {
    for (const data of [
      {},
      { path: [".."] },
      { query: "line=2" },
      { route: 3 },
      { route: "https://example.com" },
      { route: "//evil.example" },
      { route: "/\tx" },
      { route: "papote:files/a.rs", path: ["b.rs"] },
      { route: "/w/dev", query: {} },
    ]) {
      expect(parseNavigate(data)).toEqual(refused);
    }
  });

  it("quotes at most 120 characters of a refused route", () => {
    const result = parseNavigate({ route: `x${"a".repeat(500)}` });
    expect(result.t === "navigate-refused" && result.message.length < 250).toBe(true);
  });
});

describe("resolving a papote: route against the view's workspace", () => {
  it("makes a workspace page and a Settings page of this workspace, as a ui-link does", () => {
    expect(resolveNavigate({ t: "navigate", route: "papote:files/src/a.rs?line=12" }, "dev")).toEqual({ t: "navigate", route: "/w/dev/files/src/a.rs?line=12" });
    expect(resolveNavigate({ t: "navigate", route: "papote:settings/marketplace/demo" }, "dev")).toEqual({ t: "navigate", route: "/settings/marketplace/demo?ws=dev" });
    expect(resolveNavigate({ t: "navigate", route: "PAPOTE:", replace: true }, "dev")).toEqual({ t: "navigate", route: "/w/dev", replace: true });
  });

  it("leaves other moves as they came", () => {
    const move = { t: "navigate" as const, route: "/w/other/files" };
    expect(resolveNavigate(move, "dev")).toBe(move);
    const tab = { t: "navigate" as const, path: ["a"] };
    expect(resolveNavigate(tab, null)).toBe(tab);
  });

  it("refuses an address that climbs out of the workspace or is malformed, and any outside a workspace", () => {
    for (const route of ["papote:files/../x", "papote:files/%2e%2e/x", "papote:/w/other", "papote:files//a", "papote:files\\a", "papote:files/a\u0000"]) {
      expect(resolveNavigate({ t: "navigate", route }, "dev")).toEqual(refused);
    }
    expect(resolveNavigate({ t: "navigate", route: "papote:files" }, null)).toEqual(refused);
    expect(resolveNavigate({ t: "navigate", route: "papote:files" }, "")).toEqual(refused);
  });
});

describe("a view's navigate setting the worktree (`wt`)", () => {
  it("keeps a slug or null, alone or with a place", () => {
    expect(parseNavigate({ worktree: "fix-runner" })).toEqual({ t: "navigate", worktree: "fix-runner" });
    expect(parseNavigate({ worktree: null, replace: true })).toEqual({ t: "navigate", worktree: null, replace: true });
    expect(parseNavigate({ route: "/w/dev/files", worktree: "a-2" })).toEqual({ t: "navigate", route: "/w/dev/files", worktree: "a-2" });
    expect(parseNavigate({ path: ["src"], worktree: "work" })).toEqual({ t: "navigate", path: ["src"], worktree: "work" });
  });

  it("refuses a malformed worktree, and drops wt and end from a query", () => {
    for (const worktree of ["", "Fix", "-a", "a-", "../x", "a/b", "a b", "x".repeat(65), 3, {}]) {
      expect(parseNavigate({ worktree })).toEqual(refused);
    }
    expect(parseNavigate({ query: { wt: "fix", end: "merge", line: "1" } })).toEqual({ t: "navigate", query: { line: "1" } });
  });
});
