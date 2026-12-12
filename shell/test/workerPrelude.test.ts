// The view worker prelude (public/view-prelude.js, plugins/workerPrelude.ts) run against a fake
// global object; test/scripts/viewPrelude.test.ts runs it as a real module behind a view.

import { describe, expect, it } from "vitest";
import PRELUDE from "../public/view-prelude.js?raw";
import { REMOVED_GLOBALS, REMOVED_NAVIGATOR, preludeUrl, withPrelude } from "../src/plugins/workerPrelude";

/** A worker-like global: the network on a prototype (as `fetch` is on WorkerGlobalScope), the rest own. */
function fakeScope() {
  const scopeProto: Record<string, unknown> = { fetch: () => "net" };
  const scope = Object.create(scopeProto) as Record<string, unknown>;
  for (const name of REMOVED_GLOBALS) if (name !== "fetch") scope[name] = () => name;
  scope.postMessage = () => "kept";
  const navProto: Record<string, unknown> = { storage: {}, locks: {} };
  const nav = Object.create(navProto) as Record<string, unknown>;
  nav.serviceWorker = {};
  nav.userAgent = "kept";
  scope.navigator = nav;
  return { scope, scopeProto, nav };
}

/** Runs the prelude file's own text with `scope` as `globalThis`. */
function run(scope: Record<string, unknown>): void {
  // eslint-disable-next-line @typescript-eslint/no-implied-eval, @typescript-eslint/no-unsafe-call -- the prelude's own text, against a fake global
  new Function("globalThis", PRELUDE)(scope);
}

describe("the view worker prelude", () => {
  it("takes the network, fresh realms and shared storage away, on the prototypes too", () => {
    const { scope, scopeProto, nav } = fakeScope();
    run(scope);
    for (const name of REMOVED_GLOBALS) expect(scope[name], name).toBeUndefined();
    expect(scopeProto.fetch).toBeUndefined();
    for (const name of REMOVED_NAVIGATOR) expect(nav[name], name).toBeUndefined();
    expect((scope.postMessage as () => string)()).toBe("kept");
    expect(nav.userAgent).toBe("kept");
  });

  it("fails the view when one cannot be removed", () => {
    const { scope } = fakeScope();
    Object.defineProperty(scope, "WebSocket", { value: () => "net", configurable: false, writable: false });
    expect(() => { run(scope); }).toThrow(/could not close this view's way out: WebSocket/);
  });

  it("is imported on the first line of the view's module, from the app's root", () => {
    const url = preludeUrl("http://tauri.localhost/w/dev/files/a/b?c=1");
    expect(url).toBe("http://tauri.localhost/view-prelude.js");
    expect(withPrelude("export const a = 1;", url)).toBe('import "http://tauri.localhost/view-prelude.js";\nexport const a = 1;');
  });
});
