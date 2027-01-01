// @vitest-environment jsdom
// A diff too large to draw (DiffView.tsx, diffSides.ts) says which limit it passed and by how much
// (QA: after **Load the diff** on a 1.2 MB file, only "big.txt is too large to compare here.").

import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { DiffView } from "../src/editor/DiffView";
import { DIFF_MAX_CHARS } from "../src/editor/diffSides";
import { formatSize } from "../src/ui/lib/fileBrowse";
import { cleanMounts, mountPart, stubLayout, type Answer } from "./editorMount";

beforeAll(stubLayout);
afterEach(cleanMounts);

const open = (text: string, size = text.length): Answer => () => ({ version: "v1", size, lines: text.split("\n").length, eol: "\n", encoding: "utf-8", mode: "buffer", text });

async function alertOf(answers: Record<string, Answer>): Promise<{ text: string; events: [string, unknown][] }> {
  const m = mountPart(DiffView, "ui-diff", {
    path: "big.txt",
    a: { source: "ed", args: { side: "a" }, label: "Index" },
    b: { source: "ed", args: { side: "b" }, label: "Working folder" },
  }, { "ed.open": (args: Record<string, unknown>) => (args.side === "a" ? answers.a : answers.b)?.(args) });
  let text = "";
  await vi.waitFor(() => {
    text = m.host.querySelector('[role="alert"]')?.textContent ?? "";
    expect(text).not.toBe("");
  });
  return { text, events: m.events };
}

describe("a diff too large to draw", () => {
  it("names both sides' size together and the limit, when the pair is over it", async () => {
    const half = "a\n".repeat(DIFF_MAX_CHARS / 4 + 1);
    const { text, events } = await alertOf({ a: open(half), b: open(half.replaceAll("a", "b")) });
    expect(text).toContain("big.txt is too large to compare here.");
    expect(text).toContain(`Its two sides are ${formatSize(half.length * 2)} together`);
    expect(text).toContain(`drawn for ${formatSize(DIFF_MAX_CHARS)} at most`);
    expect(events).toContainEqual(["error", expect.objectContaining({ code: "too-large" })]);
  });

  it("names the side over it, read before its text", async () => {
    const { text } = await alertOf({ a: open("a"), b: open("b", DIFF_MAX_CHARS + 1) });
    expect(text).toContain(`Working folder is ${formatSize(DIFF_MAX_CHARS + 1)}`);
  });

  it("says a side the editor opens only in part is larger than it holds whole", async () => {
    const window: Answer = () => ({ version: "v1", size: 10, lines: 1, eol: "\n", encoding: "utf-8", mode: "window" });
    const { text } = await alertOf({ a: open("a"), b: window });
    expect(text).toContain("Working folder is larger than the editor holds whole.");
  });
});
