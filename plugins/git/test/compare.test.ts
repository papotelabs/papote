// The comparison of two refs in the Git tab (views/compare.ts) against a stand-in shell and backend:
// its address, the list of files from the merge base with their letters, counts and links, one
// file's diff read from the two commits, and what it says when a ref is missing or refused.

import { describe, expect, it, vi } from "vitest";
import type { CompareOk } from "../shared/compare.ts";
import { asCompare, asCompareFile } from "../shared/compare.ts";
import { compareHref, readPlace, routePlace } from "../views/model.ts";
import { FakeBackend, fileDiff, ok } from "./fakeBackend.ts";
import { FakeShell, preload, type Node } from "./fakeShell.ts";

await preload(() => import("../views/tab.ts"));

const MB = "a".repeat(40);
const HEAD = "b".repeat(40);
const QUERY = { view: "compare", base: "main", head: "feature/x" };

let shell: FakeShell;

async function startTab(b: FakeBackend, path: string[] = [], query: Record<string, string> = QUERY, size = "wide"): Promise<void> {
  shell = new FakeShell(b.handlers());
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init(path, size, query);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

async function act(n: Node, name: string, payload: unknown = null): Promise<void> {
  shell.event(n, name, payload);
  await shell.settle();
  expect(shell.refused).toEqual([]);
}

function compared(more: Partial<CompareOk> = {}): CompareOk {
  return {
    state: "ok",
    base: { ref: "main", commit: "c".repeat(40), short: "ccccccc" },
    head: { ref: "feature/x", commit: HEAD, short: "bbbbbbb", via: "origin/feature/x" },
    mergeBase: MB,
    files: [
      { path: "src/a.rs", letter: "M", added: 3, removed: 1 },
      { path: "src/new.rs", from: "src/old.rs", letter: "R", added: 0, removed: 0 },
      { path: "logo.png", letter: "A", added: 0, removed: 0, binary: true },
    ],
    total: 3,
    listed: 3,
    max: 5000,
    truncated: false,
    more: false,
    added: 3,
    removed: 1,
    ...more,
  };
}

function backend(): FakeBackend {
  const b = new FakeBackend();
  b.compares.set("main...feature/x", compared());
  const file = (path: string, more: Record<string, unknown> = {}) => ({
    path,
    base: MB,
    head: HEAD,
    a: { ref: "commit", commit: MB, path, size: 10 },
    b: { ref: "commit", commit: HEAD, path, size: 12 },
    added: 3,
    removed: 1,
    binary: false,
    submodule: false,
    tooLarge: false,
    maxDiffKB: 512,
    whitespace: "all",
    noChange: false,
    ...more,
  });
  b.compareFiles.set("src/a.rs", file("src/a.rs"));
  b.compareFiles.set("src/new.rs", file("src/new.rs", { from: "src/old.rs", a: { ref: "commit", commit: MB, path: "src/old.rs", size: 5 } }));
  return b;
}

describe("the comparison's address", () => {
  it("reads view=compare with its refs, and links back to it", () => {
    expect(readPlace({ path: [], query: QUERY })).toEqual({ path: "", side: null, view: "compare", base: "main", head: "feature/x" });
    expect(readPlace({ path: ["src", "a.rs"], query: { ...QUERY, side: "staged" } })).toMatchObject({ path: "src/a.rs", side: null, view: "compare" });
    expect(compareHref("main", "feature/x")).toBe("papote:git?view=compare&base=main&head=feature%2Fx");
    expect(compareHref("main", "feature/x", "src/a.rs")).toBe("papote:git/src/a.rs?view=compare&base=main&head=feature%2Fx");
    // The Changes pane marks no row of a comparison.
    expect(routePlace({ route: { tab: "git", path: ["src", "a.rs"], query: QUERY } })).toBeNull();
  });

  it("checks the answers before drawing", () => {
    expect(asCompare(compared())).toEqual(compared());
    expect(asCompare({ state: "missing-ref", which: "head", message: "x" })).toEqual({ state: "missing-ref", which: "head", message: "x" });
    expect(asCompare({ ...compared(), files: [{ path: 1 }] })).toBeNull();
    expect(asCompare({ state: "weird", message: "x" })).toBeNull();
    expect(asCompareFile({ path: "a", base: MB, head: HEAD, a: { ref: "commit", path: "a", size: 1 } })).toBeNull();
  });
});

describe("the comparison in the Git tab", () => {
  it("lists the files from the merge base with letters, counts and links", async () => {
    const b = backend();
    await startTab(b);
    expect(b.compareCalls).toEqual([{ handler: "compare", base: "main", head: "feature/x" }]);
    const text = shell.text();
    expect(text).toContain("main … feature/x");
    expect(text).toContain("From the merge base aaaaaaa to feature/x bbbbbbb");
    expect(text).toContain("feature/x is the remote branch origin/feature/x.");
    expect(shell.one("ui-page-header").props.title).toBe("Compare");
    expect(shell.text(shell.one("ui-page-meta"))).toContain("3 files changed");
    expect(text).toContain("from src/old.rs");
    expect(text).toContain("binary");
    const links = shell.all("ui-link").map((n) => n.props.href);
    expect(links).toContain("papote:git/src/a.rs?view=compare&base=main&head=feature%2Fx");
    expect(links).toContain("papote:git/logo.png?view=compare&base=main&head=feature%2Fx");
    expect(shell.all("ui-badge").map((n) => shell.textOf(n))).toEqual(["M", "R", "A"]);
  });

  it("opens a file's diff with ui-diff reading both commits", async () => {
    const b = backend();
    await startTab(b, ["src", "new.rs"]);
    expect(b.compareCalls.at(-1)).toEqual({ handler: "compare.file", base: MB, head: HEAD, path: "src/new.rs", from: "src/old.rs" });
    const diff = shell.one("ui-diff");
    expect(diff.props.a).toEqual({ label: "Merge base aaaaaaa", source: "side", args: { path: "src/old.rs", ref: "commit", commit: MB } });
    expect(diff.props.b).toEqual({ label: "feature/x bbbbbbb", source: "side", args: { path: "src/new.rs", ref: "commit", commit: HEAD } });
    expect(diff.props.mode).toBe("view");
    expect(shell.one("ui-page-header").props).toMatchObject({ title: "src/new.rs", truncate: "middle", badge: { label: "R" }, meta: "Renamed" });
    expect(shell.text(shell.one("ui-page-meta"))).toContain("from src/old.rs");
    const bar = shell.one("ui-page-toolbar", { label: "File actions" });
    expect((bar.props.items as { key: string }[]).map((i) => i.key)).toEqual(["list", "refresh"]);
    await act(bar, "press", { key: "list" });
    expect(shell.sent("navigate").at(-1)).toMatchObject({ route: "papote:git?view=compare&base=main&head=feature%2Fx" });
    await act(shell.one("ui-select", { label: "Whitespace" }), "change", { value: "ignore-all" });
    expect(b.compareCalls.at(-1)).toMatchObject({ handler: "compare.file", whitespace: "ignore-all" });
    expect(shell.one("ui-diff").props.whitespace).toBe("ignore-all");
  });

  it("holds a file over the limit, and says an added side is nothing", async () => {
    const b = backend();
    b.compareFiles.set("src/a.rs", { ...(b.compareFiles.get("src/a.rs") as object), tooLarge: true, a: { ref: "empty", path: "src/a.rs", size: 0 } });
    await startTab(b, ["src", "a.rs"], QUERY, "compact");
    expect(shell.text()).toContain("larger than 512 KB");
    await act(shell.byText("ui-button", "Load the diff"), "press");
    const diff = shell.one("ui-diff");
    expect(diff.props.layout).toBe("inline");
    expect(diff.props.a).toEqual({ label: "Nothing", source: "side", args: { path: "src/a.rs", ref: "empty" } });
  });

  it("follows the view's width with the diff until Unified or Split is picked, which it keeps", async () => {
    const b = backend();
    await startTab(b, ["src", "a.rs"], QUERY, "compact");
    expect(shell.one("ui-diff").props.layout).toBe("inline");
    shell.init(["src", "a.rs"], "wide", QUERY);
    await shell.settle();
    expect(shell.one("ui-diff").props.layout).toBe("split");
    await act(shell.one("ui-segmented", { label: "Layout" }), "change", { value: "inline" });
    expect(shell.one("ui-diff").props.layout).toBe("inline");
    shell.init(["src", "a.rs"], "compact", QUERY);
    await shell.settle();
    shell.init(["src", "a.rs"], "wide", QUERY);
    await shell.settle();
    expect(shell.one("ui-diff").props.layout).toBe("inline");
    await act(shell.one("ui-segmented", { label: "Layout" }), "change", { value: "split" });
    expect(shell.one("ui-diff").props.layout).toBe("split");
    expect(shell.refused).toEqual([]);
  });

  it("puts Unified and Split in the ⋯ menu at compact size, and shows the one picked there", async () => {
    const b = backend();
    await startTab(b, ["src", "a.rs"], QUERY, "compact");
    const bar = () => shell.one("ui-page-toolbar", { label: "File actions" });
    const items = () => bar().props.items as { key: string; pressed?: boolean; show?: string }[];
    expect(items().map((i) => i.key)).toEqual(["list", "refresh", "layout:inline", "layout:split", "ws:all", "ws:ignore-change", "ws:ignore-all", "ws:ignore-cr-at-eol"]);
    expect(items().filter((i) => i.pressed === true).map((i) => i.key)).toEqual(["layout:inline", "ws:all"]);
    // No Whitespace select on a row of its own: the header is the working diff's.
    expect(shell.all("ui-select", { label: "Whitespace" })).toEqual([]);
    const diff = shell.one("ui-diff");
    const calls = b.compareCalls.length;
    await act(bar(), "press", { key: "layout:split" });
    // The same diff, laid out again, and nothing read again.
    expect([shell.one("ui-diff"), diff.props.layout, b.compareCalls.length]).toEqual([diff, "split", calls]);
    expect(items().filter((i) => i.pressed === true).map((i) => i.key)).toEqual(["layout:split", "ws:all"]);
    await act(bar(), "press", { key: "ws:ignore-all" });
    expect(b.compareCalls.at(-1)).toMatchObject({ handler: "compare.file", whitespace: "ignore-all" });
    expect(items().filter((i) => i.pressed === true).map((i) => i.key)).toEqual(["layout:split", "ws:ignore-all"]);
    // Wider, the segmented control and the select hold them, not the menu.
    shell.init(["src", "a.rs"], "wide", QUERY);
    await shell.settle();
    expect(items().map((i) => i.key)).toEqual(["list", "refresh"]);
    expect(shell.one("ui-select", { label: "Whitespace" }).props.value).toBe("ignore-all");
  });

  it("shows the whitespace option chosen over the working diff, and the working diff the one chosen here", async () => {
    const b = backend();
    b.changes = ok({ unstaged: [{ path: "src/a.rs", letter: "M", added: 1, removed: 0 }] });
    b.files.set("unstaged:src/a.rs", fileDiff("src/a.rs"));
    await startTab(b, ["src", "a.rs"], { side: "unstaged" }, "compact");
    await act(shell.one("ui-page-toolbar", { label: "File actions" }), "press", { key: "ws:ignore-cr-at-eol" });
    shell.context(["src", "a.rs"], QUERY);
    await shell.settle();
    expect(b.compareCalls.at(-1)).toMatchObject({ handler: "compare.file", whitespace: "ignore-cr-at-eol" });
    const pressed = (): string[] => (shell.one("ui-page-toolbar", { label: "File actions" }).props.items as { key: string; pressed?: boolean }[]).filter((i) => i.pressed === true).map((i) => i.key);
    expect(pressed()).toContain("ws:ignore-cr-at-eol");
    await act(shell.one("ui-page-toolbar", { label: "File actions" }), "press", { key: "ws:ignore-change" });
    shell.context(["src", "a.rs"], { side: "unstaged" });
    await shell.settle();
    expect(shell.one("ui-diff").props.whitespace).toBe("ignore-change");
    expect(pressed()).toContain("ws:ignore-change");
  });

  it("says a change of whitespace alone under the option chosen, and reads it all on Show all", async () => {
    const b = backend();
    const file = b.compareFiles.get("src/a.rs") as object;
    await startTab(b, ["src", "a.rs"]);
    b.compareFiles.set("src/a.rs", { ...file, noChange: true });
    await act(shell.one("ui-select", { label: "Whitespace" }), "change", { value: "ignore-change" });
    expect(shell.text()).toContain("Only whitespace changed in src/a.rs: nothing is left once whitespace is ignored (Ignore changes in whitespace).");
    expect(shell.all("ui-diff")).toEqual([]);
    b.compareFiles.set("src/a.rs", file);
    await act(shell.byText("ui-button", "Show all"), "press");
    expect(b.compareCalls.at(-1)).toMatchObject({ handler: "compare.file", whitespace: "all" });
    expect(shell.one("ui-diff").props.whitespace).toBe("all");
  });

  it("says a ref that is not in the repository, with the advice to fetch it", async () => {
    const b = backend();
    await startTab(b, [], { view: "compare", base: "main", head: "pr/42" });
    expect(shell.text()).toContain("A ref is not in this repository");
    expect(shell.text()).toContain("pr/42 is not in this repository: fetch it first");
    expect(shell.all("ui-diff")).toEqual([]);
  });

  it("says a refused ref, and asks nothing without both refs", async () => {
    const b = backend();
    b.compares.set("-x...feature/x", { state: "bad-ref", which: "base", message: "-x is not a ref name: it may not start with -" });
    await startTab(b, [], { view: "compare", base: "-x", head: "feature/x" });
    expect(shell.text()).toContain("Not a ref name");
    expect(shell.text()).toContain("may not start with -");

    const empty = backend();
    await startTab(empty, [], { view: "compare", base: "main" });
    expect(shell.text()).toContain("Give the two refs to compare");
    expect(empty.compareCalls).toEqual([]);
  });

  it("says a comparison that could not be read in a toast, and Comparison not loaded with Retry in its place", async () => {
    const b = backend();
    let fail = true;
    const handlers = b.handlers();
    const compare = handlers.compare!;
    handlers.compare = (args) => { if (fail) throw new Error("git merge-base failed"); return compare(args); };
    shell = new FakeShell(handlers);
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init([], "wide", QUERY);
    await shell.settle();
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-compare", tone: "danger", text: "Could not compare: git merge-base failed", action: { label: "Retry" } })]);
    expect(shell.text()).toContain("Comparison not loaded");
    expect(shell.text()).not.toContain("merge-base failed");
    expect(shell.all("ui-text", { tone: "danger" })).toEqual([]);
    fail = false;
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(shell.text(shell.one("ui-page-meta"))).toContain("3 files changed");
  });

  it("takes git timing out as a failure of the comparison, and a refused ref as a state in no danger tone", async () => {
    const b = backend();
    b.compares.set("main...feature/x", { state: "timeout", message: "git diff ran over 10 s" });
    await startTab(b);
    expect(shell.told("danger")).toEqual(["Could not compare: git took too long: git diff ran over 10 s"]);
    expect(shell.text()).toContain("Comparison not loaded");
    b.compares.set("-x...feature/x", { state: "bad-ref", which: "base", message: "-x is not a ref name: it may not start with -" });
    await startTab(b, [], { view: "compare", base: "-x", head: "feature/x" });
    expect(shell.toasts()).toEqual([]);
    expect(shell.all("ui-text", { tone: "danger" })).toEqual([]);
    expect(shell.all("ui-text", { tone: "warning" }).map((n) => shell.textOf(n))).toEqual(["Not a ref name"]);
  });

  it("says a file's diff that could not be read in a toast, and reads it again on Retry", async () => {
    const b = backend();
    // The stand-in backend throws for a file it has no sides of.
    await startTab(b, ["logo.png"]);
    expect(shell.toasts()).toEqual([expect.objectContaining({ id: "git-compare-file", tone: "danger", text: "Could not read the diff of logo.png: no file logo.png", action: { label: "Retry" } })]);
    expect(shell.text()).toContain("Diff not loaded");
    expect(shell.all("ui-text", { tone: "danger" })).toEqual([]);
    b.compareFiles.set("logo.png", { ...(b.compareFiles.get("src/a.rs") as object), path: "logo.png" });
    await act(shell.byText("ui-button", "Retry"), "press");
    expect(shell.one("ui-diff").props.path).toBe("logo.png");
  });

  it("says a file that is not among the changes, and a list cut by the setting", async () => {
    const b = backend();
    b.compares.set("main...feature/x", compared({ total: 9, truncated: true }));
    await startTab(b, ["README.md"]);
    expect(shell.text()).toContain("README.md is not among the files changed.");
    shell.context([], QUERY);
    await shell.settle();
    expect(shell.text()).toContain("3 of 9 files listed");
  });
});
