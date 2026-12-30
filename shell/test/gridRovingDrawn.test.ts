// @vitest-environment jsdom
// A `roving` `ui-grid` (gridRoving.ts, RemoteGrid.tsx), drawn through RemoteView from its worker's
// messages: its buttons are one tab stop, the arrows, Home and End move among them, and a view that
// redraws the whole grid on a press keeps the focus on the cell of the same `key`.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";

let worker = new FakeWorker();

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

const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: unknown[] = [], events: string[] = tag === "ui-button" ? ["press"] : []) => ({ id, kind: "element", tag, props, events, children });
const button = (id: string, disabled = false) => el(id, "ui-button", { label: id, disabled });
const day = (p: string, key: string, buttons: unknown[]) => el(`${p}c-${key}`, "ui-grid-cell", { key }, [el(`${p}p-${key}`, "ui-panel", {}, buttons)]);

/**
 * 3 columns: a row of headings, then d1 (b1), d2 (b2a, b2b), d3 (b3), then d4 (b4, disabled), d5
 * (b5), d6 (b6). `p` prefixes every id, as a view's redraw makes new nodes.
 */
function grid(p: string, props: Record<string, unknown> = {}, events: string[] = []) {
  return el(`${p}g`, "ui-grid", { columns: 3, gap: 1, fold: false, roving: true, label: "December", ...props }, [
    el(`${p}h0`, "ui-divider"), el(`${p}h1`, "ui-divider"), el(`${p}h2`, "ui-divider"),
    day(p, "d1", [button(`${p}b1`)]),
    day(p, "d2", [button(`${p}b2a`), button(`${p}b2b`)]),
    day(p, "d3", [button(`${p}b3`)]),
    day(p, "d4", [button(`${p}b4`, true)]),
    day(p, "d5", [button(`${p}b5`)]),
    day(p, "d6", [button(`${p}b6`)]),
  ], events);
}

const send = (records: unknown[]) => { worker.emit({ t: "mutations", records }); };
const btn = (id: string): HTMLButtonElement => {
  const b = document.querySelector<HTMLButtonElement>(`button[data-node="${id}"]`);
  if (!b) throw new Error(`button ${id} is not drawn`);
  return b;
};
/** The buttons that are tab stops, by node id. */
const stops = () => [...document.querySelectorAll<HTMLButtonElement>("button[data-node]")].filter((b) => b.tabIndex === 0).map((b) => b.dataset.node);
const press = (target: HTMLElement, key: string, init: KeyboardEventInit = {}) => {
  const e = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
  target.dispatchEvent(e);
  return e;
};
const focused = () => (document.activeElement instanceof HTMLElement ? document.activeElement.dataset.node : undefined);

/** Draws the view with the grid under a `ui-stack` "body", as a tab draws its page. */
async function mount(props: Record<string, unknown> = {}, events: string[] = []) {
  worker = new FakeWorker();
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "calendar", pluginName: "Calendar", path: "views/tab.js", viewId: "tab", slot: "shell.tab", context: {},
  }), host);
  await vi.waitFor(() => { expect(worker.onmessage).not.toBeNull(); });
  send([{ op: "insert", parent: "~", index: 0, node: el("body", "ui-stack", {}, [grid("", props, events)]) }]);
  await vi.waitFor(() => { btn("b6"); if (props.roving !== false) expect(stops().length).toBe(1); });
}

