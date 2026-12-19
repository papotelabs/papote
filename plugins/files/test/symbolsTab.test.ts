// The symbols and the places visited in the tab view (views/tab.ts), against the stand-in shell
// (fakeShell.ts): the Outline side lists the editor's `symbols` and follows its `selection`, a click
// moves the cursor; Ctrl T (and `#` in Ctrl P) asks `symbols.search` as the person types, drops the
// answer of text typed since, and opens the file at the symbol's line; Alt Left and Alt Right (and
// the editor's `history` event) walk back and forward through the places, across files.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";

const s = strings("en");

const SYMBOLS = {
  items: [
    {
      name: "A", kind: "class", range: { from: { line: 1, col: 0 }, to: { line: 6, col: 1 } }, selection: { from: { line: 1, col: 6 }, to: { line: 1, col: 7 } },
      children: [
        { name: "run", kind: "method", detail: "(): number", range: { from: { line: 2, col: 2 }, to: { line: 4, col: 3 } }, selection: { from: { line: 2, col: 2 }, to: { line: 2, col: 5 } } },
        { name: "stop", kind: "method", range: { from: { line: 5, col: 2 }, to: { line: 5, col: 11 } }, selection: { from: { line: 5, col: 2 }, to: { line: 5, col: 6 } } },
      ],
    },
    { name: "free", kind: "function", range: { from: { line: 8, col: 0 }, to: { line: 9, col: 1 } }, selection: { from: { line: 8, col: 9 }, to: { line: 8, col: 13 } } },
  ],
};

let shell: FakeShell;
/** Each `symbols.search` asked, and how long it takes to answer by query (ms). */
let searches: Record<string, unknown>[];
let searchDelay: Record<string, number>;

const HITS: Record<string, unknown[]> = {
  par: [
    { name: "parse", kind: "function", path: "src/b.ts", line: 12, col: 4, container: "Parser" },
    { name: "parent", kind: "property", path: "a.ts", line: 3 },
    { name: "", kind: "function", path: "a.ts", line: 1 },
    { name: "bad", kind: "weird", path: "a.ts", line: 1 },
  ],
  p: [{ name: "slow", kind: "function", path: "a.ts", line: 99 }],
};

