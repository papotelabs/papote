// @vitest-environment jsdom
// A `ui-list-item`'s `marks` drawn by the bridge (RemoteList.tsx, RemoteData.tsx, MarkedText.tsx) in
// a `ui-list`, a `ui-tree` and a `ui-item-list`: each kept range a <mark>, the label's text the same,
// a row without marks drawn as before, marks set, changed and removed by `prop`, hostile ones
// skipped, and the row's own state (dim, selected, tone, typeahead) kept.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

const worker = new FakeWorker();

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/state/plugins")>()),
  viewDeps: (): RuntimeDeps => ({
    load: () => Promise.resolve("// view"),
    spawn: () => worker,
    call: () => Promise.resolve(null),
    setTimer: () => 1,
    clearTimer: () => undefined,
    later: () => undefined,
  }),
  listenToViewEvents: () => () => undefined,
  reloadsOf: () => 0,
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: undefined }),
  forgetViews: () => undefined,
}));

const { RemoteView } = await import("../src/ui/plugins/RemoteView");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; worker.posted = []; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

type Wire = { id: string; kind: "element"; tag: string; props: Record<string, unknown>; events: string[]; children: Wire[] };
const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: Wire[] = [], events: string[] = []): Wire => ({ id, kind: "element", tag, props, events, children });

async function mount(node: Wire) {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "p", pluginName: "P", path: "views/tab.js", viewId: "tab", slot: "shell.tab", context: {},
  }), host);
  await flush();
  worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node }] });
  await flush();
  return host;
}

const setProp = async (id: string, name: string, value: unknown) => {
  worker.emit({ t: "mutations", records: [{ op: "prop", id, name, value }] });
  await flush();
};

/** The errors the shell sent back to the view. */
const refusals = () => worker.posted.filter((m) => (m as { t: string }).t === "error");

const need = <T extends Element>(found: T | null, what: string): T => {
  if (!found) throw new Error(`no ${what}`);
  return found;
};

/** A row's label span: the one holding the label's text. */
const labelOf = (host: HTMLElement, index: number) => need(host.querySelector<HTMLElement>(`[data-index="${String(index)}"] > span.truncate`), `label ${String(index)}`);
const marked = (span: Element) => [...span.querySelectorAll("mark")].map((m) => m.textContent);

const LINE = "take_count(\"searchMaxMatches\", 1)";
const rows = () => [
  el("r0", "ui-list-item", { index: 0, key: "a", label: LINE, marks: [[12, 28]] }),
  el("r1", "ui-list-item", { index: 1, key: "b", label: "no match here" }),
  el("r2", "ui-list-item", { index: 2, key: "c", label: "ab ab ab", marks: [[0, 2], [3, 5], [6, 8]], dim: true, tone: "warning" }),
];

describe("marks in a ui-list", () => {
  it("draws each range as a <mark>, keeps the label's text and name, and a row without marks as before", async () => {
    const host = await mount(el("L", "ui-list", { count: 3, label: "Results", selected: ["a"] }, rows(), ["select"]));
    expect(refusals()).toEqual([]);
    const first = labelOf(host, 0);
    expect(marked(first)).toEqual(["searchMaxMatches"]);
    expect(first.textContent).toBe(LINE);
    expect(need(first.closest("[role=option]"), "row").textContent).toBe(LINE);
    expect(first.querySelector("mark")?.className).toContain("bg-pending-bg");
    // Selected, it is still marked.
    expect(first.closest("[role=option]")?.getAttribute("aria-selected")).toBe("true");
    // No marks: the bare text, no element inside.
    const plain = labelOf(host, 1);
    expect(plain.childNodes).toHaveLength(1);
    expect(plain.firstChild?.nodeType).toBe(Node.TEXT_NODE);
    expect(plain.textContent).toBe("no match here");
    // Several marks, on a dim toned row: both kept.
    const third = labelOf(host, 2);
    expect(marked(third)).toEqual(["ab", "ab", "ab"]);
    expect(third.textContent).toBe("ab ab ab");
    expect(third.dataset.tone).toBe("warning");
    expect(third.closest("[data-dim]")).not.toBeNull();
  });

  it("follows marks set, changed and removed, and a label changed under them", async () => {
    const host = await mount(el("L", "ui-list", { count: 3, label: "Results" }, rows()));
    await setProp("r1", "marks", [[3, 8]]);
    expect(marked(labelOf(host, 1))).toEqual(["match"]);
    await setProp("r1", "marks", [[0, 2], [9, 13]]);
    expect(marked(labelOf(host, 1))).toEqual(["no", "here"]);
    await setProp("r1", "label", "no");
    expect(marked(labelOf(host, 1))).toEqual(["no"]);
    expect(labelOf(host, 1).textContent).toBe("no");
    await setProp("r1", "marks", null);
    const plain = labelOf(host, 1);
    expect(plain.querySelector("mark")).toBeNull();
    expect(plain.childNodes).toHaveLength(1);
    expect(plain.textContent).toBe("no");
  });

  it("skips hostile marks without a refusal, and draws the label whole", async () => {
    const host = await mount(el("L", "ui-list", { count: 1, label: "Results" }, [el("r0", "ui-list-item", { index: 0, key: "a", label: "a😀b" })]));
    for (const value of ["<b>x</b>", 7, { from: 0, to: 1 }, [[0, 99]], [["<img>", 1]], [[2, 1]]]) {
      await setProp("r0", "marks", value);
      expect(labelOf(host, 0).querySelector("mark")).toBeNull();
      expect(labelOf(host, 0).textContent).toBe("a😀b");
    }
    // A range inside the emoji grows to hold it whole.
    await setProp("r0", "marks", [[2, 3]]);
    expect(marked(labelOf(host, 0))).toEqual(["😀"]);
    expect(refusals()).toEqual([]);
    expect(document.querySelector("img")).toBeNull();
  });
});

describe("marks in a ui-tree and a ui-item-list", () => {
  it("draws them on a tree's rows, and type-ahead still reads the label", async () => {
    const items = [
      el("f", "ui-list-item", { index: 0, key: "f", label: "tools.rs", depth: 0, expandable: true, expanded: true }),
      el("l", "ui-list-item", { index: 1, key: "l", label: "23  let max = searchMaxMatches;", depth: 1, marks: [[14, 30]] }),
    ];
    const host = await mount(el("T", "ui-tree", { count: 2, label: "Results", typeahead: true }, items, ["select"]));
    const line = labelOf(host, 1);
    expect(line.closest("[role=treeitem]")).not.toBeNull();
    expect(marked(line)).toEqual(["searchMaxMatches"]);
    const tree = need(host.querySelector<HTMLElement>("[role=tree]"), "tree");
    tree.dispatchEvent(new KeyboardEvent("keydown", { key: "2", bubbles: true, cancelable: true }));
    await flush();
    expect(tree.getAttribute("aria-activedescendant")).toMatch(/-row-1$/);
  });

  it("draws them on an item list's label", async () => {
    const host = await mount(el("I", "ui-item-list", { label: "Hits" }, [
      el("a", "ui-list-item", { key: "a", label: "open the file", marks: [[9, 13]], detail: "src" }),
      el("b", "ui-list-item", { key: "b", label: "plain" }),
    ]));
    const marks = [...host.querySelectorAll("mark")].map((m) => m.textContent);
    expect(marks).toEqual(["file"]);
    expect(host.textContent).toContain("open the file");
    expect(host.textContent).toContain("plain");
  });
});
