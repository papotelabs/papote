// Folded files in the Review screen (views/reviewFolded.ts, reviewDiff.ts): the tree's badge, the note
// in place of the diff with its reason, Load diff, the link to the rules, marking without loading, and
// the rename's `from` sent when the diff is read.

import { describe, expect, it, vi } from "vitest";
import { FakeShell, preload } from "./fakeShell.ts";
import { NO_MODS, act, fileCalls, marks, rowOf, shown, startScreen, texts } from "./reviewScreenFixtures.ts";

await preload(() => import("../views/tab.ts"));

const keyOf = (path: string): string => `file:unstaged:${path}`;
const FILES = [
  rowOf("a.ts"),
  rowOf("b-big.ts", "unreviewed", { folded: { reason: "large" } }),
  rowOf("c-Cargo.lock", "unreviewed", { folded: { reason: "pattern", pattern: "**/*.lock" } }),
  rowOf("d-moved.ts", "unreviewed", { letter: "R100", from: "old.ts", folded: { reason: "rename" } }),
  rowOf("e-edited.ts", "unreviewed", { letter: "R90", from: "older.ts" }),
];
const open = (shell: FakeShell, path: string): Promise<void> => act(shell, shell.one("ui-tree"), "activate", { key: keyOf(path) });
const readPaths = (backend: Parameters<typeof fileCalls>[0]): string[] => fileCalls(backend).map((c) => String(c.path));

describe("the badge", () => {
  it("shows on the folded rows only", async () => {
    const { shell } = await startScreen(FILES);
    expect(shell.all("ui-badge").filter((b) => shell.textOf(b) === "folded")).toHaveLength(3);
  });

  it("is absent when no row is folded", async () => {
    const { shell } = await startScreen([rowOf("a.ts"), rowOf("b.ts")]);
    expect(shell.all("ui-badge").filter((b) => shell.textOf(b) === "folded")).toEqual([]);
  });
});

describe("opening a folded file", () => {
  it("reads nothing and says why, for each reason", async () => {
    const { shell, backend } = await startScreen(FILES);
    expect(readPaths(backend)).toEqual(["a.ts"]);
    await open(shell, "b-big.ts");
    expect(shown(shell)).toBe("b-big.ts");
    expect(texts(shell)).toContain("Too large to show at once (above Largest diff shown)");
    await open(shell, "c-Cargo.lock");
    expect(texts(shell)).toContain("Matches the pattern “**/*.lock” in the Git plugin's settings");
    await open(shell, "d-moved.ts");
    expect(texts(shell)).toContain("Renamed without changes");
    expect(shell.all("ui-diff")).toEqual([]);
    expect(readPaths(backend)).toEqual(["a.ts"]);
  });

  it("opens the Git plugin's settings from Change folding rules", async () => {
    const { shell } = await startScreen(FILES);
    await open(shell, "c-Cargo.lock");
    expect(shell.byText("ui-link", "Change folding rules").props.href).toBe("papote:settings/plugins/plugin/git#setting-reviewFold");
  });

  it("folds on Next and Previous too, and reads a file that is not folded", async () => {
    const { shell, backend } = await startScreen(FILES);
    await act(shell, shell.one("ui-icon-button", { label: "Next file" }), "press");
    expect(shown(shell)).toBe("b-big.ts");
    expect(texts(shell)).toContain("Too large to show at once (above Largest diff shown)");
    await act(shell, shell.one("ui-icon-button", { label: "Previous file" }), "press");
    expect(shown(shell)).toBe("a.ts");
    expect(readPaths(backend)).toEqual(["a.ts", "a.ts"]);
  });
});

describe("Load diff", () => {
  it("reads the file once and draws its diff", async () => {
    const { shell, backend } = await startScreen(FILES);
    await open(shell, "b-big.ts");
    await act(shell, shell.byText("ui-button", "Load diff"), "press");
    await vi.waitFor(() => expect(shell.all("ui-diff")).toHaveLength(1));
    expect(readPaths(backend)).toEqual(["a.ts", "b-big.ts"]);
    expect(shell.all("ui-button").filter((b) => shell.textOf(b) === "Load diff")).toEqual([]);
  });

  it("folds the file again when the screen comes back to it", async () => {
    const { shell } = await startScreen(FILES);
    await open(shell, "b-big.ts");
    await act(shell, shell.byText("ui-button", "Load diff"), "press");
    await open(shell, "a.ts");
    await open(shell, "b-big.ts");
    expect(texts(shell)).toContain("Too large to show at once (above Largest diff shown)");
  });

  it("sends the renamed file's `from`", async () => {
    const { shell, backend } = await startScreen(FILES);
    await open(shell, "d-moved.ts");
    await act(shell, shell.byText("ui-button", "Load diff"), "press");
    await open(shell, "e-edited.ts");
    const calls = fileCalls(backend).filter((c) => c.path !== "a.ts");
    expect(calls.map((c) => [c.path, c.from])).toEqual([["d-moved.ts", "old.ts"], ["e-edited.ts", "older.ts"]]);
  });
});

describe("marking a folded file viewed", () => {
  it("works from the Viewed switch without loading it", async () => {
    const { shell, backend } = await startScreen(FILES);
    await open(shell, "c-Cargo.lock");
    await act(shell, shell.one("ui-switch", { label: "Viewed" }), "change", { checked: true });
    await vi.waitFor(() => expect(marks(backend).map((m) => m.path)).toEqual(["c-Cargo.lock"]));
    expect(readPaths(backend)).not.toContain("c-Cargo.lock");
  });

  it("works with v, and moving on to a folded file reads nothing", async () => {
    const { shell, backend } = await startScreen(FILES);
    await open(shell, "a.ts");
    shell.event(shell.one("ui-tree"), "key", { name: "v", mods: NO_MODS });
    await shell.settle();
    await vi.waitFor(() => expect(shown(shell)).toBe("b-big.ts"));
    shell.event(shell.one("ui-tree"), "key", { name: "v", mods: NO_MODS });
    await shell.settle();
    await vi.waitFor(() => expect(marks(backend).map((m) => m.path)).toEqual(["a.ts", "b-big.ts"]));
    expect(readPaths(backend)).not.toContain("b-big.ts");
  });
});
