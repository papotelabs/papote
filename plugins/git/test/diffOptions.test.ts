// One file's diff in the Git tab, a comparison and the Review screen: a whitespace option shown at
// once with its counts read again in place (views/diffCounts.ts), a diff past what `ui-diff` draws
// said with Open in editor rather than Load the diff (views/diffLimit.ts), and the header at compact
// size, Unified until Split is picked in the ⋯ menu, with the whitespace options there too
// (views/diffControls.ts).

import { describe, expect, it, vi } from "vitest";
import { DRAWN_MAX, SIDE_MAX, heldBack, overDrawn, pairSize } from "../views/diffLimit.ts";
import { editorHref } from "../views/model.ts";
import { FakeBackend, fileDiff, ok } from "./fakeBackend.ts";
import { FakeShell, preload, type Node } from "./fakeShell.ts";
import { rowOf, sidesOf, startScreen } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/tab.ts"));

let shell: FakeShell;

async function startTab(b: FakeBackend, path: string[], query: Record<string, string> = { side: "unstaged" }, size = "wide"): Promise<void> {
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

function backend(more: Parameters<typeof fileDiff>[1] = {}): FakeBackend {
  const b = new FakeBackend();
  b.changes = ok({ unstaged: [{ path: "ws.txt", letter: "M", added: 2, removed: 2 }] });
  b.files.set("unstaged:ws.txt", fileDiff("ws.txt", { added: 2, removed: 2, ...more }));
  return b;
}

const meta = (): string => shell.text(shell.one("ui-page-meta"));
const menuKeys = (): string[] => (shell.one("ui-page-toolbar", { label: "File actions" }).props.items as { key: string }[]).map((i) => i.key);
// A side past what the backend reads (SIDE_MAX): the pair surely cannot be drawn.
const OVER = { tooLarge: true, a: { ref: "index" as const, path: "big.txt", size: 300_000 }, b: { ref: "worktree" as const, path: "big.txt", size: 2_300_000 } };

describe("a whitespace option chosen in the Git tab", () => {
  it("is drawn at once by the diff, its counts said to be read again, then git's in their place", async () => {
    const b = backend();
    let release: () => void = () => undefined;
    const gate = new Promise<void>((resolve) => { release = resolve; });
    const handlers = b.handlers();
    const file = handlers.file as (args: Record<string, unknown>) => unknown;
    // Git's answer under the new option waits for the test.
    handlers.file = async (args) => {
      if (args.whitespace !== "ignore-change") return file(args);
      await gate;
      return { ...(file(args) as object), added: 1, removed: 1 };
    };
    shell = new FakeShell(handlers);
    shell.install();
    vi.resetModules();
    await import("../views/tab.ts");
    shell.init(["ws.txt"], "wide", { side: "unstaged" });
    await shell.settle();
    const diff = shell.one("ui-diff");
    expect(meta()).toContain("+2");
    shell.holdCalls();
    await act(shell.one("ui-select", { label: "Whitespace" }), "change", { value: "ignore-change" });
    // Before git answers: the same diff under the new option, and no count of the option before.
    expect(shell.one("ui-diff")).toBe(diff);
    expect(diff.props.whitespace).toBe("ignore-change");
    expect(shell.one("ui-select", { label: "Whitespace" }).props.value).toBe("ignore-change");
    expect(meta()).toBe("Counting the changes…");
    release();
    await vi.waitFor(() => expect(meta()).toContain("+1"));
    expect(meta()).toContain("−1");
    expect(meta()).not.toContain("Counting");
    expect(shell.one("ui-diff")).toBe(diff);
  });

  it("draws the page again when a header that had no counts gets some", async () => {
    const b = backend({ added: 0, removed: 0 });
    await startTab(b, ["ws.txt"]);
    expect(shell.all("ui-page-meta")).toEqual([]);
    b.files.set("unstaged:ws.txt", fileDiff("ws.txt", { added: 4, removed: 0 }));
    await act(shell.one("ui-select", { label: "Whitespace" }), "change", { value: "ignore-cr-at-eol" });
    expect(meta()).toBe("+4");
    expect(shell.one("ui-diff").props.whitespace).toBe("ignore-cr-at-eol");
  });

  it("draws the page again when the new option leaves no change", async () => {
    const b = backend();
    await startTab(b, ["ws.txt"]);
    b.files.set("unstaged:ws.txt", fileDiff("ws.txt", { noChange: true }));
    await act(shell.one("ui-select", { label: "Whitespace" }), "change", { value: "ignore-all" });
    expect(shell.all("ui-diff")).toEqual([]);
    expect(shell.text()).toContain("nothing is left once whitespace is ignored (Ignore all whitespace)");
  });

  it("says a failed read in a toast and in place of the diff", async () => {
    const b = backend();
    await startTab(b, ["ws.txt"]);
    b.files.delete("unstaged:ws.txt");
    await act(shell.one("ui-select", { label: "Whitespace" }), "change", { value: "ignore-all" });
    expect(shell.told("danger")[0]).toContain("Could not read the diff of ws.txt");
    expect(shell.all("ui-diff")).toEqual([]);
  });
});

describe("a diff past what ui-diff draws", () => {
  it("counts both sides' sizes, a side that is not there as nothing", () => {
    const sized = (a: number | null, b: number | null) => ({ maxDiffKB: 512, a: { size: a }, b: { size: b } });
    expect([pairSize(sized(null, 5)), pairSize(sized(7, null))]).toEqual([5, 7]);
    expect(overDrawn(sized(DRAWN_MAX, 0))).toBe(false);
    expect(overDrawn(sized(SIDE_MAX + 1, null))).toBe(true);
    expect(overDrawn(sized(null, SIDE_MAX + 1))).toBe(true);
  });

  it("lets the shell try a pair over its limit in bytes, which may hold fewer UTF-16 units", () => {
    // Bytes are not the shell's units: 3 bytes of UTF-8 can be one unit, so only a pair over 3 times the limit surely fails.
    const pair = { maxDiffKB: 512, a: { size: SIDE_MAX }, b: { size: SIDE_MAX } };
    expect(pairSize(pair)).toBeGreaterThan(DRAWN_MAX);
    expect([overDrawn(pair), heldBack({ ...pair, tooLarge: true }, true), heldBack({ ...pair, tooLarge: true }, false)]).toEqual([false, false, true]);
  });

  it("says why in the Git tab and offers Open in editor, not Load the diff", async () => {
    await startTab(backend(OVER), ["ws.txt"]);
    expect(shell.text()).toContain("ws.txt cannot be compared here: its two sides are 2.48");
    expect(shell.text()).toContain("a diff is drawn for 2 MB at most");
    expect(shell.all("ui-button").filter((n) => shell.textOf(n) === "Load the diff")).toEqual([]);
    expect(shell.byText("ui-link", "Open in editor").props.href).toBe(editorHref("ws.txt"));
  });

  it("offers no editor for a file the change deletes", async () => {
    await startTab(backend({ ...OVER, b: { ref: "empty", path: "ws.txt", size: 0 }, a: { ref: "index", path: "ws.txt", size: DRAWN_MAX + 1 } }), ["ws.txt"]);
    expect(shell.text()).toContain("cannot be compared here");
    expect(shell.all("ui-link").filter((n) => shell.textOf(n) === "Open in editor")).toEqual([]);
  });

  it("says so even when the setting lets the file through, and after Load the diff", async () => {
    await startTab(backend({ ...OVER, tooLarge: false }), ["ws.txt"]);
    expect(shell.text()).toContain("ws.txt cannot be compared here");
    expect(shell.all("ui-diff")).toEqual([]);
    // Loaded anyway while it could be drawn, then grown past it: the note, not a diff that cannot draw.
    const b = backend({ tooLarge: true });
    await startTab(b, ["ws.txt"]);
    await act(shell.byText("ui-button", "Load the diff"), "press");
    b.files.set("unstaged:ws.txt", fileDiff("ws.txt", { added: 2, removed: 2, ...OVER }));
    await act(shell.one("ui-page-toolbar", { label: "File actions" }), "press", { key: "refresh" });
    expect(shell.text()).toContain("ws.txt cannot be compared here");
    expect(shell.all("ui-diff")).toEqual([]);
  });

  it("keeps Load the diff while the pair can be drawn", async () => {
    await startTab(backend({ tooLarge: true }), ["ws.txt"]);
    await act(shell.byText("ui-button", "Load the diff"), "press");
    expect(shell.all("ui-diff")).toHaveLength(1);
  });

  it("says why on the Review screen, with Open in editor", async () => {
    const big = { tooLarge: true, a: { ref: "commit", commit: "a".repeat(40), path: "big.txt", size: 300_000 }, b: { ref: "worktree", path: "big.txt", size: 2_300_000 } };
    const { shell: s } = await startScreen([rowOf("big.txt")], { handlers: { "review.file": (args) => ({ ...sidesOf(String(args.path), big), whitespace: "all" }) } });
    expect(s.text()).toContain("big.txt cannot be compared here");
    expect(s.all("ui-button").filter((n) => s.textOf(n) === "Load the diff")).toEqual([]);
    expect(s.byText("ui-link", "Open in editor").props.href).toBe(editorHref("big.txt"));
  });
});

describe("the Git tab's file header at compact size", () => {
  it("draws Unified, with the layouts and the whitespace options in the ⋯ menu and no layout or whitespace control", async () => {
    await startTab(backend(), ["ws.txt"], { side: "unstaged" }, "compact");
    expect(shell.one("ui-diff").props.layout).toBe("inline");
    expect([shell.all("ui-segmented", { label: "Layout" }), shell.all("ui-select", { label: "Whitespace" })]).toEqual([[], []]);
    expect(menuKeys()).toEqual(["editor", "blame", "refresh", "layout:inline", "layout:split", "ws:all", "ws:ignore-change", "ws:ignore-all", "ws:ignore-cr-at-eol"]);
    const items = shell.one("ui-page-toolbar", { label: "File actions" }).props.items as { key: string; label: string; pressed?: boolean; show?: string }[];
    expect(items.find((i) => i.key === "ws:all")).toMatchObject({ label: "Whitespace: Show all", pressed: true, show: "menu" });
    await act(shell.one("ui-page-toolbar", { label: "File actions" }), "press", { key: "ws:ignore-all" });
    expect(shell.one("ui-diff").props.whitespace).toBe("ignore-all");
    const pressed = (shell.one("ui-page-toolbar", { label: "File actions" }).props.items as { key: string; pressed?: boolean }[]).filter((i) => i.pressed === true).map((i) => i.key);
    expect(pressed).toEqual(["layout:inline", "ws:ignore-all"]);
  });

  it("shows Split picked in the ⋯ menu on the same diff, and keeps it at compact size only", async () => {
    await startTab(backend(), ["ws.txt"], { side: "unstaged" }, "compact");
    const diff = shell.one("ui-diff");
    const pressed = (): string[] => (shell.one("ui-page-toolbar", { label: "File actions" }).props.items as { key: string; pressed?: boolean }[]).filter((i) => i.pressed === true).map((i) => i.key);
    expect(pressed()).toEqual(["layout:inline", "ws:all"]);
    await act(shell.one("ui-page-toolbar", { label: "File actions" }), "press", { key: "layout:split" });
    expect([shell.one("ui-diff"), diff.props.layout, pressed()]).toEqual([diff, "split", ["layout:split", "ws:all"]]);
    // Another file at compact size: still Split.
    shell.init(["ws.txt"], "compact", { side: "unstaged" });
    await shell.settle();
    expect(shell.one("ui-diff").props.layout).toBe("split");
    // Wider, the width's default: a pick made for a narrow view is not one for a wide one.
    shell.init(["ws.txt"], "regular", { side: "unstaged" });
    await shell.settle();
    expect(shell.one("ui-diff").props.layout).toBe("split");
    await act(shell.one("ui-segmented", { label: "Layout" }), "change", { value: "inline" });
    shell.init(["ws.txt"], "compact", { side: "unstaged" });
    await shell.settle();
    expect([shell.one("ui-diff").props.layout, pressed()]).toEqual(["split", ["layout:split", "ws:all"]]);
    await act(shell.one("ui-page-toolbar", { label: "File actions" }), "press", { key: "layout:inline" });
    expect(shell.one("ui-diff").props.layout).toBe("inline");
  });

  it("is split at regular size until Unified is picked", async () => {
    await startTab(backend(), ["ws.txt"], { side: "unstaged" }, "regular");
    expect(shell.one("ui-diff").props.layout).toBe("split");
    await act(shell.one("ui-segmented", { label: "Layout" }), "change", { value: "inline" });
    expect(shell.one("ui-diff").props.layout).toBe("inline");
  });

  it("keeps a Split picked wider for when the view widens again", async () => {
    await startTab(backend(), ["ws.txt"]);
    await act(shell.one("ui-segmented", { label: "Layout" }), "change", { value: "split" });
    shell.init(["ws.txt"], "compact", { side: "unstaged" });
    await shell.settle();
    expect(shell.one("ui-diff").props.layout).toBe("inline");
    expect(menuKeys()).toContain("ws:all");
    shell.init(["ws.txt"], "wide", { side: "unstaged" });
    await shell.settle();
    expect(shell.one("ui-diff").props.layout).toBe("split");
    expect(menuKeys()).not.toContain("ws:all");
    // Wide to regular stays out of compact: the same diff, its layout told again.
    const diff = shell.one("ui-diff");
    shell.init(["ws.txt"], "regular", { side: "unstaged" });
    await shell.settle();
    expect([shell.one("ui-diff"), diff.props.layout]).toEqual([diff, "split"]);
  });
});
