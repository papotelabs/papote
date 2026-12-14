// The place of each open file (views/viewState.ts): what is remembered from the editor's and the
// rendered document's events, the commands that bring a new editor back there, clamped to the
// file as it is now, and the `scrollTo` that brings a rendered document back.

import { describe, expect, it } from "vitest";
import { renderedScroll, restoreSteps, Restorer, textKey, ViewMemory } from "../views/viewState.ts";

const at = (line: number, col = 0) => ({ line, col });
const reveal = (line: number, top: number) => ({ name: "reveal", args: { line, align: "start", top, cursor: false } });
const select = (anchor: { line: number; col: number }, head: { line: number; col: number }) => ({
  name: "select",
  args: { anchor, head, focus: false, scroll: false },
});

describe("ViewMemory", () => {
  it("keeps the first line shown, its hidden pixels and the selection of each file, and drops what is not one", () => {
    const m = new ViewMemory();
    m.scrolled("a.txt", 110, 7);
    m.selected("a.txt", at(120, 2), at(121, 5));
    m.scrolled("a.txt", "x", 3);
    m.selected("a.txt", { line: 1 }, at(1));
    expect(m.get("a.txt")).toEqual({ first: 110, top: 7, anchor: at(120, 2), head: at(121, 5) });
    expect(m.get("b.txt")).toBeUndefined();
  });

  it("keeps a rendered place apart from the editor's", () => {
    const m = new ViewMemory();
    m.scrolled("a.md", 40, 0);
    m.renderedScrolled("a.md", "k1", { block: 12, top: 30, anchor: "usage" });
    m.renderedScrolled("a.md", "k1", { block: "x" });
    expect(m.get("a.md")).toEqual({ first: 40, top: 0, rendered: { block: 12, top: 30, anchor: "usage", key: "k1" } });
    m.renderedScrolled("a.md", "k2", { block: 0, top: 4 });
    expect(m.get("a.md")?.rendered).toEqual({ block: 0, top: 4, key: "k2" });
  });

  it("forgets a file, and follows a rename of it or of its folder", () => {
    const m = new ViewMemory();
    m.scrolled("src/a.ts", 1, 0);
    m.scrolled("src/b.ts", 5, 0);
    m.scrolled("c.ts", 9, 0);
    m.renamed("src", "lib");
    expect(m.get("src/a.ts")).toBeUndefined();
    expect(m.get("lib/a.ts")?.first).toBe(1);
    m.forget("lib/b.ts");
    expect(m.get("lib/b.ts")).toBeUndefined();
    expect(m.get("c.ts")?.first).toBe(9);
  });
});

describe("restoreSteps", () => {
  it("puts the first line back at the top with its hidden pixels, then the selection without a scroll", () => {
    expect(restoreSteps({ first: 110, top: 7, anchor: at(120, 2), head: at(121, 5) }, 300)).toEqual([
      reveal(110, 7),
      select(at(120, 2), at(121, 5)),
    ]);
  });

  it("keeps a selection off the lines shown", () => {
    expect(restoreSteps({ first: 110, top: 0, anchor: at(3), head: at(3) }, 300)).toEqual([reveal(110, 0), select(at(3), at(3))]);
  });

  it("sends nothing for a file never looked at, nor a reveal at the top", () => {
    expect(restoreSteps(undefined, 300)).toEqual([]);
    expect(restoreSteps({ first: 1, top: 0 }, 300)).toEqual([]);
    expect(restoreSteps({ first: 1, top: -4 }, 300)).toEqual([]);
    expect(restoreSteps({ first: 1, top: 9 }, 300)).toEqual([reveal(1, 9)]);
    expect(restoreSteps({ first: 1, top: 0, anchor: at(3), head: at(3) }, 300)).toEqual([select(at(3), at(3))]);
  });

  it("clamps to a file that got shorter: its last line is scrolled into view", () => {
    expect(restoreSteps({ first: 110, top: 7, anchor: at(120, 2), head: at(121, 5) }, 100)).toEqual([
      { name: "reveal", args: { line: 100, align: "nearest", cursor: false } },
      select(at(100, 2), at(100, 5)),
    ]);
    expect(restoreSteps({ first: 100, top: 7 }, 100)).toEqual([reveal(100, 7)]);
  });
});

describe("Restorer", () => {
  const state = { first: 110, top: 7, anchor: at(120, 2), head: at(121, 5) };

  it("sends reveal and select together at ready, once, for the file armed only", () => {
    const r = new Restorer();
    const sent: string[] = [];
    r.arm("a.txt");
    r.ready("b.txt", 300, state, (s) => sent.push(s.name));
    expect(sent).toEqual([]);
    r.ready("a.txt", 300, state, (s) => sent.push(s.name));
    expect(sent).toEqual(["reveal", "select"]);
    r.ready("a.txt", 300, state, (s) => sent.push(s.name));
    expect(sent).toEqual(["reveal", "select"]);
  });

  it("sends nothing once cancelled or unarmed", () => {
    const r = new Restorer();
    const sent: string[] = [];
    r.arm("a.txt");
    r.cancel();
    r.ready("a.txt", 300, state, (s) => sent.push(s.name));
    r.arm(null);
    r.ready("a.txt", 300, state, (s) => sent.push(s.name));
    expect(sent).toEqual([]);
  });
});

describe("renderedScroll", () => {
  const key = textKey("# A\n\ntext\n");
  const state = { rendered: { block: 12, top: 30, anchor: "usage", key } };

  it("goes back exactly for the same text, to the heading when the text changed", () => {
    expect(renderedScroll(state, key)).toEqual({ block: 12, top: 30 });
    expect(renderedScroll(state, textKey("# A\n\ntext!\n"))).toEqual({ anchor: "usage" });
  });

  it("does nothing at the top, without a place, or with no heading above a changed text", () => {
    expect(renderedScroll(undefined, key)).toBeUndefined();
    expect(renderedScroll({ first: 3 }, key)).toBeUndefined();
    expect(renderedScroll({ rendered: { block: 0, top: 0, key } }, key)).toBeUndefined();
    expect(renderedScroll({ rendered: { block: 4, top: 0, key } }, "other")).toBeUndefined();
  });

  it("tells texts apart by length and content", () => {
    expect(textKey("ab")).not.toBe(textKey("ba"));
    expect(textKey("ab")).not.toBe(textKey("abc"));
    expect(textKey("ab")).toBe(textKey("ab"));
  });
});

describe("ViewMemory per root", () => {
  it("keeps each root's places apart", () => {
    const m = new ViewMemory();
    m.scrolled("a.txt", 10, 0);
    m.showRoot("", "fix-x");
    expect(m.get("a.txt")).toBeUndefined();
    m.scrolled("a.txt", 20, 0);
    m.showRoot("fix-x", "");
    expect(m.get("a.txt")?.first).toBe(10);
    m.showRoot("", "fix-x");
    expect(m.get("a.txt")?.first).toBe(20);
  });

  it("follows a rename made in a root not shown, and leaves the root shown's places", () => {
    const m = new ViewMemory();
    m.scrolled("src/a.txt", 10, 0);
    m.showRoot("", "fix-x");
    m.scrolled("src/a.txt", 20, 0);
    m.renamedAt("", "src", "lib");
    expect(m.get("src/a.txt")?.first).toBe(20);
    m.showRoot("fix-x", "");
    expect(m.get("src/a.txt")).toBeUndefined();
    expect(m.get("lib/a.txt")?.first).toBe(10);
  });
});
