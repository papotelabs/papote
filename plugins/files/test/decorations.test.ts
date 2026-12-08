// The Explorer's decorations (views/decorations.ts): reading the backend's answer, the folders'
// roll-up and the props a row gets.

import { describe, expect, it } from "vitest";
import { DECORATIONS_MS, decorationsOf, rollUp, rowLook, sameDecorations, type Decoration } from "../views/decorations.ts";

const M: Decoration = { letter: "M", tone: "warning", title: "Modified" };
const A: Decoration = { letter: "A", tone: "success", title: "Added" };
const D: Decoration = { letter: "D", tone: "danger", title: "Deleted" };

describe("decorationsOf", () => {
  it("keeps valid items by path and drops the rest", () => {
    const map = decorationsOf({
      items: [
        { path: "a/b.rs", ...M },
        { path: "c.rs", letter: "UU", tone: "danger", title: "Conflict" },
        { path: "", ...M },
        { path: "d.rs", letter: "TOOLONG", tone: "warning", title: "x" },
        { path: "e.rs", letter: "", tone: "warning", title: "x" },
        { path: "f.rs", letter: "M", tone: "purple", title: "x" },
        { path: 3, ...M },
        null,
      ],
    });
    expect([...map.keys()]).toEqual(["a/b.rs", "c.rs"]);
  });

  it("drops what the backend drops: an unknown tone, a long title, a path that is not relative", () => {
    const map = decorationsOf({
      items: [
        { path: "f.rs", letter: "M", tone: "purple", title: "x" },
        { path: "t.rs", letter: "M", tone: "warning", title: "x".repeat(201) },
        { path: "../up.rs", ...M },
        { path: "/abs.rs", ...M },
        { path: "a/./b.rs", ...M },
        { path: "a\\b.rs", ...M },
        { path: "C:/x.rs", ...M },
        { path: "n.rs", letter: "M", tone: "warning" },
        { path: "z.rs", letter: "M", tone: "warning", title: "x".repeat(200) },
      ],
    });
    expect([...map.keys()]).toEqual(["n.rs", "z.rs"]);
    expect(map.get("n.rs")?.title).toBe("");
  });

  it("is asked again at most every 30 s by its timer: saves and changes on disk ask at once", () => {
    expect(DECORATIONS_MS).toBeGreaterThanOrEqual(30_000);
  });

  it("gives nothing for an answer that is not { items }", () => {
    expect(decorationsOf(null).size).toBe(0);
    expect(decorationsOf({ items: "no" }).size).toBe(0);
    expect(decorationsOf(undefined).size).toBe(0);
  });
});

describe("rollUp", () => {
  it("gives each folder the most severe tone inside it", () => {
    const rolled = rollUp(new Map([["a/b/x.rs", A], ["a/y.rs", M], ["c/z.rs", A], ["d/w.rs", D], ["top.rs", D]]));
    expect(rolled.get("a")).toBe("warning");
    expect(rolled.get("a/b")).toBe("success");
    expect(rolled.get("c")).toBe("success");
    expect(rolled.get("d")).toBe("danger");
    expect(rolled.has("top.rs")).toBe(false);
    expect(rolled.has("")).toBe(false);
  });

  it("ranks danger over warning over success over primary over neutral", () => {
    const tones = ["neutral", "primary", "success", "warning", "danger"] as const;
    for (const [i, tone] of tones.entries()) {
      const worse = tones[i + 1];
      if (worse === undefined) continue;
      const rolled = rollUp(new Map([["f/a", { letter: "x", tone, title: "" }], ["f/b", { letter: "x", tone: worse, title: "" }]]));
      expect(rolled.get("f")).toBe(worse);
    }
  });
});

describe("rowLook", () => {
  const map = new Map([["a/b.rs", M], ["own", D]]);
  const rolled = rollUp(map);

  it("gives a file its letter and tone", () => {
    expect(rowLook(map, rolled, "a/b.rs", false, "Contains changes")).toEqual({ tone: "warning", decoration: { letter: "M", tone: "warning", title: "Modified" } });
  });

  it("gives a folder the roll-up tone and a dot", () => {
    expect(rowLook(map, rolled, "a", true, "Contains changes")).toEqual({ tone: "warning", decoration: { letter: "•", tone: "warning", title: "Contains changes" } });
  });

  it("gives a folder of its own decoration that one, and a clean row nothing", () => {
    expect(rowLook(map, rolled, "own", true, "x").decoration?.letter).toBe("D");
    expect(rowLook(map, rolled, "other.rs", false, "x")).toEqual({});
    expect(rowLook(map, rolled, "a", false, "x")).toEqual({});
  });
});

describe("sameDecorations", () => {
  it("compares letters, tones and titles", () => {
    expect(sameDecorations(new Map([["a", M]]), new Map([["a", { ...M }]]))).toBe(true);
    expect(sameDecorations(new Map([["a", M]]), new Map([["a", A]]))).toBe(false);
    expect(sameDecorations(new Map([["a", M]]), new Map())).toBe(false);
  });
});
