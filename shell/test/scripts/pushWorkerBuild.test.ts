// The push service worker's own bundle (scripts/push-worker-build.mjs): one classic script, small,
// with neither Solid nor the app in it, and no import left (a classic worker cannot load one).

import { describe, expect, it } from "vitest";
import { PUSH_WORKER_FILE, bundlePushWorker, pushWorker } from "../../scripts/push-worker-build.mjs";

/** The minifier writes a string with any of the three quotes. */
const QUOTES = ['"', "'", "`"];

/** Whether `code` calls `addEventListener` with `event` as its first argument, in quotes, the closing one right after the name. */
const handles = (code: string, event: string): boolean =>
  QUOTES.some((open) => QUOTES.some((close) => code.includes(`addEventListener(${open}${event}${close}`)));

describe("the push worker's bundle", () => {
  it("is a small self-contained classic script", async () => {
    const code = await bundlePushWorker();
    expect(code.length).toBeLessThan(40_000);
    expect(code).not.toMatch(/solid-js|createSignal|createRoot|createStore/);
    expect(code).not.toMatch(/^\s*(import|export)\s/m);
    expect(code).not.toMatch(/\bimport\s*\(/);
    for (const event of ["push", "notificationclick", "install", "activate"]) expect(handles(code, event), event).toBe(true);
    expect(handles(code, "fetch")).toBe(false);
  }, 60_000);

  it("finds a listener in any of the three quotes, and only with the closing quote right after the name", () => {
    for (const code of ['self.addEventListener("push",f)', "addEventListener('push',f)", "addEventListener(`push`,f)", 'addEventListener("push\',f)']) {
      expect(handles(code, "push"), code).toBe(true);
    }
    for (const code of [
      'addEventListener("pushsubscriptionchange",f)', 'addEventListener("push ",f)', "addEventListener(push,f)",
      'addEventListener( "push",f)', 'addEventListener("pus",f)', 'removeEventListener("push",f)', 'addEventListener("push',
      'addEventListener"push",f)', "",
    ]) {
      expect(handles(code, "push"), code).toBe(false);
    }
  });

  it("keeps its stable name, and is answered by the dev server", () => {
    expect(PUSH_WORKER_FILE).toBe("push-worker.js");
    const plugin = pushWorker();
    expect(plugin.name).toBe("papote-push-worker");
    expect(typeof plugin.configureServer).toBe("function");
  });
});
