// What the Files tab keeps across the end of its worker (views/kept.ts, restoreKept.ts): set as the
// person would, the view disposed, a new one started on the same kept values, and it is drawn as
// it was left: the side shown, the Search side's query and options (run again), the tree's open
// folders and selected row per root, the path dialog half typed, each Markdown file's mode, each
// file's place, the Back trail; the splitter, the tree, an image and a PDF carry their `keep`.

import { afterEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");
let shell: FakeShell;

/** The files and folders of each root: the main checkout's, and the worktree `fix-x`'s. */
const TREE: Record<string, Record<string, string[]>> = {
  "": { "": ["src/", "a.md", "b.txt"], src: ["lib/", "main.rs"], "src/lib": ["x.rs"] },
  "fix-x": { "": ["wt.txt"] },
};
const rootOf = (folder: unknown) => TREE[typeof folder === "string" ? folder : ""] ?? {};

const handlers = (): Record<string, Handler> => ({
  "tree.list": ({ path, folder }) => {
    const names = rootOf(folder)[String(path)];
    if (names === undefined) throw new Error(`file not found: ${String(path)}`);
    return { path, entries: names.map((n) => ({ name: n.replace(/\/$/, ""), dir: n.endsWith("/"), size: 1 })) };
  },
  "file.info": ({ path, folder }) => {
    const p = String(path);
    const cut = p.lastIndexOf("/");
    const names = rootOf(folder)[cut < 0 ? "" : p.slice(0, cut)] ?? [];
    const name = p.slice(cut + 1);
    if (names.includes(`${name}/`)) return { path, dir: true };
    if (!names.includes(name)) throw new Error(`file not found: ${p}`);
    return { path, size: 12, binary: false, tooLarge: false, maxOpenMB: 8 };
  },
  "editor.open": () => ({ version: "v1", size: 12, lines: 300, eol: "\n", encoding: "utf-8", mode: "buffer", text: "# A\n\ntext\n" }),
  "file.read": () => ({ text: "# A\n\ntext\n", version: "v1" }),
  "search.run": () => ({ files: [{ path: "src/main.rs", count: 1 }], matches: 1 }),
});

const init = (worktree: string | null = null, path: string[] = []) => ({
  t: "init", api: 1, slot: "shell.tab", context: { tab: "files", path, query: {} }, theme: { mode: "light", tokens: {} }, locale: "en", size: "regular", worktree,
});

/** Lets the view's chains of calls, reads and writes run out. */
async function settled(): Promise<void> {
  for (let i = 0; i < 4; i++) await shell.settle();
}

/**
 * A new view on a new shell whose store holds `kept` (what the last view left), at the root
 * `worktree`; `unsaved`: the documents the shell holds with unsaved edits.
 */
async function start(kept: Map<string, unknown> = new Map(), worktree: string | null = null, path: string[] = [], unsaved: { doc: string; loaded: boolean }[] = []): Promise<void> {
  shell = new FakeShell(handlers());
  for (const [k, v] of kept) shell.kept.set(k, v);
  shell.unsavedDocs = unsaved;
  shell.install();
  vi.spyOn(console, "warn").mockImplementation(() => {});
  vi.resetModules();
  await import("../views/tab.ts");
  shell.post(init(worktree, path));
  await settled();
}

/** The view ends (its tab left): what waits is written. Answers what the store then holds. */
async function stop(): Promise<Map<string, unknown>> {
  shell.post({ t: "dispose" });
  await settled();
  expect(shell.refused).toEqual([]);
  return new Map(shell.kept);
}

/** The store holds what `check` expects: typed text is written once the typing pauses, not at once. */
const written = (check: () => void) => vi.waitFor(check, { timeout: 3000 });

async function on(node: Parameters<FakeShell["event"]>[0], name: string, payload: unknown = {}): Promise<void> {
  shell.event(node, name, payload);
  await settled();
}

const sideTabs = () => shell.find("ui-tabs", (n) => n.props.label === s.t("sideLabel"));
const sideShown = () => shell.all("ui-tab").find((n) => (n.props.key === "explorer" || n.props.key === "search") && n.props.current === true)?.props.key;
const tree = () => shell.find("ui-tree", (n) => n.props.label === s.t("treeLabel"));
const searchField = () => shell.find("ui-text-field", (n) => n.props.label === s.t("searchLabel"));
const dialog = () => shell.find("ui-form-dialog");
const pathField = () => shell.find("ui-text-field", (n) => n.props.label === s.t("pathLabel"));

afterEach(async () => {
  shell.post({ t: "dispose" });
  await shell.settle();
  vi.restoreAllMocks();
});

describe("the Files tab after its worker ended", () => {
  it("shows the side it was left on, and the splitter and the tree carry their keep", async () => {
    await start();
    expect(sideShown()).toBe("explorer");
    expect(shell.one("ui-splitter").props.keep).toBe("split");
    expect(tree().props.keep).toBe("tree:");
    await on(sideTabs(), "select", { key: "search" });
    const kept = await stop();
    expect(kept.get("files.side")).toBe("search");
    await start(kept);
    expect(sideShown()).toBe("search");
    // The Explorer was never drawn first: its tree is not in the page.
    expect(shell.all("ui-tree").filter((n) => n.props.label === s.t("treeLabel"))).toEqual([]);
  });

  it("brings the search query and Match case back, and runs the search again", async () => {
    await start();
    await on(sideTabs(), "select", { key: "search" });
    await on(searchField(), "submit", { value: "main" });
    await on(shell.find("ui-toolbar", (n) => n.props.label === s.t("searchOptions")), "press", { key: "case" });
    const kept = await stop();
    await start(kept);
    expect(searchField().props.value).toBe("main");
    expect(shell.calls.filter((c) => c.handler === "search.run").map((c) => c.args)).toEqual([{ query: "main", regex: false, caseSensitive: true }]);
  });

  it("opens the folders it had open again, with the row selected, each root its own", async () => {
    await start();
    await on(tree(), "toggle", { key: "src", expanded: true });
    await on(tree(), "toggle", { key: "src/lib", expanded: true });
    shell.select(tree(), "src/main.rs", "key");
    await settled();
    const kept = await stop();
    expect(kept.get("files.tree.open")).toEqual([["", { open: ["src", "src/lib"], selected: "src/main.rs" }]]);
    await start(kept);
    expect(shell.rows(tree())).toEqual(["src", "lib", "x.rs", "main.rs", "a.md", "b.txt"]);
    expect(tree().props.selected).toEqual(["src/main.rs"]);
    // The worktree has none of them.
    await stop();
    await start(kept, "fix-x");
    expect(shell.rows(tree())).toEqual(["wt.txt"]);
  });

  it("leaves closed, silently, a folder gone since", async () => {
    await start(new Map([["files.tree.open", [["", { open: ["src", "gone", "src/lib"] }]]]]));
    expect(shell.rows(tree())).toEqual(["src", "lib", "x.rs", "main.rs", "a.md", "b.txt"]);
    expect(shell.sent("toast")).toEqual([]);
  });

  it("opens the New file dialog again with its path half typed; a cancel forgets it", async () => {
    await start();
    shell.viewEvent("action", { action: "new-file" });
    await settled();
    await on(pathField(), "input", { value: "src/ne" });
    await written(() => { expect(shell.kept.get("files.pathDialog")).toEqual({ kind: "new-file", root: "", subject: "", value: "src/ne" }); });
    const kept = await stop();
    expect(kept.get("files.pathDialog")).toEqual({ kind: "new-file", root: "", subject: "", value: "src/ne" });
    await start(kept);
    expect([dialog().props.open, dialog().props.title, pathField().props.value]).toEqual([true, s.t("newFileTitle"), "src/ne"]);
    await on(dialog(), "close");
    expect(shell.kept.has("files.pathDialog")).toBe(false);
  });

  it("does not open again a Rename of an entry gone since, nor another root's dialog", async () => {
    await start(new Map([["files.pathDialog", { kind: "rename", root: "", subject: "gone.txt", value: "x.txt" }]]));
    expect(dialog().props.open).toBe(false);
    expect(shell.kept.has("files.pathDialog")).toBe(false);
    await stop();
    await start(new Map([["files.pathDialog", { kind: "rename", root: "fix-x", subject: "wt.txt", value: "y.txt" }]]));
    expect(dialog().props.open).toBe(false);
    await stop();
    await start(new Map([["files.pathDialog", { kind: "rename", root: "", subject: "b.txt", value: "c.txt" }]]));
    expect([dialog().props.open, pathField().props.value]).toEqual([true, "c.txt"]);
  });

  it("shows a Markdown file in the mode it was left in", async () => {
    await start(new Map(), null, ["a.md"]);
    expect(shell.all("ui-markdown")).toHaveLength(1);
    await on(shell.find("ui-segmented"), "change", { value: "text" });
    const kept = await stop();
    expect(kept.get("files.modes")).toEqual([[":a.md", "text"]]);
    await start(kept, null, ["a.md"]);
    expect([shell.all("ui-markdown").length, shell.all("ui-code-editor").length]).toEqual([0, 1]);
  });

  it("brings a clean file back to its place and its selection", async () => {
    await start(new Map(), null, ["b.txt"]);
    const editor = () => shell.find("ui-code-editor");
    await on(editor(), "ready", { version: "v1", mode: "buffer", lines: 300, eol: "\n", encoding: "utf-8" });
    await on(editor(), "scroll", { first: 110, last: 130, top: 7 });
    await on(editor(), "selection", { anchor: { line: 3, col: 2 }, head: { line: 3, col: 5 }, lines: 1, chars: 3 });
    const kept = await stop();
    expect(kept.get("files.places")).toEqual([[":b.txt", { first: 110, top: 7, anchor: { line: 3, col: 2 }, head: { line: 3, col: 5 } }]]);
    await start(kept, null, ["b.txt"]);
    await on(editor(), "ready", { version: "v1", mode: "buffer", lines: 300, eol: "\n", encoding: "utf-8" });
    const commands = shell.sent("command").filter((m) => m.node === editor().id).map((m) => m.name);
    expect(commands).toEqual(["reveal", "select"]);
  });

  it("brings an unsaved file back to its place when the shell kept its text alone, not when it still holds its document", async () => {
    const places = new Map<string, unknown>([["files.places", [[":b.txt", { first: 110, top: 7, anchor: { line: 3, col: 2 }, head: { line: 3, col: 5 } }]]]]);
    const editor = () => shell.find("ui-code-editor");
    const ready = { version: "v1", mode: "buffer", lines: 300, eol: "\n", encoding: "utf-8" };
    const commands = () => shell.sent("command").filter((m) => m.node === editor().id).map((m) => m.name);
    // After a reload the shell has the text and no document of it: the new one opens at the top.
    await start(places, null, ["b.txt"], [{ doc: "b.txt", loaded: false }]);
    await on(editor(), "ready", ready);
    expect(commands()).toEqual(["reveal", "select"]);
    await stop();
    // A document the shell still holds (the tab was only left) comes with its own place.
    await start(places, null, ["b.txt"], [{ doc: "b.txt", loaded: true }]);
    await on(editor(), "ready", ready);
    expect(commands()).toEqual([]);
  });

  it("keeps the Back trail of the root it was walked in", async () => {
    await start(new Map(), null, ["b.txt"]);
    shell.post({ t: "context", context: { tab: "files", path: ["a.md"], query: {} } });
    await settled();
    await written(() => { expect(shell.kept.get("files.trail")).toMatchObject({ root: "", at: 1, places: [{ path: "b.txt" }, { path: "a.md" }] }); });
    const kept = await stop();
    expect(kept.get("files.trail")).toMatchObject({ root: "", at: 1, places: [{ path: "b.txt" }, { path: "a.md" }] });
    await start(kept, null, ["a.md"]);
    shell.viewEvent("action", { action: "go-back" });
    await settled();
    expect(shell.sent("navigate").at(-1)).toMatchObject({ path: ["b.txt"] });
  });
});
