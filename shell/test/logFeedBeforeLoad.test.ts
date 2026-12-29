// @vitest-environment jsdom
// A `ui-log`'s `log.feed` notices that come before the log widget's chunk has loaded are kept, and
// reach the log store once the widget is there.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { deliverViewEvent } from "../src/state/plugins";
import { RemoteLogNode } from "../src/ui/plugins/RemoteLogNode";
import type { Ctx } from "../src/ui/plugins/remoteCtx";

const gate = vi.hoisted(() => {
  let open = (): void => undefined;
  const opened = new Promise<void>((resolve) => { open = resolve; });
  return { opened, open };
});

vi.mock("../src/log/RemoteLog", async () => {
  await gate.opened;
  return await vi.importActual<typeof import("../src/log/RemoteLog")>("../src/log/RemoteLog");
});

beforeEach(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  document.body.innerHTML = "";
  vi.unstubAllGlobals();
});

describe("log feed before the widget loads", () => {
  it("lands in the log once the lazy widget has mounted", async () => {
    const ctx = {
      rt: { registerTarget: () => () => undefined, event: () => undefined },
      headingOffset: 0, root: () => undefined, el: () => undefined, setEl: () => undefined, domId: "v1", workspace: "w", plugin: "p", view: "tab:t",
    } as unknown as Ctx;
    const node = { id: "out", tag: "ui-log", props: { label: "Output", log: "run", feed: "log.feed" }, children: [] };
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => createComponent(RemoteLogNode, { node: node as unknown as Parameters<typeof RemoteLogNode>[0]["node"], ctx }), host);

    deliverViewEvent("w", "p", "log.feed", { log: "run", text: "early\n" });
    gate.open();

    const { logStore } = await import("../src/log/shared");
    const { logKey } = await import("../src/log/store");
    await vi.waitFor(() => {
      expect(logStore.open(logKey("w", "p", "run")).buffer.line(1)?.text).toBe("early");
    });
    dispose();
  });
});
