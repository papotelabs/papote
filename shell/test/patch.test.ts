import { describe, expect, it } from "vitest";
import { PatchError, applyOp, applyOps } from "../src/api/patch";

describe("applyOp", () => {
  it("sets a new message, its block, then appends streamed text", () => {
    const root: Record<string, unknown> = { messages: {} };
    applyOps(root, [
      { op: "set", path: ["messages", "m_1"], value: { id: "m_1", blocks: [] } },
      { op: "set", path: ["messages", "m_1", "blocks", 0], value: { type: "text", text: "Hel" } },
      { op: "append", path: ["messages", "m_1", "blocks", 0, "text"], text: "lo" },
      { op: "append", path: ["messages", "m_1", "blocks", 0, "text"], text: " world" },
    ]);
    expect(root).toEqual({
      messages: { m_1: { id: "m_1", blocks: [{ type: "text", text: "Hello world" }] } },
    });
  });

  it("replaces a field and creates missing objects on the way, as the core does", () => {
    const root: Record<string, unknown> = { conversation: { state: "your-turn" } };
    applyOp(root, { op: "set", path: ["conversation", "state"], value: "working" });
    applyOp(root, { op: "set", path: ["cards", "k_1"], value: { id: "k_1" } });
    expect(root).toEqual({ conversation: { state: "working" }, cards: { k_1: { id: "k_1" } } });
  });

  it("replaces an array item or pushes at its end, never past it", () => {
    const root = { list: ["a"] };
    applyOp(root, { op: "set", path: ["list", 0], value: "b" });
    applyOp(root, { op: "set", path: ["list", 1], value: "c" });
    expect(root.list).toEqual(["b", "c"]);
    expect(() => {
      applyOp(root, { op: "set", path: ["list", 3], value: "x" });
    }).toThrow(PatchError);
  });

  it("refuses an append to something that is not text, and an empty path", () => {
    expect(() => {
      applyOp({ a: 1 }, { op: "append", path: ["a"], text: "x" });
    }).toThrow(PatchError);
    expect(() => {
      applyOp({}, { op: "set", path: [], value: 1 });
    }).toThrow(PatchError);
    expect(() => {
      applyOp({ a: "text" }, { op: "set", path: ["a", 0, "b"], value: 1 });
    }).toThrow(PatchError);
  });
});
