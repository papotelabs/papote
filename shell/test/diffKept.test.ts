// @vitest-environment jsdom
// What `ui-diff` keeps when it is built again (DiffView.tsx, diffSettled.ts): in `resolve`, the
// hunks settled with Use b stay settled (side a's copy is kept with b's document), and the change
// the person stood on ("Change 2 of 2") is where the diff opens again, a tab switch or a reload
// later.

import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { CodeEditor } from "../src/editor/CodeEditor";
import { DiffView } from "../src/editor/DiffView";
import { resetKeptMemory } from "../src/state/keptCells";
import { cleanMounts, flush, keepTrack, mountPart, stubLayout, viewsIn, type Answer, type Mounted } from "./editorMount";

// Each test draws a diff twice, the first an editor before it, which takes seconds on a busy machine.
vi.setConfig({ testTimeout: 30_000 });

beforeAll(stubLayout);
beforeEach(() => {
  localStorage.clear();
  resetKeptMemory();
});
afterEach(cleanMounts);

const A = "one\ntwo\nthree\nfour\n";
const B = "one\nTWO\nthree\nFOUR\n";
const open = (text: string): Answer => () => ({ version: "v1", size: text.length, lines: text.split("\n").length, eol: "\n", encoding: "utf-8", mode: "buffer", text });
const sides = { "ed.open": (args: Record<string, unknown>) => open(args.side === "a" ? A : B)(args) };

const diff = (props: Record<string, unknown> = {}): Mounted => mountPart(DiffView, "ui-diff", {
  path: "a.txt",
  a: { source: "ed", args: { side: "a" }, label: "Saved" },
  b: { source: "ed", args: { side: "b" }, label: "Now" },
  ...props,
}, sides);

async function drawn(m: Mounted): Promise<HTMLElement> {
  await vi.waitFor(() => { expect(viewsIn(m.host)).toHaveLength(2); });
  const box = m.host.querySelector<HTMLElement>(".ui-diff");
  if (!box) throw new Error("no diff");
  return box;
}

const currents = (m: Mounted): unknown[] => m.events.filter(([name]) => name === "current").map(([, payload]) => payload);

describe("ui-diff built again", () => {
  it("keeps the hunks settled with Use b in resolve", async () => {
    const doc = "settled-doc";
    keepTrack(doc);
    const editor = mountPart(CodeEditor, "ui-code-editor", { doc, path: "a.txt", source: "ed" }, { "ed.open": open(B), "ed.live": () => ({ results: [] }) });
    await vi.waitFor(() => { expect(viewsIn(editor.host)).toHaveLength(1); });
    const first = diff({ mode: "resolve", b: { doc, label: "Yours" } });
    const box = await drawn(first);
    first.command("next-hunk");
    await flush();
    box.querySelector<HTMLButtonElement>('[data-diff-action="use-b"]')?.click();
    await vi.waitFor(() => { expect(box.getAttribute("data-hunks")).toBe("1"); });
    first.unmount();

    const again = await drawn(diff({ mode: "resolve", b: { doc, label: "Yours" } }));
    await vi.waitFor(() => { expect(again.getAttribute("data-hunks")).toBe("1"); });
  });

  it("opens on the change the person stood on, after the memory is gone too", async () => {
    const first = diff();
    await drawn(first);
    first.command("next-hunk");
    first.command("next-hunk");
    await flush();
    expect(currents(first).at(-1)).toEqual({ index: 1, count: 2 });
    first.unmount();
    resetKeptMemory();

    const again = diff();
    const box = await drawn(again);
    expect(currents(again)).toEqual([{ index: 1, count: 2 }]);
    expect(box.querySelector('[role="status"]')?.textContent).toBe("Change 2 of 2");
  });

  it("opens with no change at hand when it is another diff", async () => {
    const first = diff();
    await drawn(first);
    first.command("next-hunk");
    await flush();
    first.unmount();
    const other = diff({ path: "b.txt" });
    await drawn(other);
    expect(currents(other)).toEqual([{ index: -1, count: 2 }]);
  });
});
