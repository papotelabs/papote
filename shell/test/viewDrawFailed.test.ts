// @vitest-environment jsdom
// A plugin's view whose tree throws while it is drawn (RemoteView.tsx): the throw stays in the
// view's slot, which shows that the view failed, with Reload, and its worker is stopped (wiki:
// Plugin runtime, "A loop or crash costs only its slot"), rather than escaping to the page.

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
  // Known, and lending no page view: the view runs in its worker.
  usePlugins: () => () => ({ status: "ready", error: null, errorCode: null, data: undefined }),
  forgetViews: () => undefined,
}));

// A part whose reader throws, as one did with a time out of `Date`'s range.
vi.mock("../src/ui/lib/git/gitModel", async (importOriginal) => ({
  ...(await importOriginal<typeof import("../src/ui/lib/git/gitModel")>()),
  commitsOf: () => { throw new RangeError("Invalid time value"); },
}));

const { RemoteView } = await import("../src/ui/plugins/RemoteView");

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
  vi.stubGlobal("IntersectionObserver", class { observe(): void { /* none */ } unobserve(): void { /* none */ } disconnect(): void { /* none */ } });
});

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const flush = async () => { for (let i = 0; i < 5; i++) await new Promise((r) => setTimeout(r, 0)); };

describe("a view whose tree throws while drawn", () => {
  it("shows the failure in its slot, with Reload, and stops its worker", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(RemoteView, {
      workspace: "w", plugin: "git", pluginName: "Git", path: "views/log.js", viewId: "log", slot: "shell.tab", context: {},
    }), host);
    await flush();
    worker.emit({ t: "mutations", records: [
      { op: "insert", parent: "~", index: 0, node: { id: "c", kind: "element", tag: "ui-commit-list", props: { label: "History", commits: [] }, events: [], children: [] } },
    ] });
    await flush();
    const failed = host.querySelector("[role=alert]");
    expect(failed?.textContent).toContain("Git's view failed");
    expect(failed?.textContent).toContain("Invalid time value");
    expect(host.querySelector('[data-action="reload-view"]')).not.toBeNull();
    expect(worker.terminated).toBe(true);
  });
});
