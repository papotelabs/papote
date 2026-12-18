// @vitest-environment jsdom
// Settings › Experimental: a failed read of the flags and a refused set each offer Investigate.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => {
  const handlers = new Map<string, (params: unknown) => Promise<unknown>>();
  return {
    handlers,
    startConversation: vi.fn<(workspace: string | null, text: string) => Promise<string>>(() => Promise.resolve("c_new")),
    // Every `on…` subscription is accepted and never fires; a request answers from `handlers`.
    connection: new Proxy({
      request: (method: string, params: unknown) => {
        const h = handlers.get(method);
        return h ? h(params) : Promise.reject(new Error(`no answer for ${method}`));
      },
    }, {
      get: (target, key): unknown => (key in target ? target[key as "request"] : () => () => undefined),
    }),
  };
});

vi.mock("../src/state/client", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  connection: fake.connection,
  startConversation: fake.startConversation,
}));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

const { experimental, loadFlags, takeFlags, setFlag } = await import("../src/state/experimental");
const { Experimental } = await import("../src/ui/settings/Experimental");

const snapshot = { workspace: { slug: "dev", name: "Dev" } } as unknown as WorkspaceSnapshot;
let dispose: (() => void) | undefined;
beforeAll(() => { vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } }); });
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  fake.startConversation.mockClear();
  fake.handlers.clear();
  takeFlags({ remoteMarketplace: false, updates: false });
});

const flush = () => new Promise((r) => setTimeout(r, 0));
function mount(): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Experimental, { snapshot }), host);
  return host;
}
async function investigated(host: HTMLElement): Promise<string> {
  host.querySelector<HTMLButtonElement>('[data-action="investigate"]')?.click();
  await flush();
  expect(fake.startConversation).toHaveBeenCalledTimes(1);
  return fake.startConversation.mock.calls[0]?.[1] ?? "";
}

describe("the Experimental page", () => {
  it("investigates a failed read of the flags with the server's message", async () => {
    fake.handlers.set("experimental.get", () => Promise.reject(new Error("no route to the server")));
    await loadFlags();
    expect(experimental.load.status).toBe("error");
    const text = await investigated(mount());
    expect(text).toContain("no route to the server");
    expect(text).toContain("- Page or section: Experimental");
  });

  it("investigates a refused set with the flag's row", async () => {
    fake.handlers.set("experimental.get", () => Promise.resolve({ remoteMarketplace: false, updates: false }));
    await loadFlags();
    fake.handlers.set("experimental.set", () => Promise.reject(new Error("disk full")));
    await setFlag("updates", true);
    const text = await investigated(mount());
    expect(text).toContain("disk full");
    expect(text).toContain("- Flag: xp-updates");
  });
});
