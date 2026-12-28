// @vitest-environment jsdom
// What a view's controls gained (ui/plugins/RemoteControls.tsx, RemoteTabs.tsx): `ui-checkbox`'s
// `done` (its label struck through and muted), `ui-icon-button`'s `autoFocus` (under the focus
// gate, as a text field's), and `ui-tabs`' "+" on any look when the view listens to `add`, beside
// the picker when `collapse` has folded the strip.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { Checkbox } from "../src/ui/lib/fields";
import { COMPONENTS } from "../../packages/plugin/src/componentSpecs";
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

/** How wide the view's root is drawn, in px: under 48rem it is compact. */
let rootWidth = 1200;

beforeAll(() => {
  // A size observer tells at once, as a browser does when it starts observing.
  vi.stubGlobal("ResizeObserver", class {
    constructor(private readonly tell: (entries: { target: Element; contentRect: DOMRect; contentBoxSize: { inlineSize: number; blockSize: number }[] }[]) => void) {}
    observe(target: Element): void {
      queueMicrotask(() => { this.tell([{ target, contentRect: new DOMRect(0, 0, rootWidth, 100), contentBoxSize: [{ inlineSize: rootWidth, blockSize: 100 }] }]); });
    }
    unobserve(): void { /* none */ }
    disconnect(): void { /* none */ }
  });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.spyOn(Element.prototype, "getBoundingClientRect").mockImplementation(() => new DOMRect(0, 0, rootWidth, 30));
  // jsdom draws nothing: every element counts as drawn, so autoFocus may run.
  vi.spyOn(Element.prototype, "getClientRects").mockImplementation(() => [new DOMRect(0, 0, 10, 10)] as unknown as DOMRectList);
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; worker.posted = []; rootWidth = 1200; });

type Wire = { id: string; kind: "element"; tag: string; props: Record<string, unknown>; events: string[]; children: Wire[] };
const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: Wire[] = [], events: string[] = []): Wire => ({ id, kind: "element", tag, props, events, children });

async function mount(...nodes: Wire[]): Promise<HTMLElement> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "p", pluginName: "P", path: "views/tab.js", viewId: "tab", slot: "shell.tab", context: {},
  }), host);
  await vi.waitFor(() => { expect(worker.kinds()).toContain("init"); });
  worker.emit({ t: "mutations", records: nodes.map((node, index) => ({ op: "insert", parent: "~", index, node })) });
  await vi.waitFor(() => { expect(host.querySelector(`[data-node="${nodes[0]?.id ?? ""}"]`)).not.toBeNull(); });
  return host;
}

const frame = () => new Promise<void>((resolve) => { requestAnimationFrame(() => { resolve(); }); });
const events = (name: string) => worker.posted.filter((m) => (m as { t?: string; name?: string }).t === "event" && (m as { name?: string }).name === name);

describe("ui-checkbox done", () => {
  it("is in the spec, and strikes the label through in the muted colour, framed or not", async () => {
    expect(COMPONENTS["ui-checkbox"].props).toContain("done");
    const host = await mount(el("c", "ui-checkbox", { label: "Write the changelog", checked: true, done: true }), el("d", "ui-checkbox", { label: "Tag", detail: "v1", done: true }), el("e", "ui-checkbox", { label: "Ship" }));
    const struck = [...host.querySelectorAll(".ui-done")].map((s) => s.textContent);
    expect(struck).toEqual(["Write the changelog", "Tag"]);
    for (const s of host.querySelectorAll(".ui-done")) expect(s.className).toContain("line-through");
    expect(host.querySelector("[data-node=e]")?.closest("label")?.querySelector(".ui-done")).toBeNull();
  });

  it("changes nothing without the prop", () => {
    dispose = render(() => createComponent(Checkbox, { label: "Ship" }), document.body);
    expect(document.querySelector(".ui-done")).toBeNull();
  });
});

describe("ui-icon-button autoFocus", () => {
  it("is in the spec, and focuses the button once inserted, from nothing", async () => {
    expect(COMPONENTS["ui-icon-button"].props).toContain("autoFocus");
    const host = await mount(el("b", "ui-icon-button", { icon: "pencil", label: "Edit", autoFocus: true }, [], ["press"]));
    await vi.waitFor(() => { expect(document.activeElement).toBe(host.querySelector("[data-node=b]")); });
  });

  it("does not take the focus from a field outside the view", async () => {
    const outside = document.createElement("input");
    document.body.append(outside);
    outside.focus();
    const host = await mount(el("b", "ui-icon-button", { icon: "pencil", label: "Edit", autoFocus: true }, [], ["press"]));
    await frame();
    await frame();
    expect(host.querySelector("[data-node=b]")).not.toBeNull();
    expect(document.activeElement).toBe(outside);
  });
});

describe("ui-tabs add", () => {
  const strip = (props: Record<string, unknown>, events: string[]) => el("s", "ui-tabs", { label: "Dashboards", ...props }, [el("t1", "ui-tab", { key: "a", label: "Release", current: true })], ["select", ...events]);

  it("draws a + after the strip on the default look when the view listens, and sends add", async () => {
    const host = await mount(strip({ addLabel: "New dashboard" }, ["add"]));
    const add = host.querySelector<HTMLButtonElement>('[data-action="add-tab"]');
    expect(add?.getAttribute("aria-label")).toBe("New dashboard");
    expect(host.querySelector('[role="tablist"]')?.contains(add)).toBe(false);
    add?.click();
    await vi.waitFor(() => { expect(events("add")).toHaveLength(1); });
  });

  it("draws none when the view does not listen to add", async () => {
    const host = await mount(strip({ addLabel: "New dashboard" }, []));
    expect(host.querySelector('[data-action="add-tab"]')).toBeNull();
  });

  it("stands beside the picker when collapse has folded the strip", async () => {
    rootWidth = 300;
    const host = await mount(strip({ collapse: true, addLabel: "New dashboard" }, ["add"]));
    await vi.waitFor(() => { expect(host.querySelector('[role="tablist"]')).toBeNull(); });
    const add = host.querySelector<HTMLButtonElement>('[data-action="add-tab"]');
    expect(add?.getAttribute("aria-label")).toBe("New dashboard");
    expect(add?.closest(".ui-tabs-picker")?.querySelector("[data-node=s]")).not.toBeNull();
    add?.click();
    await vi.waitFor(() => { expect(events("add")).toHaveLength(1); });
  });
});
