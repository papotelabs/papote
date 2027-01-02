// @vitest-environment jsdom
// The shared `keep` prop drawn in a plugin view (ui/plugins/RemoteView.tsx, RemoteChoices.tsx,
// RemoteDisplay.tsx): the tree refuses a bad name; a `ui-splitter` keeps the share the person set
// (the view's `value` is where it starts, a later `value` of the view wins again); a `ui-scroll`
// keeps its offsets and puts them back once its content is tall enough; a card keeps under its
// conversation.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { ViewTree } from "../src/plugins/tree";
import { LinkScopeContext } from "../src/ui/links/linkContext";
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
const el = (id: string, tag: string, props: Record<string, unknown>, children: unknown[] = []) => ({ id, kind: "element", tag, props, events: [], children });
const splitter = (value: number) => el("sp", "ui-splitter", { label: "Panes", value, keep: "panes" }, [el("a", "ui-stack", {}), el("b", "ui-stack", {})]);

/** Draws a fresh view of `runner`, in a conversation when `conversation` is given. */
async function draw(slot: "shell.tab" | "conversation.card", conversation: string | null = null): Promise<HTMLElement> {
  const host = document.createElement("div");
  document.body.append(host);
  const view = () => createComponent(RemoteView, { workspace: "w", plugin: "runner", pluginName: "Runner", path: "views/r.js", viewId: "r", slot, context: {} });
  dispose = render(() => (conversation === null ? view() : createComponent(LinkScopeContext.Provider, {
    value: { workspace: () => "w", conversation: () => conversation, plugins: () => undefined },
    get children() { return view(); },
  })), host);
  await flush();
  return host;
}

const keys = () => Object.keys(localStorage).filter((k) => k.startsWith("papote.ui.")).sort();
const separator = (host: HTMLElement) => host.querySelector<HTMLElement>('[role="separator"]');

describe("the keep prop in the tree", () => {
  it("takes a name of up to 200 characters and refuses a control character, on insert and as a prop", () => {
    const tree = new ViewTree();
    expect(tree.apply([{ op: "insert", parent: "~", index: 0, node: el("s", "ui-scroll", { label: "L", keep: "scroll:src/a b.ts" }) }])).toEqual([]);
    expect(tree.apply([{ op: "prop", id: "s", name: "keep", value: "x".repeat(201) }])[0]?.code).toBe("bad-prop");
    expect(new ViewTree().apply([{ op: "insert", parent: "~", index: 0, node: el("s", "ui-scroll", { label: "L", keep: "a\nb" }) }])[0]?.code).toBe("bad-prop");
  });
});

describe("a kept ui-splitter", () => {
  it("keeps the share the person set, wins over the view's value when drawn again, and yields to a new one", async () => {
    let host = await draw("shell.tab");
    worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: splitter(40) }] });
    await flush();
    separator(host)?.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
    const set = Number(separator(host)?.getAttribute("aria-valuenow"));
    expect(set).not.toBe(40);
    expect(keys()).toEqual(["papote.ui.element.ws:w/runner/shell.tab:r/panes#share"]);
    dispose?.();

    host = await draw("shell.tab");
    worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: splitter(40) }] });
    await flush();
    expect(Number(separator(host)?.getAttribute("aria-valuenow"))).toBe(set);
    worker.emit({ t: "mutations", records: [{ op: "prop", id: "sp", name: "value", value: 55 }] });
    await flush();
    expect(separator(host)?.getAttribute("aria-valuenow")).toBe("55");
    expect(keys()).toEqual([]);
  });

  it("in a conversation's card keeps under that conversation", async () => {
    const host = await draw("conversation.card", "c_1");
    worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: splitter(40) }] });
    await flush();
    separator(host)?.dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
    expect(keys()).toEqual(["papote.ui.element.conv:c_1/runner/conversation.card:r/panes#share"]);
  });
});

describe("a kept ui-scroll", () => {
  /** Gives the drawn box a height and a settable place (jsdom lays nothing out). */
  const sized = (box: HTMLElement, content: () => number) => {
    let top = 0;
    Object.defineProperty(box, "clientHeight", { value: 100, configurable: true });
    Object.defineProperty(box, "scrollHeight", { get: content, configurable: true });
    Object.defineProperty(box, "scrollTop", { get: () => top, set: (v: number) => { top = v; }, configurable: true });
  };
  const scroll = (children: unknown[] = []) => el("sc", "ui-scroll", { label: "Log", keep: "log" }, children);

  it("keeps its offsets as the person scrolls, and puts them back once the content is tall enough", async () => {
    let host = await draw("shell.tab");
    worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: scroll() }] });
    await flush();
    let box = host.querySelector<HTMLElement>('[data-node="sc"]');
    if (!box) throw new Error("no box");
    sized(box, () => 1000);
    box.scrollTop = 240;
    box.dispatchEvent(new Event("scroll"));
    window.dispatchEvent(new Event("pagehide"));
    expect(keys()).toEqual(["papote.ui.element.ws:w/runner/shell.tab:r/log#scroll"]);
    dispose?.();

    host = await draw("shell.tab");
    let content = 0;
    worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: scroll() }] });
    await flush();
    box = host.querySelector<HTMLElement>('[data-node="sc"]');
    if (!box) throw new Error("no box");
    sized(box, () => content);
    // The rows arrive: the place is tried again, and reached.
    content = 1000;
    worker.emit({ t: "mutations", records: [{ op: "insert", parent: "sc", index: 0, node: el("t", "ui-text", {}, []) }] });
    await flush();
    expect(box.scrollTop).toBe(240);
  });
});
