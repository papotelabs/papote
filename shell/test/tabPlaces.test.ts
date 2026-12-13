// The last place of each tab, for the session (state/tabPlaces.ts): a header tab leads back to
// it with the open conversation, and a tab never left leads to its root.

import { describe, expect, it } from "vitest";
import { rememberTabPlace, tabPlaceHref } from "../src/state/tabPlaces";

describe("tabPlaces", () => {
  it("leads a tab never left to its root, with the open conversation", () => {
    expect(tabPlaceHref("dev", "git", null)).toBe("/w/dev/git");
    expect(tabPlaceHref("dev", "git", "c_1")).toBe("/w/dev/git?c=c_1");
  });

  it("leads back to where the tab was left, per workspace, the shell's parameters not kept", () => {
    const path = ["src", "main.rs"];
    const query = { line: "3", c: "c_9" };
    rememberTabPlace("dev", "files", path, query);
    // Copies were kept: later changes to the caller's values move nothing.
    path.push("x");
    query.line = "99";
    expect(tabPlaceHref("dev", "files", "c_1")).toBe("/w/dev/files/src/main.rs?c=c_1&line=3");
    expect(tabPlaceHref("other", "files", null)).toBe("/w/other/files");
  });
});

describe("tabPlaces and the worktree", () => {
  it("writes wt after c, and wt alone, so a tab click keeps the worktree viewed", () => {
    expect(tabPlaceHref("dev", "git", "c_1", "fix-x")).toBe("/w/dev/git?c=c_1&wt=fix-x");
    expect(tabPlaceHref("dev", "git", null, "fix-x")).toBe("/w/dev/git?wt=fix-x");
    expect(tabPlaceHref("dev", "git", null, null)).toBe("/w/dev/git");
  });

  it("keeps wt next to the remembered place, which never holds it", () => {
    rememberTabPlace("dev", "wt-files", ["a.rs"], { wt: "old", line: "2" });
    expect(tabPlaceHref("dev", "wt-files", null, "fix-x")).toBe("/w/dev/wt-files/a.rs?wt=fix-x&line=2");
  });
});
