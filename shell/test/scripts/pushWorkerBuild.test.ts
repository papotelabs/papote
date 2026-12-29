// The push service worker's own bundle (scripts/push-worker-build.mjs): one classic script, small,
// with neither Solid nor the app in it, and no import left (a classic worker cannot load one).

import { describe, expect, it } from "vitest";
import { PUSH_WORKER_FILE, bundlePushWorker, pushWorker } from "../../scripts/push-worker-build.mjs";

describe("the push worker's bundle", () => {
  it("is a small self-contained classic script", async () => {
    const code = await bundlePushWorker();
    expect(code.length).toBeLessThan(40_000);
    expect(code).not.toMatch(/solid-js|createSignal|createRoot|createStore/);
    expect(code).not.toMatch(/^\s*(import|export)\s/m);
    expect(code).not.toMatch(/\bimport\s*\(/);
    // The minifier writes a string with any of the three quotes.
    const handles = (event: string) => new RegExp(`addEventListener\\(["'\`]${event}["'\`]`).test(code);
    for (const event of ["push", "notificationclick", "install", "activate"]) expect(handles(event), event).toBe(true);
    expect(handles("fetch")).toBe(false);
  }, 60_000);

  it("keeps its stable name, and is answered by the dev server", () => {
    expect(PUSH_WORKER_FILE).toBe("push-worker.js");
    const plugin = pushWorker();
    expect(plugin.name).toBe("papote-push-worker");
    expect(typeof plugin.configureServer).toBe("function");
  });
});