beforeEach(async () => {
  searches = [];
  searchDelay = {};
  shell = new FakeShell({
    "tree.list": () => ({ path: "", entries: ["a.ts", "b.ts"].map((name) => ({ name, dir: false, size: 1 })) }),
    "file.info": ({ path }) => ({ path, size: 1, binary: false, tooLarge: false, maxOpenMB: 8 }),
    "editor.open": () => ({ version: "v1", size: 10, lines: 100, eol: "\n", encoding: "utf-8", mode: "buffer", text: "x" }),
    "symbols.search": (args) => {
      searches.push(args);
      const query = String(args.query);
      return new Promise((resolve) => setTimeout(() => resolve({ items: HITS[query] ?? [], ...(query === "par" ? { errors: [{ plugin: "x" }] } : {}) }), searchDelay[query] ?? 0));
    },
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  shell.init();
  await shell.settle();
});

afterEach(async () => {
  try {
    expect(shell.refused).toEqual([]);
  } finally {
    shell.post({ t: "dispose" });
    await shell.settle();
  }
});

async function open(path: string, query: Record<string, string> = {}): Promise<void> {
  shell.post({ t: "context", context: { tab: "files", path: path.split("/"), query } });
  await shell.settle();
}

const editor = () => shell.find("ui-code-editor");
async function on(name: string, payload: unknown): Promise<void> {
  shell.event(editor(), name, payload);
  await shell.settle();
}

const at = (line: number, col = 0) => ({ line, col });
const ready = { version: "v1", mode: "buffer", lines: 100, eol: "\n", encoding: "utf-8" };
const cursor = (line: number, col = 0) => on("selection", { anchor: at(line, col), head: at(line, col), lines: 1, chars: 0 });

/** Opens `path` and says it is ready. */
async function show(path: string): Promise<void> {
  await open(path);
  await on("ready", ready);
}

/** The `reveal`s the editor shown now got that put the cursor somewhere (`align: center`), in order. */
const placed = () => {
  const id = editor().id;
  return shell.messages
    .filter((m) => (m as { t?: string; node?: string; name?: string }).t === "command" && (m as { node?: string }).node === id && (m as { name?: string }).name === "reveal")
    .map((m) => (m as { args: Record<string, unknown> }).args)
    .filter((a) => a.align === "center");
};

const navigations = () =>
  shell.messages
    .filter((m) => (m as { t: string }).t === "navigate")
    .map((m) => {
      const { path, query } = m as { path?: string[]; query?: Record<string, string> };
      return { path, query };
    });

/** Does what the shell does after a `navigate`: hands the view the address it asked for. */
async function follow(): Promise<void> {
  const last = navigations().at(-1);
  if (last) await open((last.path ?? []).join("/"), last.query ?? {});
}

async function pass(ms: number, act: () => void = () => {}): Promise<void> {
  vi.useFakeTimers();
  try {
    act();
    await vi.advanceTimersByTimeAsync(ms);
  } finally {
    vi.useRealTimers();
  }
  await shell.settle();
}

describe("the Outline side", () => {
  const outlineTree = () => shell.find("ui-tree", (n) => n.props.label === s.t("outlineResults"));
  const header = () => shell.find("ui-page-header", (n) => n.props.title === s.t("outline"));

  async function showOutline(): Promise<void> {
    shell.event(shell.find("ui-tabs", (n) => n.props.label === s.t("sideLabel")), "select", { key: "outline" });
    await shell.settle();
  }

  it("sits after References in the side's tabs, saying what it is for until the editor gives symbols", async () => {
    const tabs = shell.find("ui-tabs", (n) => n.props.label === s.t("sideLabel")).children.map((id) => shell.nodes.get(id)?.props.key);
    expect(tabs).toEqual(["explorer", "search", "references", "outline"]);
    await showOutline();
    expect(outlineTree().props.count).toBe(0);
    expect(header().props.meta).toBe(s.t("outlineHint"));
  });

  it("lists the symbols as a tree, every node open, with their kind and detail", async () => {
    await show("a.ts");
    await on("symbols", SYMBOLS);
    await showOutline();
    expect(shell.rows(outlineTree())).toEqual(["A", "run", "stop", "free"]);
    expect(header().props.meta).toBe("4 symbols");
    const run = shell.all("ui-list-item").find((n) => n.props.label === "run");
    expect(run?.props).toMatchObject({ depth: 1, detail: "(): number", icon: "zap" });
    const a = shell.all("ui-list-item").find((n) => n.props.label === "A");
    expect(a?.props).toMatchObject({ depth: 0, expandable: true, expanded: true });
  });

  it("closes and opens a node, and keeps it closed when the symbols change", async () => {
    await show("a.ts");
    await on("symbols", SYMBOLS);
    await showOutline();
    shell.event(outlineTree(), "toggle", { key: "/A#1", index: 0, expanded: false });
    await shell.settle();
    expect(shell.rows(outlineTree())).toEqual(["A", "free"]);
    await on("symbols", SYMBOLS);
    expect(shell.rows(outlineTree())).toEqual(["A", "free"]);
  });

  it("selects the symbol the cursor is in, and scrolls to it", async () => {
    await show("a.ts");
    await on("symbols", SYMBOLS);
    await showOutline();
    await cursor(3, 6);
    expect(outlineTree().props.selected).toEqual(["/A#1/run#1"]);
    expect(outlineTree().props.scrollTo).toMatchObject({ index: 1 });
    await cursor(8, 12);
    expect(outlineTree().props.selected).toEqual(["/free#1"]);
    await cursor(7, 0);
    expect(outlineTree().props.selected).toEqual([]);
  });

  it("puts the cursor on the symbol's name when its row is chosen", async () => {
    await show("a.ts");
    await on("symbols", SYMBOLS);
    await showOutline();
    shell.event(outlineTree(), "activate", { key: "/A#1/stop#1", index: 2 });
    await shell.settle();
    expect(placed()).toEqual([{ line: 5, col: 2, align: "center" }]);
  });

  it("empties when another file is shown, and says so when the file has no symbols", async () => {
    await show("a.ts");
    await on("symbols", SYMBOLS);
    await showOutline();
    await open("b.ts");
    expect(outlineTree().props.count).toBe(0);
    await on("ready", ready);
    await on("symbols", { items: [] });
    expect(header().props.meta).toBe(s.t("outlineNone"));
    await on("symbols", { items: "no" });
    expect(header().props.meta).toBe(s.t("outlineNone"));
  });
});

describe("Go to symbol in workspace", () => {
  const page = () => shell.find("ui-stack", (n) => Array.isArray(n.props.keys) && (n.props.keys as string[]).includes("Mod+T"));
  const field = () => shell.find("ui-text-field", (n) => n.props.label === s.t("symbolsLabel"));
  const dialog = () => shell.find("ui-dialog", (n) => n.props.title === s.t("symbolsTitle"));
  const list = () => shell.find("ui-listbox", (n) => n.props.label === s.t("symbolsResults"));
  const options = () => list().props.options as { value: string; label: string; detail?: string; icon?: string }[];
  /** Every `ui-text` the tab shows: the dialog's note is one of them. */
  const texts = () => shell.all("ui-text").map((n) => shell.text(n));
  const mods = { ctrl: true, shift: false, alt: false, meta: false };

  async function ctrlT(): Promise<void> {
    await pass(100, () => shell.event(page(), "key", { name: "Mod+T", mods }));
  }

  it("opens on Ctrl T with a `#` typed, in words about symbols", async () => {
    await ctrlT();
    expect(dialog().props.open).toBe(true);
    expect(field().props.value).toBe("#");
    expect(searches).toEqual([]);
    expect(texts()).toContain(s.t("symbolsHint"));
  });

  it("asks as the person types, listing each symbol with its kind, its container and its place", async () => {
    await ctrlT();
    await pass(150, () => shell.event(field(), "input", { value: "#par" }));
    expect(searches).toEqual([{ query: "par", limit: 50 }]);
    expect(options()).toEqual([
      { value: "src/b.ts\n12\n4", label: "parse", detail: "Parser · src/b.ts:12", icon: "zap" },
      { value: "a.ts\n3", label: "parent", detail: "a.ts:3", icon: "tag" },
    ]);
    expect(texts()).toContain(s.plural("symbolsPartial", 1));
  });

  it("opens the file at the line of the symbol chosen", async () => {
    await ctrlT();
    await pass(150, () => shell.event(field(), "input", { value: "#par" }));
    shell.event(list(), "change", { value: "src/b.ts\n12\n4" });
    await shell.settle();
    expect(navigations().at(-1)).toEqual({ path: ["src", "b.ts"], query: { line: "12" } });
    expect(dialog().props.open).toBe(false);
  });

  it("opens the first result on Enter", async () => {
    await ctrlT();
    await pass(150, () => shell.event(field(), "input", { value: "#par" }));
    shell.event(field(), "submit", { value: "#par" });
    await shell.settle();
    expect(navigations().at(-1)).toEqual({ path: ["src", "b.ts"], query: { line: "12" } });
  });

  it("drops the answer of a text typed since", async () => {
    await ctrlT();
    searchDelay.p = 300;
    await pass(500, () => {
      shell.event(field(), "input", { value: "#p" });
      setTimeout(() => { shell.event(field(), "input", { value: "#par" }); }, 100);
    });
    expect(searches.map((a) => a.query)).toEqual(["p", "par"]);
    expect(options().map((o) => o.label)).toEqual(["parse", "parent"]);
  });

  it("says when nothing matches", async () => {
    await ctrlT();
    await pass(150, () => shell.event(field(), "input", { value: "#zzz" }));
    expect(options()).toEqual([]);
    expect(texts()).toContain(s.t("symbolsNone"));
  });

  it("is a file picker again when the `#` goes", async () => {
    await ctrlT();
    await pass(150, () => shell.event(field(), "input", { value: "#par" }));
    await pass(150, () => shell.event(field(), "input", { value: "par" }));
    expect(shell.find("ui-dialog", (n) => n.props.title === s.t("quickTitle")).props.open).toBe(true);
    expect(shell.find("ui-listbox", (n) => n.props.label === s.t("quickResults")).props.options).toBeDefined();
  });
});

describe("Back and Forward", () => {
  const page = () => shell.find("ui-stack", (n) => Array.isArray(n.props.keys) && (n.props.keys as string[]).includes("Alt+ArrowLeft"));
  const alt = { ctrl: false, shift: false, alt: true, meta: false };

  it("goes back to where the cursor was before a jump in the file, and forward again", async () => {
    await show("a.ts");
    await cursor(3, 4);
    await on("navigate", { path: "a.ts", line: 60 });
    await follow();
    await cursor(60, 0);
    await on("history", { direction: "back" });
    expect(placed()).toEqual([{ line: 3, col: 4, align: "center" }]);
    await on("history", { direction: "forward" });
    expect(placed().at(-1)).toEqual({ line: 60, col: 0, align: "center" });
    await on("history", { direction: "forward" });
    expect(placed()).toHaveLength(2);
  });

  it("goes across files, opening the file it left", async () => {
    await show("a.ts");
    await cursor(7, 1);
    await on("navigate", { path: "b.ts", line: 4 });
    await follow();
    await on("ready", ready);
    await cursor(4, 0);
    const before = navigations().length;
    shell.event(page(), "key", { name: "Alt+ArrowLeft", mods: alt });
    await shell.settle();
    expect(navigations().slice(before)).toEqual([{ path: ["a.ts"], query: {} }]);
    expect(placed().at(-1)).toEqual({ line: 7, col: 1, align: "center" });
    shell.event(page(), "key", { name: "Alt+ArrowRight", mods: alt });
    await shell.settle();
    expect(navigations().at(-1)).toEqual({ path: ["b.ts"], query: {} });
    expect(placed().at(-1)).toEqual({ line: 4, col: 0, align: "center" });
  });

  it("records a file picked, and a far cursor move, not a short one", async () => {
    await show("a.ts");
    await cursor(2, 0);
    await cursor(5, 0);
    await cursor(80, 0);
    await show("b.ts");
    await on("history", { direction: "back" });
    expect(navigations().at(-1)).toEqual({ path: ["a.ts"], query: {} });
    expect(placed().at(-1)).toEqual({ line: 80, col: 0, align: "center" });
    await on("history", { direction: "back" });
    expect(placed().at(-1)).toEqual({ line: 5, col: 0, align: "center" });
    await on("history", { direction: "back" });
    expect(placed()).toHaveLength(2);
  });

  it("does nothing with nowhere to go", async () => {
    await show("a.ts");
    await on("history", { direction: "back" });
    await on("history", { direction: "forward" });
    expect(placed()).toEqual([]);
  });
});
