// @vitest-environment jsdom
// The screencast's held input, drawn (ui/lib/Screencast.tsx): a key still down when the page goes
// away (Ctrl+W or Ctrl+Tab away from a browser tab) is released in the headless page before the
// stream stops, not after the reader is disposed, when nothing can be sent.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { ScreencastPort, ScreencastReader } from "../src/state/screencast";
import { Screencast } from "../src/ui/lib/Screencast";
import { settle } from "./fakes";

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => { document.body.innerHTML = ""; });

/** A connection that starts stream 7 on a live page and answers every other call. */
function fakePort() {
  const calls: { method: string; params: Record<string, unknown> }[] = [];
  const port = {
    isReady: () => true,
    request: (method: string, params: Record<string, unknown>) => {
      calls.push({ method, params });
      return Promise.resolve(method === "screencast.start" ? { stream: 7, live: true } : {});
    },
    onScreencastFrame: () => () => undefined,
    onScreencastLive: () => () => undefined,
  } as unknown as ScreencastPort;
  return { port, calls };
}

describe("a key held when the screencast goes", () => {
  it("is released before the stream stops", async () => {
    const { port, calls } = fakePort();
    let reader: ScreencastReader | undefined;
    const host = document.createElement("div");
    document.body.append(host);
    const dispose = render(() => createComponent(Screencast, {
      port, workspace: "dev", plugin: "browser", view: "shell.tab:browser", page: "person", interactive: true,
      reader: (r) => { reader = r; },
    }), host);
    // jsdom lays nothing out: the box's size comes from here.
    reader?.setSize({ width: 800, height: 600 });
    reader?.setVisible(true);
    await settle();
    expect(reader?.state.live).toBe(true);

    const box = host.querySelector<HTMLElement>("[data-screencast]");
    if (!box) throw new Error("no box");
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Control", code: "ControlLeft", ctrlKey: true, bubbles: true, cancelable: true }));
    const keys = () => calls.filter((c) => c.method === "screencast.key").map((c) => c.params.kind);
    expect(keys()).toEqual(["down"]);

    dispose();
    expect(keys()).toEqual(["down", "up"]);
    const order = calls.map((c) => c.method);
    expect(order.lastIndexOf("screencast.key")).toBeLessThan(order.lastIndexOf("screencast.stop"));
  });
});
