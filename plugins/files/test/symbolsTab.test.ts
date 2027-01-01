// The symbols and the places visited in the tab view (views/tab.ts), against the stand-in shell
// (fakeShell.ts): Ctrl T (and `#` in Ctrl P) asks `symbols.search` as the person types, drops the
// answer of text typed since, and opens the file at the symbol's line; Alt Left and Alt Right (and
// the editor's `history` event) walk back and forward through the places, across files.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");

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

  it("opens on Ctrl T with the field empty, the `#` implied, in words about symbols", async () => {
    await ctrlT();
    expect(dialog().props.open).toBe(true);
    expect(field().props.value).toBe("");
    expect(searches).toEqual([]);
    expect(texts()).toContain(s.t("symbolsHint"));
  });

  it("asks for symbols for the first letter typed after Ctrl T, and stays Go to symbol", async () => {
    await ctrlT();
    await pass(150, () => shell.event(field(), "input", { value: "par" }));
    expect(searches).toEqual([{ query: "par", limit: 50 }]);
    expect(dialog().props.open).toBe(true);
    expect(options().map((o) => o.label)).toEqual(["parse", "parent"]);
    shell.event(field(), "submit", { value: "par" });
    await shell.settle();
    expect(navigations().at(-1)).toEqual({ path: ["src", "b.ts"], query: { line: "12" } });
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

  it("turns an open Go to file into Go to symbol on Ctrl T, its field emptied", async () => {
    await pass(100, () => shell.post({ t: "view-event", name: "action", data: { action: "quick-open" } }));
    await pass(150, () => shell.event(shell.find("ui-text-field", (n) => n.props.label === s.t("quickLabel")), "input", { value: "ab" }));
    await ctrlT();
    expect(field().props.value).toBe("");
    expect(dialog().props.open).toBe(true);
    await pass(150, () => shell.event(field(), "input", { value: "par" }));
    expect(searches).toEqual([{ query: "par", limit: 50 }]);
  });

  it("in Go to file, a `#` typed asks for symbols and is a file picker again when it goes", async () => {
    await pass(100, () => shell.post({ t: "view-event", name: "action", data: { action: "quick-open" } }));
    await pass(150, () => shell.event(shell.find("ui-text-field", (n) => n.props.label === s.t("quickLabel")), "input", { value: "#par" }));
    expect(searches).toEqual([{ query: "par", limit: 50 }]);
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
