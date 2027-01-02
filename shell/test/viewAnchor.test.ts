// @vitest-environment jsdom
// The shared `anchor` prop of the `ui-*` components (wiki: Show links, "Plugin tabs"): the tree
// takes it on every tag and refuses a bad one as a bad prop; the shell marks the node's root
// element `data-anchor="<plugin>.<anchor>"`, so a view can only mark under its own name.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { ANCHOR_PATTERN, SHARED_PROPS, componentSpec, sharedPropFault, takesProp } from "@papote/plugin";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { ViewTree } from "../src/plugins/tree";
import { anchorOf } from "../src/ui/plugins/remoteCtx";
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
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };
const button = (props: Record<string, unknown>) => ({ id: "b", kind: "element", tag: "ui-button", props: { label: "Add", ...props }, events: [], children: [] });

describe("the anchor prop in the contract", () => {
  it("is shared by every tag, listed once", () => {
    expect(SHARED_PROPS).toEqual(["anchor", "keep"]);
    const spec = componentSpec("ui-divider");
    expect(spec && takesProp(spec, "anchor")).toBe(true);
    expect(spec && takesProp(spec, "colour")).toBe(false);
    expect(ANCHOR_PATTERN.test("add-script")).toBe(true);
    expect(spec && sharedPropFault(spec, "anchor", "a.b")).not.toBeNull();
    expect(spec && sharedPropFault(spec, "anchor", null)).toBeNull();
  });
});

describe("the anchor prop in the tree", () => {
  it("takes a good anchor on insert and on a prop record, and removes it with null", () => {
    const tree = new ViewTree();
    expect(tree.apply([{ op: "insert", parent: "~", index: 0, node: button({ anchor: "add-script" }) }])).toEqual([]);
    expect(tree.apply([{ op: "prop", id: "b", name: "anchor", value: "save_2" }])).toEqual([]);
    expect(tree.apply([{ op: "prop", id: "b", name: "anchor", value: null }])).toEqual([]);
  });

  it("refuses an anchor out of its charset or length as a bad prop", () => {
    for (const anchor of ["files.explorer", "", "a b", "x".repeat(65), 3, '"]']) {
      const tree = new ViewTree();
      expect(tree.apply([{ op: "insert", parent: "~", index: 0, node: button({ anchor }) }])[0]?.code, String(anchor)).toBe("bad-prop");
    }
    const tree = new ViewTree();
    tree.apply([{ op: "insert", parent: "~", index: 0, node: button({}) }]);
    expect(tree.apply([{ op: "prop", id: "b", name: "anchor", value: "other.place" }])[0]?.code).toBe("bad-prop");
  });

  it("is written under the view's own plugin", () => {
    expect(anchorOf("runner", "ui-button", "add-script")).toBe("runner.add-script");
    expect(anchorOf("runner", "ui-button", "files.explorer")).toBeUndefined();
    expect(anchorOf("runner", "ui-button", 4)).toBeUndefined();
    // A popover's own anchor is the node it opens at, never a place.
    expect(anchorOf("runner", "ui-popover", "b")).toBeUndefined();
  });

  it("leaves a popover's own anchor, a node's id, as it was", () => {
    const tree = new ViewTree();
    expect(tree.apply([
      { op: "insert", parent: "~", index: 0, node: button({}) },
      { op: "insert", parent: "~", index: 1, node: { id: "p", kind: "element", tag: "ui-popover", props: { anchor: "b", label: "More" }, events: [], children: [] } },
    ])).toEqual([]);
  });
});

describe("the anchor prop drawn", () => {
  it("marks the node's element, follows a change and goes when removed", async () => {
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(RemoteView, {
      workspace: "w", plugin: "runner", pluginName: "Runner", path: "views/runner.js", viewId: "runner", slot: "shell.tab", context: {},
    }), host);
    await flush();
    worker.emit({ t: "mutations", records: [
      { op: "insert", parent: "~", index: 0, node: { id: "s", kind: "element", tag: "ui-stack", props: { anchor: "list" }, events: [], children: [button({ anchor: "add-script" })] } },
    ] });
    await flush();
    const el = host.querySelector('[data-node="b"]');
    expect(el?.getAttribute("data-anchor")).toBe("runner.add-script");
    expect(host.querySelector('[data-node="s"]')?.getAttribute("data-anchor")).toBe("runner.list");
    worker.emit({ t: "mutations", records: [{ op: "prop", id: "b", name: "anchor", value: "save" }] });
    await flush();
    expect(el?.getAttribute("data-anchor")).toBe("runner.save");
    worker.emit({ t: "mutations", records: [{ op: "prop", id: "b", name: "anchor", value: null }] });
    await flush();
    expect(el?.hasAttribute("data-anchor")).toBe(false);
  });
});
