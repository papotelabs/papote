// The conversation list's tree (state/conversationTree.ts): nesting, orphans, cycles, order, folds.

import { afterEach, describe, expect, it } from "vitest";
import {
  ancestorsOf, buildConversationTree, foldedConversations, nestConversations, newestInSubtrees, pruneConversationFolds, setConversationFold,
  toggleConversationFold, treePlaces, unfoldConversations, type Treed,
} from "../src/state/conversationTree";

const row = (id: string, parent?: string, started?: boolean): Treed =>
  parent === undefined ? { id } : { id, preparedBy: { conversation: parent, agent: "a", sharedFolder: false, ...(started ? { started } : {}) } };
const ids = (rows: readonly Treed[]) => rows.map((r) => r.id);
const none: ReadonlySet<string> = new Set();

describe("conversation tree", () => {
  it("nests a child under its parent, depth first, in the order given", () => {
    const rows = [row("a"), row("c1", "a"), row("b"), row("c2", "a", true), row("g", "c1")];
    expect(ids(nestConversations(rows, none))).toEqual(["a", "c1", "g", "c2", "b"]);
    expect(treePlaces(rows).get("g")).toEqual({ depth: 2, children: 0, descendants: 0, parent: "c1" });
    expect(treePlaces(rows).get("a")).toEqual({ depth: 0, children: 2, descendants: 3 });
  });

  it("keeps a parent's own place and the given order among siblings", () => {
    // Newest first: b's activity is the latest, its child sorts among its own siblings.
    const rows = [row("b"), row("k2", "a"), row("a"), row("k1", "a")];
    expect(ids(nestConversations(rows, none))).toEqual(["b", "a", "k2", "k1"]);
  });

  it("shows a child whose parent is not listed at top level", () => {
    const rows = [row("x", "gone"), row("p"), row("y", "p")];
    expect(ids(nestConversations(rows, none))).toEqual(["x", "p", "y"]);
    expect(treePlaces(rows).get("x")?.depth).toBe(0);
  });

  it("never nests under its own descendant", () => {
    const rows = [row("a", "b"), row("b", "a"), row("s", "s"), row("c", "b")];
    const out = ids(nestConversations(rows, none));
    expect([...out].sort()).toEqual(["a", "b", "c", "s"]);
    expect(buildConversationTree(rows).map((n) => n.row.id)).toEqual(["a", "s"]);
    expect(out).toEqual(["a", "b", "c", "s"]);
  });

  it("leaves out the descendants of a folded parent", () => {
    const rows = [row("a"), row("c", "a"), row("g", "c"), row("b")];
    expect(ids(nestConversations(rows, new Set(["a"])))).toEqual(["a", "b"]);
    expect(ids(nestConversations(rows, new Set(["c"])))).toEqual(["a", "c", "b"]);
  });

  it("lists the ancestors of a row, nearest first", () => {
    const places = treePlaces([row("a"), row("c", "a"), row("g", "c"), row("x")]);
    expect(ancestorsOf(places, "g")).toEqual(["c", "a"]);
    expect(ancestorsOf(places, "a")).toEqual([]);
    expect(ancestorsOf(places, "unknown")).toEqual([]);
  });

  it("finds each row's newest activity in its subtree, a row with no listed parent heading its own", () => {
    const at = (id: string, updatedAt: number, parent?: string) => ({ ...row(id, parent), updatedAt });
    const newest = newestInSubtrees([at("a", 1), at("c", 5, "a"), at("g", 9, "c"), at("d", 7, "a"), at("b", 4), at("x", 3, "gone")]);
    expect([...newest].sort(([p], [q]) => p.localeCompare(q))).toEqual([["a", 9], ["b", 4], ["c", 9], ["d", 7], ["g", 9], ["x", 3]]);
    // A cycle is cut as the tree cuts it: every row still gets a time.
    expect(newestInSubtrees([at("m", 2, "n"), at("n", 6, "m")])).toEqual(new Map([["m", 6], ["n", 6]]));
    expect(newestInSubtrees([]).size).toBe(0);
  });

  it("is a flat list when nobody is nested", () => {
    const rows = [row("a"), row("b")];
    expect(ids(nestConversations(rows, none))).toEqual(["a", "b"]);
    expect(nestConversations([], none)).toEqual([]);
  });
});

describe("the folds", () => {
  afterEach(() => { unfoldConversations([...foldedConversations()]); });

  it("toggles a fold, sets it and unfolds several", () => {
    toggleConversationFold("a");
    expect([...foldedConversations()]).toEqual(["a"]);
    toggleConversationFold("a");
    expect(foldedConversations().size).toBe(0);
    setConversationFold("a", true);
    setConversationFold("b", true);
    const same = foldedConversations();
    setConversationFold("a", true);
    expect(foldedConversations()).toBe(same);
    unfoldConversations(["a", "zzz"]);
    expect([...foldedConversations()]).toEqual(["b"]);
    unfoldConversations(["zzz"]);
    expect([...foldedConversations()]).toEqual(["b"]);
  });

  it("drops the folds of conversations no longer listed", () => {
    setConversationFold("a", true);
    setConversationFold("gone", true);
    pruneConversationFolds(new Set(["a", "b"]));
    expect([...foldedConversations()]).toEqual(["a"]);
    const same = foldedConversations();
    pruneConversationFolds(new Set(["a"]));
    expect(foldedConversations()).toBe(same);
  });

  it("unfolds the ancestors of the open conversation so it is shown", () => {
    const rows = [row("a"), row("c", "a"), row("g", "c")];
    setConversationFold("a", true);
    setConversationFold("c", true);
    expect(ids(nestConversations(rows, foldedConversations()))).toEqual(["a"]);
    unfoldConversations(ancestorsOf(treePlaces(rows), "g"));
    expect(ids(nestConversations(rows, foldedConversations()))).toEqual(["a", "c", "g"]);
  });
});
