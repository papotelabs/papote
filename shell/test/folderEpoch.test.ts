// A workspace's folder changed to another (state/folderEpoch.ts): what tells its plugin views to
// start afresh. Read from the `workspaces` list: not on its first snapshot, nor on a patch that
// leaves the folder as it was, nor for a workspace whose folder the server does not send.

import { createEffect, createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";

interface Entry { slug: string; name: string; folder?: string | null }

const list = vi.hoisted(() => ({ entries: undefined as unknown as Entry[], set: undefined as unknown as (fn: (e: Entry[]) => Entry[]) => void }));

vi.mock("../src/state/client", async () => {
  const { createStore: store } = await import("solid-js/store");
  const [entries, setEntries] = store<Entry[]>([]);
  list.entries = entries;
  list.set = (fn) => { setEntries(fn); };
  return { workspaces: { status: "ready", error: null, get list() { return list.entries; } } };
});

const { folderEpoch, foldersMoved } = await import("../src/state/folderEpoch");

describe("foldersMoved", () => {
  it("names a workspace whose known folder is now another, set and cleared included", () => {
    const known = new Map<string, string | null>();
    expect(foldersMoved(known, [{ slug: "a", folder: "/a" }, { slug: "b", folder: null }])).toEqual([]);
    expect(foldersMoved(known, [{ slug: "a", folder: "/a" }, { slug: "b", folder: null }])).toEqual([]);
    expect(foldersMoved(known, [{ slug: "a", folder: "/a2" }, { slug: "b", folder: "/b" }])).toEqual(["a", "b"]);
    expect(foldersMoved(known, [{ slug: "a", folder: null }])).toEqual(["a"]);
  });

  it("takes no folder field as not known, and a workspace seen first as no change", () => {
    const known = new Map<string, string | null>();
    expect(foldersMoved(known, [{ slug: "a" }])).toEqual([]);
    expect(foldersMoved(known, [{ slug: "a", folder: "/a" }])).toEqual([]);
    expect(foldersMoved(known, [{ slug: "a" }, { slug: "c", folder: "/c" }])).toEqual([]);
    expect(known.get("a")).toBe("/a");
  });
});

describe("folderEpoch", () => {
  it("changes only when the workspace's folder changes to another", () => {
    list.set(() => [{ slug: "sample", name: "Sample", folder: "/one" }, { slug: "other", name: "Other", folder: "/x" }]);
    const seen: number[] = [];
    const dispose = createRoot((d) => {
      createEffect(() => { seen.push(folderEpoch("sample")); });
      return d;
    });
    expect(seen).toEqual([0]);
    // A patch that leaves the folder alone, another workspace's folder: nothing.
    list.set((e) => e.map((w) => (w.slug === "sample" ? { ...w, name: "Sample 2" } : { ...w, folder: "/y" })));
    expect(seen).toEqual([0]);
    expect(folderEpoch("other")).toBe(1);
    // Its own folder, to another and back: each a change.
    list.set((e) => e.map((w) => (w.slug === "sample" ? { ...w, folder: "/two" } : w)));
    list.set((e) => e.map((w) => (w.slug === "sample" ? { ...w, folder: "/one" } : w)));
    expect(seen).toEqual([0, 1, 2]);
    // The same folder sent again: nothing.
    list.set((e) => e.map((w) => (w.slug === "sample" ? { ...w, folder: "/one" } : w)));
    expect(seen).toEqual([0, 1, 2]);
    expect(folderEpoch("constructor")).toBe(0);
    dispose();
  });
});
