// @vitest-environment jsdom
// The shared `keep` prop passed by a plugin view's bridge parts (ui/plugins/Remote*.tsx) to the
// library's parts that honour it: a `ui-table` keeps its scroll, a `ui-disclosure` its fold by the
// splitter's rule, a `ui-findings` its folded groups, and a `ui-conflict` its choices, which the
// view hears again as `change` when the view is drawn anew.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { RuntimeDeps } from "../src/plugins/runtime";
import { FakeWorker } from "./fakes";
import { keptKeys, scrollBy, stubLayout } from "./keptLayout";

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

let unstub: () => void = () => undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  unstub = stubLayout();
});
afterAll(() => { unstub(); vi.unstubAllGlobals(); });

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; worker.posted = []; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };
const el = (id: string, tag: string, props: Record<string, unknown>, children: unknown[] = []) => ({ id, kind: "element", tag, props, events: [], children });
const scope = "papote.ui.element.ws:w/runner/shell.tab:r/";

/** Draws a fresh view holding `node`. */
async function draw(node: unknown): Promise<HTMLElement> {
  dispose?.();
  document.body.innerHTML = "";
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(RemoteView, { workspace: "w", plugin: "runner", pluginName: "Runner", path: "views/r.js", viewId: "r", slot: "shell.tab", context: {} }), host);
  await flush();
  worker.emit({ t: "mutations", records: [{ op: "insert", parent: "~", index: 0, node }] });
  await flush();
  return host;
}

describe("bridge parts that pass keep", () => {
  it("a table keeps its scroll", async () => {
    const table = el("t", "ui-table", { label: "Rows", columns: [{ label: "Name" }], keep: "rows" });
    scrollBy((await draw(table)).querySelector('[data-node="t"]') ?? document.body, 120);
    expect(keptKeys()).toEqual([`${scope}rows#scroll`]);
    expect((await draw(table)).querySelector('[data-node="t"]')?.scrollTop).toBe(120);
  });

  it("a disclosure keeps its fold, and a findings list its folded groups", async () => {
    const disclosure = el("d", "ui-disclosure", { label: "More", open: false, keep: "more" }, [el("x", "ui-text", {}, [])]);
    (await draw(disclosure)).querySelector<HTMLElement>('[data-node="d"] button')?.click();
    expect((await draw(disclosure)).querySelector('[data-node="d"] button')?.getAttribute("aria-expanded")).toBe("true");
    const groups = [{ key: "a", label: "a.ts", items: [{ key: "1", severity: "error", message: "Bad" }] }];
    const findings = el("f", "ui-findings", { label: "Problems", groups, keep: "problems" });
    const group = (await draw(findings)).querySelector<HTMLDetailsElement>('details[data-group="a"]');
    if (!group) throw new Error("no group");
    group.open = false;
    group.dispatchEvent(new Event("toggle"));
    expect((await draw(findings)).querySelector<HTMLDetailsElement>('details[data-group="a"]')?.open).toBe(false);
    expect(keptKeys()).toEqual([`${scope}more#open`, `${scope}problems#folded`]);
  });

  it("a conflict keeps its choices and tells the view again when drawn anew", async () => {
    // Two conflicts, one chosen: a partial set is kept (a complete one never is).
    const text = "<<<<<<< ours\nx\n=======\ny\n>>>>>>> theirs\n<<<<<<< ours\nm\n=======\nn\n>>>>>>> theirs\n";
    const conflict = { ...el("c", "ui-conflict", { label: "Conflicts", text, keep: "conflict:a.txt" }), events: ["change"] };
    const changes = () => worker.posted.filter((m) => JSON.stringify(m).includes('"change"'));
    (await draw(conflict)).querySelector<HTMLElement>('[data-conflict-action="theirs"]')?.click();
    const made = changes();
    expect(made).toHaveLength(1);
    expect(JSON.stringify(made)).not.toContain("restored");
    worker.posted = [];
    await draw(conflict);
    const told = changes();
    expect(told).toHaveLength(1);
    expect(JSON.stringify(told)).toContain('"restored":true');
    expect(JSON.stringify(told).replace(',"restored":true', "")).toBe(JSON.stringify(made));
  });
});
