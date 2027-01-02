// The Review pane comes back as the person left it (views/kept.ts): the chooser or the picker left
// open, a pair half filled, the chooser's chip, filter and Show them, the review list's filter and
// its folders; and the helpers of kept.ts (the `keep` names, the pair read back, the message fold).
// Each view test sets something as the person would, stops the view, starts a new one on what was
// kept and looks at what it draws.

import { afterEach, describe, expect, it, vi } from "vitest";
import { keepName, readPair, readStrings } from "../views/kept.ts";
import { MessageFold, type FoldStore } from "../views/reviewTitle.ts";
import type { FakeBackend } from "./fakeBackend.ts";
import { FakeShell, preload, type Node } from "./fakeShell.ts";
import { backend, compare } from "./reviewPaneFixtures.ts";
import { BRANCHES, QUERY, reviewOf, rowOf } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/review.ts"));

let shell: FakeShell;

/** The Review pane started with the tab at `query`, on what `kept` holds. */
async function start(b: FakeBackend, query: Record<string, string> = {}, kept = new Map<string, unknown>()): Promise<void> {
  shell = new FakeShell(b.handlers());
  for (const [k, v] of kept) shell.state.set(k, v);
  shell.install();
  vi.resetModules();
  await import("../views/review.ts");
  shell.initReview([], query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

/** The view stopped (its pane left): what the shell kept of it. */
async function leave(): Promise<Map<string, unknown>> {
  shell.post({ t: "dispose" });
  await shell.settle();
  return new Map(shell.state);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

afterEach(() => {
  shell.post({ t: "dispose" });
});

/** A backend whose branches review holds `files`. */
function withFiles(files: Record<string, unknown>[]): FakeBackend {
  const b = backend();
  b.reviews.set(JSON.stringify(BRANCHES), reviewOf(BRANCHES, files));
  return b;
}

const rowLabels = (): string[] => shell.all("ui-list-item").sort((a, b) => Number(a.props.index) - Number(b.props.index)).map((n) => String(n.props.label));
const showRows = (): Promise<void> => act(shell.one("ui-tree"), "range", { from: 0, to: 100, seq: 1 });

describe("the pane's chooser and picker", () => {
  it("comes back with the picker open and the pair left half filled", async () => {
    const b = backend();
    await start(b);
    await compare(shell);
    await act(shell.one("ui-picker", { label: "Base" }), "change", { value: "br:feature/x" });
    expect(shell.state.get("review.mode")).toBe("comparing");
    expect(shell.state.get("review.half")).toEqual({ base: "feature/x", compare: null });
    const kept = await leave();
    await start(b, {}, kept);
    expect(shell.one("ui-picker", { label: "Base" }).props.value).toBe("br:feature/x");
    // A whole pair picked is the last source, and the half one goes.
    await act(shell.one("ui-picker", { label: "Compare" }), "change", { value: "pr:12" });
    expect(shell.state.has("review.half")).toBe(false);
  });

  it("comes back with Review something else open over the review named", async () => {
    const b = withFiles([rowOf("a.ts")]);
    await start(b, QUERY);
    await act(shell.byText("ui-button", "Review something else"), "press");
    expect(shell.state.get("review.mode")).toBe("choosing");
    const kept = await leave();
    await start(b, QUERY, kept);
    expect(shell.all("ui-tree")).toEqual([]);
    expect(shell.all("ui-item-list", { label: "Anything else" })).toHaveLength(1);
    await act(shell.byText("ui-button", "Back to the review"), "press");
    expect(shell.state.has("review.mode")).toBe(false);
  });

  it("comes back with the chooser's chip and filter", async () => {
    const b = backend();
    await start(b);
    await act(shell.find("ui-chip", (n) => String(n.props.label).startsWith("Branches")), "press");
    await act(shell.one("ui-text-field", { search: true }), "input", { value: "feat" });
    const kept = await leave();
    expect(kept.get("review.chooser")).toEqual({ chip: "branches", showHidden: false });
    expect(kept.get("review.chooser.text")).toBe("feat");
    await start(b, {}, kept);
    expect(shell.find("ui-chip", (n) => String(n.props.label).startsWith("Branches")).props.selected).toBe(true);
    expect(shell.one("ui-text-field", { search: true }).props.value).toBe("feat");
  });
});

describe("the review's list", () => {
  it("comes back with its filter and chip, for every review", async () => {
    const b = withFiles([rowOf("src/app.ts", "reviewed"), rowOf("src/edit.ts", "modified")]);
    await start(b, QUERY);
    await act(shell.one("ui-chip", { label: "Edited" }), "press");
    await act(shell.one("ui-text-field"), "input", { value: "edit" });
    const kept = await leave();
    expect(kept.get("review.list.filter")).toEqual({ text: "edit", chip: "edited" });
    await start(b, QUERY, kept);
    expect(shell.one("ui-text-field").props.value).toBe("edit");
    expect(shell.one("ui-chip", { label: "Edited" }).props.selected).toBe(true);
    await showRows();
    expect(rowLabels()).toEqual(["src", "edit.ts"]);
    expect(shell.one("ui-tree").props.keep).toBe("review-list:.");
  });

  it("comes back with the folders as the person left them, not as a new review starts", async () => {
    const b = withFiles([rowOf("d/x.ts", "reviewed"), rowOf("e/z.ts")]);
    await start(b, QUERY);
    await showRows();
    // A folder whose files are all viewed starts closed; the person opens it.
    expect(rowLabels()).toEqual(["d", "e", "z.ts"]);
    await act(shell.one("ui-tree"), "toggle", { key: "dir:unstaged:d", expanded: true });
    await act(shell.one("ui-tree"), "toggle", { key: "dir:unstaged:e", expanded: false });
    const kept = await leave();
    expect(kept.get("review.folders")).toEqual([[".\nk", ["dir:unstaged:e"]]]);
    await start(b, QUERY, kept);
    await showRows();
    expect(rowLabels()).toEqual(["d", "x.ts", "e"]);
  });
});

describe("kept.ts's helpers", () => {
  it("names an element by what it shows, under the shell's 200 characters, with no control character", () => {
    expect(keepName("diff", "staged", "a.txt")).toBe("diff:.:staged:a.txt");
    const long = keepName("diff", "x/".repeat(150));
    expect(long.length).toBe(200);
    expect(long).not.toBe(keepName("diff", "x/".repeat(149) + "y/"));
    expect(keepName("blame", "a\u0007b")).toBe("blame:.:a b");
  });

  it("reads a half pair back only when it is one", () => {
    expect(readPair({ base: "main", compare: null })).toEqual({ base: "main", compare: null });
    expect(readPair({ base: "", compare: { kind: "pr", number: 3, base: "dev" } })).toEqual({ base: "", compare: { kind: "pr", number: 3, base: "dev" } });
    expect(readPair({ base: "", compare: { kind: "branch", name: "x", folder: "w" } })).toEqual({ base: "", compare: { kind: "branch", name: "x", uncommitted: false, folder: "w" } });
    expect(readPair({ base: "main", compare: { kind: "dirty" } })).toEqual({ base: "main", compare: { kind: "dirty" } });
    for (const bad of [null, "x", { base: "", compare: null }, { base: 1 }, { base: "m", compare: { kind: "pr", number: -1 } }, { base: "m", compare: { kind: "what" } }]) expect(readPair(bad)).toBeUndefined();
    expect(readStrings(["a", "a", 3, "b"], 5)).toEqual(["a", "b"]);
    expect(readStrings("a")).toBeUndefined();
  });

  it("keeps a commit's message unfolded in its store, folded again once another commit is shown", () => {
    let held = "";
    const store: FoldStore = { get: () => held, set: (h) => { held = h; }, clear: () => { held = ""; } };
    const first = new MessageFold(store);
    expect(first.isOpen("A")).toBe(false);
    first.set("A", true);
    // A new view on the same store: still unfolded.
    const again = new MessageFold(store);
    expect(again.isOpen("A")).toBe(true);
    expect(again.isOpen("B")).toBe(false);
    expect(held).toBe("");
    again.set("B", true);
    again.set("B", false);
    expect(held).toBe("");
  });
});
