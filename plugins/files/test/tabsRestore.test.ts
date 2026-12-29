// The open tabs across a reload (views/openFiles.ts, tabsStore.ts), run in the tab view against the
// stand-in shell: what is written to the view's store, what comes back, per root, and that a store
// that cannot be read loses nothing of what it holds.

import { afterEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { MAX_ROOTS, MAX_TABS, TABS_KEY, keptValue, readKept, withRoot, type KeptRoots } from "../views/tabsStore.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

/** Each root's files: the main checkout's and the worktree `fix-x`'s. */
const FILES: Record<string, string[]> = { "": ["a.txt", "b.txt", "c.txt"], "fix-x": ["a.txt", "wt.txt"] };
const filesOf = (folder: unknown) => FILES[typeof folder === "string" ? folder : ""] ?? [];

/** While set, the store fails to read the tabs. */
let down = false;
class Shell extends FakeShell {
  protected override onMessage(message: Parameters<FakeShell["onMessage"]>[0]): boolean {
    const m = message as unknown as { t: string; id: number; keys?: string[] };
    if (m.t !== "state-get" || !down || m.keys?.includes(TABS_KEY) === false) return super.onMessage(message);
    this.post({ t: "result", id: m.id, ok: false, error: { code: "error", message: "the store is not there" } });
    return true;
  }
}

let shell: Shell;
const kept = (root: string, paths: string[], current: string | null = null) => ({ root, paths, current });
const init = (worktree: string | null, path: string[] = []) => ({
  t: "init", api: 1, slot: "shell.tab", context: { tab: "files", path, query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular", worktree,
});

/** Lets the view's chain of reads, checks and writes run out. */
async function settled(): Promise<void> {
  for (let i = 0; i < 4; i++) await shell.settle();
}

/** Starts the view at the root `worktree`, `store` in its store and `path` in the address; `locked.txt` cannot be asked about. */
async function start(store?: unknown, path: string[] = [], worktree: string | null = null): Promise<void> {
  shell = new Shell({
    "tree.list": ({ folder }) => ({ path: "", entries: filesOf(folder).map((name) => ({ name, dir: false, size: 1 })) }),
    "file.info": ({ path: asked, folder }) => {
      if (filesOf(folder).includes(String(asked))) return { path: asked, size: 1, binary: false, tooLarge: false, maxOpenMB: 8 };
      return Promise.reject(new Error(asked === "locked.txt" ? "locked.txt: refused by the Papote sandbox or the system" : `file not found: ${String(asked)}`));
    },
  });
  if (store !== undefined) shell.state.set(TABS_KEY, store);
  shell.install();
  vi.spyOn(console, "warn").mockImplementation(() => {});
  vi.resetModules();
  await import("../views/tab.ts");
  shell.post(init(worktree, path));
  await settled();
}

async function open(path: string): Promise<void> {
  shell.post({ t: "context", context: { tab: "files", path: [path], query: {} } });
  await settled();
}

const strip = () => shell.all("ui-tabs").find((n) => n.props.label === strings("en").t("tabsLabel"));
const tabs = () => (strip()?.children ?? []).map((id) => shell.nodes.get(id)?.props.key);
const current = () => (strip()?.children ?? []).map((id) => shell.nodes.get(id)).find((n) => n?.props.current === true)?.props.key ?? null;
const stored = () => shell.state.get(TABS_KEY);
const sent = (t: string) => shell.messages.filter((m) => (m as { t?: string }).t === t);

afterEach(async () => {
  down = false;
  shell.post({ t: "dispose" });
  await shell.settle();
  vi.restoreAllMocks();
  expect(shell.refused).toEqual([]);
});

describe("the open tabs across a reload", () => {
  it("writes the tabs of the root shown, in order, with the current file, as they change", async () => {
    await start();
    expect(stored()).toBeUndefined();
    await open("a.txt");
    await open("b.txt");
    expect(stored()).toEqual({ roots: [kept("", ["a.txt", "b.txt"], "b.txt")] });
    shell.event(strip()!, "reorder", { key: "b.txt", to: 0 });
    await settled();
    expect(stored()).toEqual({ roots: [kept("", ["b.txt", "a.txt"], "b.txt")] });
    shell.event(strip()!, "close", { key: "b.txt" });
    await settled();
    shell.event(strip()!, "close", { key: "a.txt" });
    await settled();
    // No tab left: the root is no longer kept.
    expect(stored()).toEqual({ roots: [] });
  });

  it("brings them back in order, the file in the address current", async () => {
    await start({ roots: [kept("", ["a.txt", "b.txt", "c.txt"], "a.txt")] }, ["c.txt"]);
    expect([tabs(), current()]).toEqual([["a.txt", "b.txt", "c.txt"], "c.txt"]);
    expect(sent("navigate")).toEqual([]);
  });

  it("shows the last current file when the address names none, and adds a file the address names to them", async () => {
    await start({ roots: [kept("", ["a.txt", "b.txt"], "a.txt")] });
    expect(tabs()).toEqual(["a.txt", "b.txt"]);
    expect(sent("navigate")).toEqual([{ t: "navigate", path: ["a.txt"], query: {}, replace: true }]);
    await open("c.txt");
    expect([tabs(), current()]).toEqual([["a.txt", "c.txt", "b.txt"], "c.txt"]);
  });

  it("drops quietly the files gone since, keeps one that could not be asked about (a failed look is not a file gone), and writes what is left", async () => {
    await start({ roots: [kept("", ["a.txt", "gone.txt", "locked.txt", "b.txt", "old.txt"], "gone.txt")] });
    expect(tabs()).toEqual(["a.txt", "locked.txt", "b.txt"]);
    expect([sent("navigate"), sent("toast")]).toEqual([[], []]);
    expect(stored()).toEqual({ roots: [kept("", ["a.txt", "locked.txt", "b.txt"])] });
  });

  it("writes nothing over the store while it cannot be read, and merges once it can", async () => {
    const before = { roots: [kept("", ["a.txt", "b.txt"], "b.txt")] };
    down = true;
    await start(before);
    expect(tabs()).toEqual([]);
    await open("c.txt");
    // The read failed again before this write: the kept tabs are untouched.
    expect([tabs(), stored()]).toEqual([["c.txt"], before]);
    down = false;
    await open("a.txt");
    // Read at last: the kept tabs come back before those opened meanwhile, and all are written.
    expect([tabs(), current()]).toEqual([["a.txt", "b.txt", "c.txt"], "a.txt"]);
    expect(stored()).toEqual({ roots: [kept("", ["a.txt", "b.txt", "c.txt"], "a.txt")] });
  });

  it("keeps each root's tabs apart: a worktree's come back at the worktree, the main checkout's stay kept", async () => {
    await start({ roots: [kept("", ["b.txt"], "b.txt"), kept("fix-x", ["wt.txt", "c.txt"], "wt.txt")] }, [], "fix-x");
    // Checked against the worktree's files: `c.txt` is the main checkout's alone.
    expect(tabs()).toEqual(["wt.txt"]);
    expect(stored()).toEqual({ roots: [kept("fix-x", ["wt.txt"], "wt.txt"), kept("", ["b.txt"], "b.txt")] });
    // Back at the main checkout: its kept tab shows, checked against its own files.
    shell.post(init(null));
    await settled();
    await settled();
    expect([tabs(), current()]).toEqual([["b.txt"], "b.txt"]);
  });
});

describe("the tabs' store value", () => {
  it("is read leniently: only roots with paths, no path twice, no text a reply was sent, a current among them", () => {
    const odd = [{ root: 3, paths: ["x"] }, { root: "w", paths: "x" }, kept("", ["dup"]), kept("w", []), null];
    const read = readKept({ roots: [kept("", ["a", "a", "", "/sent/0123.md", "b"], "zzz"), ...odd] });
    expect([...read]).toEqual([["", { paths: ["a", "b"], current: null }]]);
    expect([...readKept(undefined), ...readKept({ roots: "x" })]).toEqual([]);
  });

  it("caps the tabs and the roots, the root written last first, and drops the oldest roots when too long", () => {
    let all: KeptRoots = new Map([["old", { paths: ["o"], current: "o" }]]);
    all = withRoot(all, "", { paths: Array.from({ length: MAX_TABS + 5 }, (_, i) => `f${String(i)}`), current: "f0" });
    expect(keptValue(all).roots.map((r) => [r.root, r.paths.length, r.current])).toEqual([["", MAX_TABS, "f0"], ["old", 1, "o"]]);
    expect([...withRoot(all, "old", { paths: [], current: null }).keys()]).toEqual([""]);
    const many = new Map(Array.from({ length: MAX_ROOTS + 3 }, (_, i) => [`r${String(i)}`, { paths: ["p"], current: null }]));
    expect(keptValue(many).roots).toHaveLength(MAX_ROOTS);
    const long = new Map(Array.from({ length: 4 }, (_, i) => [`r${String(i)}`, { paths: Array.from({ length: MAX_TABS }, (_, j) => `${"d/".repeat(60)}${String(j)}`), current: null }]));
    expect(keptValue(long).roots.map((r) => r.root)).toEqual(["r0", "r1"]);
    expect(JSON.stringify(keptValue(long)).length).toBeLessThanOrEqual(12_000);
  });
});
