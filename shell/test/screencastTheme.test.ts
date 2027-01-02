// @vitest-environment jsdom
// The screencast follows Papote's theme (ui/lib/Screencast.tsx): `screencast.start` carries the
// resolved theme as `colorScheme`, and a change of theme starts the stream again with the other.

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { ScreencastPort, ScreencastReader } from "../src/state/screencast";
import { setThemeChoice } from "../src/state/theme";
import { Screencast } from "../src/ui/lib/Screencast";
import { settle } from "./fakes";

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  setThemeChoice("system");
  document.body.innerHTML = "";
});

/** A connection that numbers each stream it starts and answers every other call. */
function fakePort() {
  const calls: { method: string; params: Record<string, unknown> }[] = [];
  let next = 1;
  const port = {
    isReady: () => true,
    request: (method: string, params: Record<string, unknown>) => {
      calls.push({ method, params });
      return Promise.resolve(method === "screencast.start" ? { stream: next++, live: true } : {});
    },
    onScreencastFrame: () => () => undefined,
    onScreencastLive: () => () => undefined,
  } as unknown as ScreencastPort;
  return { port, calls };
}

async function mount() {
  const { port, calls } = fakePort();
  let reader: ScreencastReader | undefined;
  const host = document.createElement("div");
  document.body.append(host);
  const dispose = render(() => createComponent(Screencast, {
    port, workspace: "dev", plugin: "browser", view: "shell.tab:browser", page: "person",
    reader: (r) => { reader = r; },
  }), host);
  // jsdom lays nothing out: the box's size comes from here.
  reader?.setSize({ width: 800, height: 600 });
  reader?.setVisible(true);
  await settle();
  const of = (method: string) => calls.filter((c) => c.method === method).map((c) => c.params);
  return { dispose, of, reader };
}

describe("the screencast and the theme", () => {
  it("starts with the resolved theme and restarts with the new one", async () => {
    setThemeChoice("dark");
    const { dispose, of, reader } = await mount();
    expect(reader?.state.phase).toBe("streaming");
    expect(of("screencast.start").map((p) => p.colorScheme)).toEqual(["dark"]);

    setThemeChoice("dark");
    expect(of("screencast.start")).toHaveLength(1);

    setThemeChoice("light");
    expect(of("screencast.stop")).toEqual([{ stream: 1 }]);
    expect(of("screencast.start").map((p) => p.colorScheme)).toEqual(["dark", "light"]);

    // System resolves to light here (no dark OS): the theme drawn is the same, nothing restarts.
    setThemeChoice("system");
    expect(of("screencast.start")).toHaveLength(2);
    dispose();
  });
});