describe("a roving grid, drawn", () => {
  it("is one tab stop: the cell `rovingKey` names, else the first button", async () => {
    await mount({ rovingKey: "d3" });
    expect(stops()).toEqual(["b3"]);
    expect(btn("b1").tabIndex).toBe(-1);
    dispose?.();
    document.body.innerHTML = "";
    await mount();
    expect(stops()).toEqual(["b1"]);
  });

  it("skips a disabled button, as a stop and as a move", async () => {
    await mount({ rovingKey: "d4" });
    expect(stops()).toEqual(["b1"]);
    btn("b5").focus();
    expect(press(btn("b5"), "ArrowLeft").defaultPrevented).toBe(true);
    expect(focused()).toBe("b3");
  });

  it("moves with the arrows, Home and End, follows the focus, and leaves an edge's key alone", async () => {
    await mount({ rovingKey: "d3" });
    btn("b3").focus();
    press(btn("b3"), "ArrowDown");
    expect(focused()).toBe("b6");
    expect(stops()).toEqual(["b6"]);
    press(btn("b6"), "ArrowLeft");
    expect(focused()).toBe("b5");
    press(btn("b5"), "Home", { ctrlKey: true });
    expect(focused()).toBe("b1");
    press(btn("b1"), "End");
    expect(focused()).toBe("b3");
    press(btn("b3"), "ArrowUp");
    expect(focused()).toBe("b3");
    expect(press(btn("b3"), "ArrowUp").defaultPrevented).toBe(false);
    expect(press(btn("b3"), "ArrowRight", { ctrlKey: true }).defaultPrevented).toBe(false);
    expect(press(btn("b3"), "ArrowRight", { shiftKey: true }).defaultPrevented).toBe(false);
  });

  it("keeps the focus on the cell of the same key when the view redraws the whole grid in one message", async () => {
    await mount({ rovingKey: "d3" });
    btn("b2b").focus();
    send([{ op: "remove", parent: "body", index: 0 }, { op: "insert", parent: "body", index: 0, node: grid("n-", { rovingKey: "d3" }) }]);
    // Taken while the message is drawn, before any task runs.
    expect(focused()).toBe("n-b2b");
    expect(document.querySelector('button[data-node="b2b"]')).toBeNull();
    btn("n-b5").focus();
    send([{ op: "remove", parent: "~", index: 0 }, { op: "insert", parent: "~", index: 0, node: el("body2", "ui-stack", {}, [grid("m-", { rovingKey: "d3" })]) }]);
    expect(focused()).toBe("m-b5");
    await vi.waitFor(() => { expect(stops()).toEqual(["m-b5"]); });
  });

  it("gives the focus to the new grid's stop when the redraw has no cell of the focused key", async () => {
    await mount({ rovingKey: "d3" });
    btn("b6").focus();
    const next = el("n-g", "ui-grid", { columns: 3, fold: false, roving: true, rovingKey: "e2", label: "January" }, [
      day("n-", "e1", [button("n-x1")]),
      day("n-", "e2", [button("n-x2")]),
    ]);
    send([{ op: "remove", parent: "body", index: 0 }, { op: "insert", parent: "body", index: 0, node: next }]);
    await vi.waitFor(() => { expect(focused()).toBe("n-x2"); });
    expect(stops()).toEqual(["n-x2"]);
  });

  it("keeps the focus on the same enabled button of a redrawn cell, past a disabled one", async () => {
    await mount({ rovingKey: "d3" });
    const d2 = (p: string) => day(p, "d2", [button(`${p}z`, true), button(`${p}y`), button(`${p}x`)]);
    send([{ op: "remove", parent: "g", index: 4 }, { op: "insert", parent: "g", index: 4, node: d2("a-") }]);
    btn("a-x").focus();
    send([{ op: "remove", parent: "g", index: 4 }, { op: "insert", parent: "g", index: 4, node: d2("b-") }]);
    expect(focused()).toBe("b-x");
  });

  it("does not take the focus for a cell that no longer holds it", async () => {
    await mount({ rovingKey: "d3" });
    btn("b5").focus();
    send([{ op: "remove", parent: "body", index: 0 }]);
    await Promise.resolve();
    send([{ op: "insert", parent: "body", index: 0, node: grid("n-", { rovingKey: "d3" }) }]);
    expect(focused()).not.toBe("n-b5");
  });

  it("moves the stop to the new `rovingKey`, unless the focus is in the grid", async () => {
    await mount({ rovingKey: "d3" });
    send([{ op: "prop", id: "g", name: "rovingKey", value: "d6" }]);
    expect(stops()).toEqual(["b6"]);
    btn("b1").focus();
    send([{ op: "prop", id: "g", name: "rovingKey", value: "d5" }]);
    expect(stops()).toEqual(["b1"]);
  });

  it("gives every button its tab stop and the keys back when `roving` goes", async () => {
    await mount({ rovingKey: "d3" });
    btn("b1").focus();
    send([{ op: "prop", id: "g", name: "roving", value: false }]);
    expect([...document.querySelectorAll("button[data-node][tabindex]")]).toEqual([]);
    expect(press(btn("b1"), "ArrowRight").defaultPrevented).toBe(false);
    expect(focused()).toBe("b1");
  });

  it("keeps the tab stop on the button focused when `roving` comes on", async () => {
    await mount({ rovingKey: "d3", roving: false });
    btn("b5").focus();
    send([{ op: "prop", id: "g", name: "roving", value: true }]);
    expect(stops()).toEqual(["b5"]);
  });

  it("moves the stop to the cell `rovingKey` names when cells' keys change in place", async () => {
    await mount({ rovingKey: "d3" });
    expect(stops()).toEqual(["b3"]);
    send([{ op: "prop", id: "c-d3", name: "key", value: "d9" }, { op: "prop", id: "c-d5", name: "key", value: "d3" }]);
    await vi.waitFor(() => { expect(stops()).toEqual(["b5"]); });
  });

  it("gives a lost focus to the stop of the grid it left, before the view's newer grid", async () => {
    await mount({ rovingKey: "d3" });
    send([{ op: "insert", parent: "body", index: 1, node: grid("s-", { rovingKey: "d1" }) }]);
    await vi.waitFor(() => { expect(stops()).toEqual(["b3", "s-b1"]); });
    btn("b5").focus();
    // The cell d5, the eighth child (after three headings and d1 to d4), goes for good.
    send([{ op: "remove", parent: "g", index: 7 }]);
    await vi.waitFor(() => { expect(focused()).toBe("b3"); });
  });

  it("counts and picks only the cell's own buttons, not a nested grid's", async () => {
    await mount({ rovingKey: "d3" });
    const nested = (p: string) => el(`${p}ng`, "ui-grid", { columns: 1 }, [button(`${p}in`)]);
    const d2 = (p: string, inner: boolean) => day(p, "d2", [...(inner ? [nested(p)] : []), button(`${p}y`), button(`${p}x`)]);
    const redraw = (node: unknown) => { send([{ op: "remove", parent: "g", index: 4 }, { op: "insert", parent: "g", index: 4, node }]); };
    redraw(d2("a-", true));
    // Recorded past the nested grid's button: the second of the cell's own.
    btn("a-x").focus();
    redraw(d2("b-", false));
    expect(focused()).toBe("b-x");
    // Picked past it.
    redraw(d2("c-", true));
    expect(focused()).toBe("c-x");
    // A nested grid's button is not the cell's to note: its focus is not moved to the cell's.
    btn("c-in").focus();
    redraw(d2("d-", true));
    await Promise.resolve();
    expect(["d-in", "d-y", "d-x"]).not.toContain(focused());
  });

  it("gives the focus a redrawn child outside a `ui-grid-cell` loses to the grid's stop", async () => {
    await mount({ rovingKey: "d3" });
    send([{ op: "insert", parent: "g", index: 3, node: button("w1") }]);
    await vi.waitFor(() => { btn("w1"); });
    btn("w1").focus();
    send([{ op: "remove", parent: "g", index: 3 }, { op: "insert", parent: "g", index: 3, node: button("w2") }]);
    await vi.waitFor(() => { expect(focused()).toBe("b3"); });
  });
});

