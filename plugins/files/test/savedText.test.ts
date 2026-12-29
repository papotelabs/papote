// The saved text read from the backend (views/savedText.ts), run in the tab view against a stand-in
// shell (fakeShell.ts): a file over `editor.open`'s inline size is read a part after another to its
// last line; a rendered document only until `ui-markdown` has more than it draws (it then says the
// rest is cut); and an answer that does not advance, names other lines, is of another version or
// cuts a line is refused rather than taken for the text.

import { MAX_MARKDOWN_TEXT } from "@papote/plugin";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { strings } from "../views/strings.ts";
import { FakeShell, type Handler } from "./fakeShell.ts";
import "./loadTab.ts";

const s = strings("en");
const LINES = ["# Long", "", "one", "two", "the end"];
const BAD = "the backend answered something else";

/** `editor.read` as the backend answers it, `perPart` lines a part at most (it stops a part at 1 MiB). */
function inParts(lines: readonly string[], perPart: number): Handler {
  return ({ version, from, to }) => {
    const last = Math.min(Number(to), Number(from) + perPart - 1);
    return { version, from, to: last, text: lines.slice(Number(from) - 1, last).join("\n") };
  };
}

let shell: FakeShell;
/** What `editor.open` and `editor.read` answer: set by each test. */
let opened: unknown;
let read: Handler;
let texts: typeof import("../views/savedText.ts");

/** A file of `lines` lines whose text `editor.open` does not send. */
const large = (lines: number) => ({ version: "v1", size: 900_000, lines, eol: "\n", encoding: "utf-8", mode: "buffer" });

beforeEach(async () => {
  opened = large(LINES.length);
  read = inParts(LINES, 2);
  shell = new FakeShell({
    "tree.list": ({ path }) => ({ path, entries: [] }),
    "editor.options": () => ({}),
    "file.info": ({ path }) => ({ path, size: 900_000, binary: false, maxOpenMB: 8 }),
    "editor.open": () => opened,
    "editor.read": (args) => read(args),
  });
  shell.install();
  vi.resetModules();
  await import("../views/tab.ts");
  // The view's own module: its calls go to the stand-in shell.
  texts = await import("../views/savedText.ts");
  shell.init();
  await shell.settle();
});

afterEach(async () => {
  try {
    expect(shell.messages.filter((m) => (m as { t?: string }).t === "error")).toEqual([]);
    expect(shell.refused).toEqual([]);
  } finally {
    shell.post({ t: "dispose" });
    await shell.settle();
  }
});

async function open(...path: string[]): Promise<void> {
  shell.post({ t: "context", context: { tab: "files", path, query: {} } });
  await shell.settle();
}

const reads = () => shell.calls.filter((c) => c.handler === "editor.read").map((c) => c.args);
const rendered = () => String(shell.find("ui-markdown").props.text);

describe("the saved text of a file over one part", () => {
  it("is read a part after another to its last line, each from where the last one ended", async () => {
    expect(await texts.savedText("docs/long.md")).toBe(LINES.join("\n"));
    expect(reads()).toEqual([1, 3, 5].map((from) => ({ path: "docs/long.md", version: "v1", from, to: 5 })));
  });

  it("is drawn whole when Rendered, its end included", async () => {
    await open("docs", "long.md");
    expect(rendered()).toBe(LINES.join("\n"));
    expect(reads().map((a) => a.from)).toEqual([1, 3, 5]);
  });

  it("is read for a rendered document only until ui-markdown has more than it draws, and whole for an edit", async () => {
    const line = "x".repeat(300_000);
    opened = large(4);
    read = inParts([line, line, line, line], 1);
    await open("docs", "huge.md");
    // Over what `ui-markdown` draws: it cuts there and says so, so the end is not dropped unsaid.
    expect(rendered().length).toBe(2 * line.length + 1);
    expect(rendered().length).toBeGreaterThan(MAX_MARKDOWN_TEXT);
    expect(reads().map((a) => a.from)).toEqual([1, 2]);
    expect(await texts.savedText("docs/huge.md")).toHaveLength(4 * line.length + 3);
  });

  it("is refused when a part does not advance or holds other lines than asked, rather than read for ever", async () => {
    const answers: Handler[] = [
      ({ version, from }) => ({ version, from, to: Number(from) - 1, text: "" }),
      ({ version, to }) => ({ version, from: 2, to, text: "" }),
      ({ version, from, to }) => ({ version, from, to: Number(to) + 1, text: "" }),
      ({ version, from }) => ({ version, from, to: "5", text: "" }),
      ({ version, from, to }) => ({ version, from, to }),
      () => null,
    ];
    for (const answer of answers) {
      read = answer;
      const before = reads().length;
      await expect(texts.savedText("docs/long.md")).rejects.toThrow(BAD);
      expect(reads().length - before).toBe(1);
    }
    for (const lines of [0, 2.5, Number.NaN, "5"]) {
      opened = { ...large(5), lines };
      await expect(texts.renderedText("docs/long.md")).rejects.toThrow(BAD);
    }
  });

  it("says why a rendered document could not be read, in place of a part of it", async () => {
    read = ({ version, from }) => ({ version, from, to: Number(from) - 1, text: "# Half" });
    await open("docs", "stuck.md");
    expect(shell.all("ui-markdown")).toEqual([]);
    expect(shell.all("ui-text").map((n) => shell.text(n))).toContain(s.t("openFailed", { path: "docs/stuck.md", reason: BAD }));
  });

  it("is refused when the file changed between two parts", async () => {
    const parts = inParts(LINES, 2);
    read = (args) => ({ ...(parts(args) as object), ...(args.from === 3 ? { version: "v2" } : {}) });
    await expect(texts.savedText("docs/long.md")).rejects.toThrow("changed");
    expect(reads().map((a) => a.from)).toEqual([1, 3]);
  });

  it("is refused whole when a line came cut, which a rendered document shows as it came", async () => {
    read = ({ version, from, to }) => ({ version, from, to, text: "start…", cut: 1 });
    await expect(texts.savedText("docs/long.md")).rejects.toThrow("line 1 is too long");
    expect(await texts.renderedText("docs/long.md")).toBe("start…");
  });

  it("is the text `editor.open` sends when it is small, and `binary` for a file that turned binary", async () => {
    opened = { ...large(2), text: "# Small\n" };
    expect(await texts.savedText("README.md")).toBe("# Small\n");
    opened = { binary: true };
    await expect(texts.savedText("README.md")).rejects.toThrow("binary");
    opened = "nothing";
    await expect(texts.savedText("README.md")).rejects.toThrow(BAD);
    expect(reads()).toEqual([]);
  });
});
