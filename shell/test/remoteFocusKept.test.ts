// @vitest-environment jsdom
// A focused button of a view, drawn through RemoteView from its worker's messages, stays the same
// element and keeps the focus while the view draws around it: a sibling inserted before or after
// it, content inserted before the stack that holds it, the first content of an empty stack beside
// it (the Demo panel's first roll). And what a `disabled` set then cleared in place does to it.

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

const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: unknown[] = []) => ({ id, kind: "element", tag, props, events: tag === "ui-button" ? ["press"] : [], children });
const roll = () => el("roll", "ui-button", { label: "Roll" });
/** What the view inserts: a button, so it is found drawn by its id. */
const other = (id: string) => el(id, "ui-button", { label: id });
const send = (records: unknown[]) => { worker.emit({ t: "mutations", records }); };
const drawn = (id: string): HTMLElement | null => document.querySelector<HTMLElement>(`[data-node="${id}"]`);

/** Draws `body` (a `ui-stack` holding the Roll button somewhere), focuses Roll, answers it. */
async function mount(body: unknown): Promise<HTMLButtonElement> {
  worker = new FakeWorker();
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "demo", pluginName: "Demo", path: "views/panel.js", viewId: "panel", slot: "shell.tab", context: {},
  }), host);
  await vi.waitFor(() => { expect(worker.onmessage).not.toBeNull(); });
  send([{ op: "insert", parent: "~", index: 0, node: body }]);
  await vi.waitFor(() => { expect(drawn("roll")).toBeInstanceOf(HTMLButtonElement); });
  const button = drawn("roll") as HTMLButtonElement;
  button.focus();
  expect(document.activeElement).toBe(button);
  return button;
}

/** After the view's message, Roll is the same element, still focused. */
async function expectKept(button: HTMLButtonElement, drawnId: string): Promise<void> {
  await vi.waitFor(() => { expect(drawn(drawnId)).not.toBeNull(); });
  expect(drawn("roll")).toBe(button);
  expect(button.isConnected).toBe(true);
  expect(document.activeElement).toBe(button);
}

describe("a focused button the view draws around", () => {
  it("keeps the focus when a sibling is inserted before it", async () => {
    const button = await mount(el("body", "ui-stack", {}, [roll()]));
    send([{ op: "insert", parent: "body", index: 0, node: other("t") }]);
    await expectKept(button, "t");
  });

  it("keeps the focus when a sibling is inserted after it", async () => {
    const button = await mount(el("body", "ui-stack", {}, [roll()]));
    send([{ op: "insert", parent: "body", index: 1, node: other("t") }]);
    await expectKept(button, "t");
  });

  it("keeps the focus when content is inserted before the stack that holds it", async () => {
    const button = await mount(el("body", "ui-stack", {}, [el("s", "ui-stack", {}, [roll()])]));
    send([{ op: "insert", parent: "body", index: 0, node: el("t", "ui-stack", {}, [other("t1")]) }]);
    await expectKept(button, "t1");
  });

  it("keeps the focus when the first content goes into an empty stack beside it (the first roll)", async () => {
    const button = await mount(el("body", "ui-stack", {}, [el("box", "ui-stack", {}, []), el("e", "ui-empty", { title: "No roll yet" }, [roll()])]));
    send([{ op: "insert", parent: "box", index: 0, node: el("r", "ui-stack", {}, [other("r1")]) }]);
    await expectKept(button, "r1");
    // The same again, Roll before the box rather than after it.
    dispose?.();
    document.body.innerHTML = "";
    const again = await mount(el("body", "ui-stack", {}, [el("e", "ui-empty", { title: "No roll yet" }, [roll()]), el("box", "ui-stack", {}, [])]));
    send([{ op: "insert", parent: "box", index: 0, node: el("r", "ui-stack", {}, [other("r1")]) }]);
    await expectKept(again, "r1");
  });

  it("keeps the element and its focus when it is disabled then enabled in place: held, not natively disabled", async () => {
    const button = await mount(el("body", "ui-stack", {}, [roll()]));
    send([{ op: "prop", id: "roll", name: "disabled", value: true }]);
    // heldDisabled.ts: a focused button disabled is drawn aria-disabled, never `disabled`, so no
    // engine's focus fixup takes the focus away.
    await vi.waitFor(() => { expect(button.getAttribute("aria-disabled")).toBe("true"); });
    expect(button.disabled).toBe(false);
    expect(drawn("roll")).toBe(button);
    expect(document.activeElement).toBe(button);
    send([{ op: "prop", id: "roll", name: "disabled", value: false }]);
    await vi.waitFor(() => { expect(button.hasAttribute("aria-disabled")).toBe(false); });
    expect(drawn("roll")).toBe(button);
    expect(document.activeElement).toBe(button);
  });
});