/** The `page` events the view was sent. */
const pages = () => worker.posted.filter((m) => (m as { t: string; name?: string }).t === "event" && (m as { name: string }).name === "page")
  .map((m) => (m as { payload: unknown }).payload);
/** The view's answer: the whole grid redrawn, its ids prefixed `p`, naming `rovingKey`. */
const answer = (p: string, rovingKey: string) => {
  send([{ op: "remove", parent: "body", index: 0 }, { op: "insert", parent: "body", index: 0, node: grid(p, { rovingKey }, ["page"]) }]);
};

describe("a roving grid's Page Up and Page Down", () => {
  it("sends `page` with the focused button's cell key, Shift too, and takes the key only then", async () => {
    await mount({ rovingKey: "d3" }, ["page"]);
    btn("b5").focus();
    expect(press(btn("b5"), "PageDown").defaultPrevented).toBe(true);
    expect(press(btn("b5"), "PageUp", { shiftKey: true }).defaultPrevented).toBe(true);
    for (const mod of ["ctrlKey", "altKey", "metaKey"]) expect(press(btn("b5"), "PageDown", { [mod]: true }).defaultPrevented).toBe(false);
    const taken = new KeyboardEvent("keydown", { key: "PageDown", bubbles: true, cancelable: true });
    taken.preventDefault();
    btn("b5").dispatchEvent(taken);
    expect(pages()).toEqual([{ key: "d5", step: 1, shift: false }, { key: "d5", step: -1, shift: true }]);
  });

  it("leaves the keys to the browser when the view does not listen, or the cell has no key", async () => {
    await mount({ rovingKey: "d3" });
    btn("b3").focus();
    expect(press(btn("b3"), "PageDown").defaultPrevented).toBe(false);
    dispose?.();
    document.body.innerHTML = "";
    await mount({ rovingKey: "d3" }, ["page"]);
    send([{ op: "insert", parent: "g", index: 3, node: button("w1") }]);
    await vi.waitFor(() => { btn("w1"); });
    btn("w1").focus();
    expect(press(btn("w1"), "PageUp").defaultPrevented).toBe(false);
    expect(pages()).toEqual([]);
  });

  it("gives the focus to the cell the answer's `rovingKey` names, though the new grid holds the old key", async () => {
    await mount({ rovingKey: "d3" }, ["page"]);
    btn("b3").focus();
    press(btn("b3"), "PageDown");
    answer("n-", "d6");
    await vi.waitFor(() => { expect(focused()).toBe("n-b6"); });
    expect(stops()).toEqual(["n-b6"]);
    // Answered: the next redraw of the same kind keeps the focused key, as a press does.
    answer("m-", "d1");
    expect(focused()).toBe("m-b6");
  });

  it("waits past a redraw that keeps `rovingKey`, and follows an answer drawn in place", async () => {
    await mount({ rovingKey: "d3" }, ["page"]);
    btn("b3").focus();
    press(btn("b3"), "PageUp");
    answer("n-", "d3");
    expect(focused()).toBe("n-b3");
    send([{ op: "prop", id: "n-g", name: "rovingKey", value: "d5" }]);
    await vi.waitFor(() => { expect(focused()).toBe("n-b5"); });
  });

  it("follows each answer of pages sent before the first came", async () => {
    await mount({ rovingKey: "d3" }, ["page"]);
    btn("b3").focus();
    press(btn("b3"), "PageDown");
    press(btn("b3"), "PageDown");
    answer("n-", "d6");
    await vi.waitFor(() => { expect(focused()).toBe("n-b6"); });
    answer("m-", "d1");
    await vi.waitFor(() => { expect(focused()).toBe("m-b1"); });
  });

  it("forgets the page when the person moves the focus first", async () => {
    await mount({ rovingKey: "d3" }, ["page"]);
    btn("b3").focus();
    press(btn("b3"), "PageDown");
    press(btn("b3"), "ArrowLeft");
    expect(focused()).toBe("b2b");
    answer("n-", "d6");
    expect(focused()).toBe("n-b2b");
    await Promise.resolve();
    expect(focused()).toBe("n-b2b");
  });
});
