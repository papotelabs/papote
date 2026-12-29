// A tab coming back to its place (views/viewState.ts, filePane.ts), run in the tab view against a
// stand-in shell (fakeShell.ts): a clean file's document is closed when left, so its new editor
// is sent `reveal` (exact, without moving the cursor) and `select` (without a scroll or the
// focus) together at `ready`; a `?line=` wins; an unsaved file, kept with its place by the shell,
// gets nothing; a closed tab forgets its place. A rendered Markdown file gets `scrollTo`: its
// exact place for the same text, its heading after a change, each mode keeping its own place.

import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { FakeShell } from "./fakeShell.ts";
import "./loadTab.ts";

let shell: FakeShell;
/** The text of a.md on disk, as `editor.open` answers it. */
let mdText = "# A\n\n## Usage\n\ntext\n";

beforeEach(async () => {
  mdText = "# A\n\n## Usage\n\ntext\n";
  shell = new FakeShell({
    "tree.list": () => ({
      path: "",
      entries: ["a.txt", "b.txt", "a.md"].map((name) => ({ name, dir: false, size: 1 })),
    }),
    "file.info": ({ path }) => ({ path, size: 1, binary: false, tooLarge: false, maxOpenMB: 8 }),
    "editor.open": () => ({ version: "v1", size: mdText.length, lines: 5, eol: "\n", encoding: "utf-8", mode: "buffer", text: mdText }),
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
    expect(shell.messages.filter((m) => (m as { t?: string }).t === "error")).toEqual([]);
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
const markdown = () => shell.find("ui-markdown");

async function on(name: string, payload: unknown, node = editor()): Promise<void> {
  shell.event(node, name, payload);
  await shell.settle();
}

/** The commands sent to the editor shown now, in order. */
const commands = () => {
  const id = editor().id;
  return shell.messages
    .filter((m) => (m as { t?: string; node?: string }).t === "command" && (m as { node?: string }).node === id)
    .map((m) => ({ name: (m as { name: string }).name, args: (m as { args?: unknown }).args }));
};

const at = (line: number, col = 0) => ({ line, col });
const ready = (lines: number) => ({ version: "v1", mode: "buffer", lines, eol: "\n", encoding: "utf-8" });
const select = (anchor: { line: number; col: number }, head: { line: number; col: number }) => ({
  name: "select",
  args: { anchor, head, focus: false, scroll: false },
});

/** Opens a.txt, scrolls it to line 110 (7 px hidden) with a selection, then goes to b.txt and back. */
async function lookAtA(edit = false): Promise<void> {
  await open("a.txt");
  await on("ready", ready(300));
  if (edit) await on("dirty", { dirty: true, rev: 1 });
  await on("scroll", { first: 110, last: 130, top: 7 });
  await on("selection", { anchor: at(3, 2), head: at(3, 5), lines: 1, chars: 3 });
  await open("b.txt");
  await on("ready", ready(10));
}

describe("an editor tab", () => {
  it("comes back to its exact place and its selection, off screen too, both sent at ready", async () => {
    await lookAtA();
    await open("a.txt");
    expect(commands()).toEqual([]);
    await on("ready", ready(300));
    expect(commands()).toEqual([{ name: "reveal", args: { line: 110, align: "start", top: 7, cursor: false } }, select(at(3, 2), at(3, 5))]);
    // A later `ready` or scroll of the same editor sends nothing again.
    await on("ready", ready(300));
    await on("scroll", { first: 1, last: 40, top: 0 });
    expect(commands()).toHaveLength(2);
  });

  it("clamps to a file that got shorter on disk meanwhile", async () => {
    await lookAtA();
    await open("a.txt");
    await on("ready", ready(100));
    expect(commands()).toEqual([{ name: "reveal", args: { line: 100, align: "nearest", cursor: false } }, select(at(3, 2), at(3, 5))]);
  });

  it("lets a ?line= win over the place remembered", async () => {
    await lookAtA();
    await open("a.txt", { line: "5" });
    await on("ready", ready(300));
    expect(commands()).toEqual([{ name: "reveal", args: { line: 5, to: 5, ring: true } }]);
  });

  it("sends an unsaved tab nothing: the shell kept its place", async () => {
    await lookAtA(true);
    await open("a.txt");
    await on("ready", ready(300));
    expect(commands()).toEqual([]);
  });

  it("forgets the place of a closed tab", async () => {
    await lookAtA();
    shell.event(shell.find("ui-tabs", (n) => n.props.reorderable === true), "close", { key: "a.txt" });
    await shell.settle();
    await open("a.txt");
    await on("ready", ready(300));
    expect(commands()).toEqual([]);
  });
});

describe("a rendered Markdown tab", () => {
  const pick = (mode: "text" | "rendered") => on("change", { value: mode }, shell.find("ui-segmented"));

  it("starts at the top, then comes back to its exact place for the same text", async () => {
    await open("a.md");
    expect(markdown().props.scrollTo).toBeUndefined();
    await on("scroll", { block: 3, top: 12, anchor: "usage" }, markdown());
    await open("a.txt");
    await open("a.md");
    expect(markdown().props.scrollTo).toEqual({ block: 3, top: 12, seq: 1 });
  });

  it("goes back to its heading when the file changed, and to the top without one", async () => {
    await open("a.md");
    await on("scroll", { block: 3, top: 12, anchor: "usage" }, markdown());
    await open("a.txt");
    mdText = "# A\n\nNew.\n\n## Usage\n\ntext\n";
    await open("a.md");
    expect(markdown().props.scrollTo).toEqual({ anchor: "usage", seq: 1 });
    await on("scroll", { block: 1, top: 0 }, markdown());
    await open("a.txt");
    mdText = "# A\n";
    await open("a.md");
    expect(markdown().props.scrollTo).toBeUndefined();
  });

  it("keeps Text's place and Rendered's apart across the switch", async () => {
    await open("a.md");
    await on("scroll", { block: 3, top: 12, anchor: "usage" }, markdown());
    await pick("text");
    await on("ready", ready(5));
    expect(commands()).toEqual([]);
    await on("scroll", { first: 4, last: 5, top: 2 });
    await pick("rendered");
    expect(markdown().props.scrollTo).toEqual({ block: 3, top: 12, seq: 1 });
    await pick("text");
    await on("ready", ready(5));
    expect(commands()).toEqual([{ name: "reveal", args: { line: 4, align: "start", top: 2, cursor: false } }]);
    await pick("rendered");
    expect(markdown().props.scrollTo).toEqual({ block: 3, top: 12, seq: 2 });
  });
});
