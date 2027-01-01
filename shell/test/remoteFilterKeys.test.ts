// @vitest-environment jsdom
// A view's `search` text field over its list (RemoteTextField.tsx, ui/lib/filterList.ts; QA: in
// Git's branch switcher ArrowDown in "Filter branches" did nothing): ArrowDown, with no suggestions
// open, moves to the list after it, whose own keys go on; a plain field keeps its ArrowDown, and a
// search field with no list after it too.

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
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };
type Wire = { id: string; kind: "element"; tag: string; props: Record<string, unknown>; events: string[]; children: Wire[] };
const el = (id: string, tag: string, props: Record<string, unknown> = {}, children: Wire[] = [], events: string[] = []): Wire => ({ id, kind: "element", tag, props, events, children });

async function draw(field: Record<string, unknown>, withList = true, apart = false): Promise<HTMLInputElement> {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, {
    workspace: "w", plugin: "git", pluginName: "Git", path: "views/branch.js", viewId: "branch", slot: "shell.status", context: {},
  }), host);
  await flush();
  const list = el("l", "ui-listbox", { label: "Branches", value: "feature/one", options: [{ value: "main", label: "main" }, { value: "feature/one", label: "feature/one" }] }, [], ["change"]);
  const input = el("f", "ui-text-field", { label: "Filter branches", labelHidden: true, ...field }, [], ["input"]);
  // `apart`: the field in a stack of its own, the list in another one of the view.
  const stack = apart
    ? el("s", "ui-stack", {}, [el("s1", "ui-stack", {}, [input]), el("s2", "ui-stack", {}, [list])])
    : el("s", "ui-stack", {}, [input, ...(withList ? [list] : [])]);
  worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node: stack }] });
  await flush();
  const drawn = host.querySelector<HTMLInputElement>('input[data-node="f"]');
  if (!drawn) throw new Error("no field");
  return drawn;
}
const arrowDown = (el: HTMLElement) => el.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true, cancelable: true }));

describe("ArrowDown in a view's filter field", () => {
  it("moves to the list after it, on its current option", async () => {
    const input = await draw({ search: true });
    input.focus();
    expect(arrowDown(input)).toBe(false);
    expect(document.activeElement?.getAttribute("data-value")).toBe("feature/one");
  });

  it("is the field's own in a field that is no filter, or with no list after it", async () => {
    const plain = await draw({});
    plain.focus();
    expect(arrowDown(plain)).toBe(true);
    expect(document.activeElement).toBe(plain);
    dispose?.();
    document.body.innerHTML = "";
    const alone = await draw({ search: true }, false);
    alone.focus();
    expect(arrowDown(alone)).toBe(true);
    expect(document.activeElement).toBe(alone);
  });

  it("never reaches a list of another group of the view", async () => {
    const input = await draw({ search: true }, true, true);
    input.focus();
    expect(arrowDown(input)).toBe(true);
    expect(document.activeElement).toBe(input);
  });
});
