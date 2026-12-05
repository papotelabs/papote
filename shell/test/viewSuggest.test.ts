import { describe, expect, it } from "vitest";
import { SUGGEST_MAX, SUGGEST_TEXT_MAX } from "@papote/plugin";
import { parseWorkerMessage } from "../src/plugins/protocol";
import { ViewRuntime } from "../src/plugins/runtime";
import { parseSuggest } from "../src/plugins/suggestions";
import { suggestionKey } from "../src/ui/lib/suggestionKeys";
import { FakeWorker } from "./fakes";

async function running(events: string[] = ["input"]) {
  const worker = new FakeWorker();
  const rt = new ViewRuntime(
    { load: () => Promise.resolve("// view"), spawn: () => worker, call: () => Promise.resolve(null), setTimer: () => 1, clearTimer: () => undefined, later: () => undefined },
    { slot: "shell.tab", context: {} },
  );
  await rt.start();
  worker.emit({ t: "mutations", records: [
    { op: "insert", parent: "~", index: 0, node: { id: "f", kind: "element", tag: "ui-text-field", props: {}, events, children: [] } },
    { op: "insert", parent: "~", index: 1, node: { id: "a", kind: "element", tag: "ui-text-area", props: {}, events: ["input"], children: [] } },
  ] });
  worker.posted = [];
  return { rt, worker };
}

describe("reading suggest", () => {
  it("keeps the first SUGGEST_MAX usable items, fills the label and cuts long texts", () => {
    const long = "x".repeat(SUGGEST_TEXT_MAX + 10);
    const items = [{ value: "a", label: "A", detail: "first" }, { label: "no value" }, 7, { value: long, detail: " " }, ...Array.from({ length: 30 }, (_, i) => ({ value: `v${i}` }))];
    const read = parseSuggest({ t: "suggest", node: "f", seq: 2, items });
    expect(read?.items).toHaveLength(SUGGEST_MAX);
    expect(read?.items[0]).toEqual({ value: "a", label: "A", detail: "first" });
    expect(read?.items[1]).toEqual({ value: long.slice(0, SUGGEST_TEXT_MAX), label: long.slice(0, SUGGEST_TEXT_MAX) });
    expect(read?.items[2]).toEqual({ value: "v0", label: "v0" });
  });

  it("refuses a malformed node, seq or list", () => {
    expect(parseWorkerMessage({ t: "suggest", node: "", seq: 1, items: [] })).toBeNull();
    expect(parseWorkerMessage({ t: "suggest", node: "f", seq: 1.5, items: [] })).toBeNull();
    expect(parseWorkerMessage({ t: "suggest", node: "f", seq: 0, items: [] })).toBeNull();
    expect(parseWorkerMessage({ t: "suggest", node: "f", seq: 1, items: {} })).toBeNull();
    expect(parseWorkerMessage({ t: "suggest", node: "f", seq: 1, items: [] })).toEqual({ t: "suggest", node: "f", seq: 1, items: [] });
  });
});

describe("the runtime's suggestions", () => {
  it("shows the answer to the field's latest input and drops older and unknown seqs", async () => {
    const { rt, worker } = await running();
    rt.input("f", "w");
    rt.input("f", "wi");
    worker.emit({ t: "suggest", node: "f", seq: 1, items: [{ value: "old" }] });
    expect(rt.suggestions.of("f")).toEqual([]);
    worker.emit({ t: "suggest", node: "f", seq: 3, items: [{ value: "future" }] });
    expect(rt.suggestions.of("f")).toEqual([]);
    worker.emit({ t: "suggest", node: "f", seq: 2, items: [{ value: "wiki", detail: "page" }] });
    expect(rt.suggestions.of("f")).toEqual([{ value: "wiki", label: "wiki", detail: "page" }]);
    // An empty answer closes it.
    worker.emit({ t: "suggest", node: "f", seq: 2, items: [] });
    expect(rt.suggestions.of("f")).toEqual([]);
  });

  it("takes suggestions for text fields only", async () => {
    const { rt, worker } = await running();
    rt.input("a", "x");
    worker.emit({ t: "suggest", node: "a", seq: 1, items: [{ value: "y" }] });
    worker.emit({ t: "suggest", node: "gone", seq: 1, items: [{ value: "y" }] });
    expect(rt.suggestions.of("a")).toEqual([]);
    expect(rt.suggestions.of("gone")).toEqual([]);
  });

  it("puts a pick in the field with a new seq, sends pick, and closes the list", async () => {
    const { rt, worker } = await running(["input", "pick"]);
    rt.input("f", "w");
    worker.emit({ t: "suggest", node: "f", seq: 1, items: [{ value: "wiki" }] });
    rt.pick("f", "wiki");
    expect(worker.posted.at(-1)).toEqual({ t: "event", node: "f", name: "pick", payload: { value: "wiki" }, seq: 2 });
    expect(rt.tree.nodes.f).toMatchObject({ props: { value: "wiki" } });
    expect(rt.suggestions.of("f")).toEqual([]);
    // The answer to the input before the pick is stale now.
    worker.emit({ t: "suggest", node: "f", seq: 1, items: [{ value: "wiki" }] });
    expect(rt.suggestions.of("f")).toEqual([]);
  });

  it("sends a pick as typed when the view does not listen to pick", async () => {
    const { rt, worker } = await running(["input"]);
    rt.input("f", "w");
    rt.pick("f", "wiki");
    expect(worker.posted.at(-1)).toEqual({ t: "event", node: "f", name: "input", payload: { value: "wiki" }, seq: 2 });
  });
});

describe("the popup's keys", () => {
  it("moves with the arrows, wrapping, picks the active item on Enter and closes on Escape", () => {
    expect(suggestionKey("ArrowDown", 3, -1)).toEqual({ kind: "move", to: 0 });
    expect(suggestionKey("ArrowDown", 3, 2)).toEqual({ kind: "move", to: 0 });
    expect(suggestionKey("ArrowUp", 3, -1)).toEqual({ kind: "move", to: 2 });
    expect(suggestionKey("ArrowUp", 3, 1)).toEqual({ kind: "move", to: 0 });
    expect(suggestionKey("Enter", 3, 1)).toEqual({ kind: "pick", index: 1 });
    expect(suggestionKey("Escape", 3, -1)).toEqual({ kind: "close" });
  });

  it("leaves the field its keys when nothing is shown or active", () => {
    expect(suggestionKey("ArrowDown", 0, -1)).toBeNull();
    expect(suggestionKey("Escape", 0, -1)).toBeNull();
    expect(suggestionKey("Enter", 3, -1)).toBeNull();
    expect(suggestionKey("Home", 3, 1)).toBeNull();
  });
});
