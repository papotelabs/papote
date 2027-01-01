// @vitest-environment jsdom
// Each tab's last place is kept per workspace and tab (state/tabPlaces.ts, `host.tabPlace`): a
// restart (the kept memory dropped, storage kept) still leads each header tab back, with its pane.
// Never stored: a place naming a secret conversation, or one too long; a stored value that does not
// read, or whose workspace is gone, leads to the tab's root.

import { describe, expect, it, vi } from "vitest";
import { forgetKeptWorkspace } from "../src/state/kept";
import { resetKeptMemory } from "../src/state/keptCells";
import { markSecret } from "../src/state/secretConversation";
import { MAX_TAB_PLACE_CHARS, readTabPlace, rememberTabPlace, tabPlace, tabPlaceHref } from "../src/state/tabPlaces";

/** The module as a new page loads it: its memory gone, the storage kept. */
async function restarted(): Promise<typeof import("../src/state/tabPlaces")> {
  vi.resetModules();
  return import("../src/state/tabPlaces");
}

describe("tab places kept across a restart", () => {
  it("leads every tab back where it was left after a restart, with its pane", () => {
    rememberTabPlace("dev", "files", ["src", "main.rs"], { line: "3" }, "files:explorer");
    rememberTabPlace("dev", "git", ["log"], {}, "none");
    resetKeptMemory();
    expect(tabPlaceHref("dev", "files", "c_1")).toBe("/w/dev/files/src/main.rs?c=c_1&pane=files%3Aexplorer&line=3");
    expect(tabPlaceHref("dev", "git", null, "fix-x")).toBe("/w/dev/git/log?wt=fix-x&pane=none");
  });

  it("keeps no pane it cannot read, and none when the address had none", () => {
    rememberTabPlace("dev", "files", [], {}, "not a pane");
    expect(tabPlace("dev", "files")).toEqual({ path: [], query: {} });
    rememberTabPlace("dev", "files", ["a"], {});
    resetKeptMemory();
    expect(tabPlaceHref("dev", "files", null)).toBe("/w/dev/files/a");
  });

  it("keeps a place naming a secret conversation for the session only, and drops the older one", async () => {
    rememberTabPlace("dev", "claude", ["older"], {});
    markSecret("c_secret1");
    rememberTabPlace("dev", "claude", ["chat", "c_secret1"], { from: "x" });
    expect(tabPlaceHref("dev", "claude", null)).toBe("/w/dev/claude/chat/c_secret1?from=x");
    const stored = Array.from({ length: localStorage.length }, (_, i) => `${localStorage.key(i) ?? ""}=${localStorage.getItem(localStorage.key(i) ?? "") ?? ""}`);
    expect(stored.join("\n")).not.toContain("c_secret1");
    expect((await restarted()).tabPlaceHref("dev", "claude", null)).toBe("/w/dev/claude");
  });

  it("stores a place that names a conversation not known secret", () => {
    rememberTabPlace("dev", "claude", ["chat"], { id: "c_open1" });
    resetKeptMemory();
    expect(tabPlaceHref("dev", "claude", null)).toBe("/w/dev/claude/chat?id=c_open1");
  });

  it("does not store a place too long to be an address", async () => {
    rememberTabPlace("dev", "files", ["x".repeat(MAX_TAB_PLACE_CHARS)], {});
    expect(tabPlace("dev", "files")?.path).toHaveLength(1);
    expect((await restarted()).tabPlace("dev", "files")).toBeNull();
  });

  it("forgets the places of a workspace that is gone", () => {
    rememberTabPlace("gone", "files", ["a"], {});
    rememberTabPlace("dev", "files", ["b"], {});
    forgetKeptWorkspace("gone");
    resetKeptMemory();
    expect(tabPlaceHref("gone", "files", null)).toBe("/w/gone/files");
    expect(tabPlaceHref("dev", "files", null)).toBe("/w/dev/files/b");
  });
});

describe("readTabPlace", () => {
  it("reads what an address may hold and nothing else", () => {
    expect(readTabPlace({ path: ["a"], query: { line: "1" }, pane: "p:x" })).toEqual({ path: ["a"], query: { line: "1" }, pane: "p:x" });
    expect(readTabPlace({ path: ["a"], query: { c: "c_1", line: "1" } })).toEqual({ path: ["a"], query: { line: "1" } });
    expect(readTabPlace({ path: [".."], query: {} })).toBeUndefined();
    expect(readTabPlace({ path: ["a"], query: [] })).toBeUndefined();
    expect(readTabPlace({ path: ["a"], query: {}, pane: "bad pane" })).toBeUndefined();
    expect(readTabPlace({ path: ["a"], query: {}, pane: 3 })).toBeUndefined();
    expect(readTabPlace(null)).toBeUndefined();
    expect(readTabPlace(["a"])).toBeUndefined();
  });
});
