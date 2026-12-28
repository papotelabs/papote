// Tool calls in a row folded into one group, across replies and around their text (state/toolGroups.ts).

import { describe, expect, it } from "vitest";
import { blockPart, groupKey, groupState, layoutTools, summarize, toolsText, type Unit } from "../src/state/toolGroups";

/**
 * The timeline as words: a reply `id:` then its blocks (`c` a finished call, `s` thinking, `x` text),
 * `t` a tool result, `k` a card or the person's message.
 */
function units(...items: string[]): Unit[] {
  const out: Unit[] = [];
  for (const item of items) {
    if (item === "t") { out.push({ message: null, block: 0, kind: "silent" }); continue; }
    if (item === "k") { out.push({ message: null, block: 0, kind: "other" }); continue; }
    const [id, blocks] = item.split(":") as [string, string];
    Array.from({ length: blocks.length }, (_, i) => blocks.charAt(i)).forEach((b, block) => {
      out.push({ message: id, block, kind: b === "c" ? "call" : b === "s" ? "soft" : "other" });
    });
  }
  return out;
}

const g = (message: string, block: number) => groupKey({ message, block });

describe("layoutTools", () => {
  it("folds replies of calls in a row, results between them absorbed, the later replies not drawn", () => {
    const l = layoutTools(units("k", "a:c", "t", "b:c", "t", "c:c", "t", "d:x"));
    expect(l.groups.get(g("a", 0))).toEqual([{ message: "a", block: 0 }, { message: "b", block: 0 }, { message: "c", block: 0 }]);
    expect(l.parts.get("a")).toEqual([g("a", 0)]);
    expect([...l.hidden]).toEqual(["b", "c"]);
    expect(l.parts.has("d")).toBe(false);
  });

  it("folds the calls after a reply's text with the next replies' calls before their text", () => {
    const l = layoutTools(units("a:xcc", "t", "b:c", "t", "c:cxc"));
    expect(l.groups.get(g("a", 1))?.length).toBe(4);
    expect(l.parts.get("a")).toEqual([blockPart(0), g("a", 1)]);
    expect(l.hidden.has("b")).toBe(true);
    expect(l.parts.get("c")).toEqual([blockPart(1), blockPart(2)]);
  });

  it("leaves a lone call as it is", () => {
    const l = layoutTools(units("a:xc", "t", "b:xc"));
    expect(l.groups.size).toBe(0);
    expect(l.parts.size).toBe(0);
  });

  it("folds thinking between calls, not after the last", () => {
    const l = layoutTools(units("a:cscs", "b:x"));
    expect(l.groups.get(g("a", 0))?.map((m) => m.block)).toEqual([0, 1, 2]);
    expect(l.parts.get("a")).toEqual([g("a", 0), blockPart(3)]);
  });

  it("starts a new group after a card", () => {
    const l = layoutTools(units("a:cc", "k", "b:cc"));
    expect([...l.groups.keys()]).toEqual([g("a", 0), g("b", 0)]);
  });

  it("keeps a group's key while the run grows", () => {
    const before = layoutTools(units("a:xcc"));
    const after = layoutTools(units("a:xcc", "t", "b:c"));
    expect([...before.groups.keys()]).toEqual([...after.groups.keys()]);
  });
});

describe("summarize", () => {
  it("counts each tool by its first call, and the failures", () => {
    const s = summarize([
      { name: "files.search", state: "done" },
      { name: "files.read", state: "done" },
      { name: "files.search", state: "failed" },
    ]);
    expect(s).toEqual({ total: 3, tools: [{ name: "files.search", count: 2 }, { name: "files.read", count: 1 }], failed: 1, waiting: 0, declined: 0 });
    expect(toolsText(s)).toBe("files.search ×2, files.read");
  });

  it("counts a declined call apart from the failed ones", () => {
    const declined = { name: "a", state: "declined" } as const;
    const s = summarize([declined, { name: "a", state: "done" }]);
    expect(s.failed).toBe(0);
    expect(s.declined).toBe(1);
    expect(groupState(s)).toBe("done");
    expect(groupState(summarize([declined, declined]))).toBe("declined");
    expect(groupState(summarize([declined, { name: "a", state: "failed" }]))).toBe("partial");
    expect(groupState(summarize([]))).toBe("done");
  });

  it("marks a group ✕ when every call failed, ⚠ when some did, a dot on a call never answered, else ✓", () => {
    const done = { name: "a", state: "done" } as const;
    const failed = { name: "a", state: "failed" } as const;
    expect(groupState(summarize([done, done]))).toBe("done");
    expect(groupState(summarize([done, { name: "a", state: "waiting" }]))).toBe("waiting");
    expect(groupState(summarize([failed, failed]))).toBe("failed");
    expect(groupState(summarize([done, failed]))).toBe("partial");
    expect(groupState(summarize([{ name: "a", state: "waiting" }, failed]))).toBe("partial");
  });
});
