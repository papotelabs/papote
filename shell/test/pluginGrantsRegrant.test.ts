// @vitest-environment jsdom
// A plugin's "What it may touch": Detect again is offered while a program is granted (the store
// page's call), and a removed item its manifest asks for is offered as Grant again.

import type { PermissionsView } from "@bindings/PermissionsView";
import type { PluginGrant } from "@bindings/PluginGrant";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

type Handler = (params: Record<string, unknown>) => unknown;
const handlers = vi.hoisted(() => new Map<string, Handler>());
const request = vi.hoisted(() => vi.fn((method: string, params: Record<string, unknown>) => {
  const h = handlers.get(method);
  return h ? Promise.resolve().then(() => h(params)) : Promise.reject(new Error(`no ${method}`));
}));
vi.mock("../src/state/client", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/client")>();
  Object.assign(real.connection, { request });
  return real;
});
vi.mock("../src/state/levels", async (importOriginal) => {
  const real = await importOriginal<typeof import("../src/state/levels")>();
  return { ...real, loadLevels: () => Promise.resolve() };
});

import { PluginGrants } from "../src/ui/settings/PluginGrants";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  handlers.clear();
  request.mockClear();
});

async function settle(): Promise<void> {
  for (let i = 0; i < 20; i += 1) await Promise.resolve();
}

const GRANT = { backend: "wasm", items: { granted: [], blocked: [] }, permissions: {} } as unknown as PluginGrant;
const row = (item: string) => ({ item, says: `says ${item}`, size: "large" as const });
const granted = (item: string) => ({ ...row(item), origin: { by: "requested" as const } });

function draw(): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(PluginGrants, { plugin: "gemini", name: "Gemini", grant: GRANT, workspace: "w1", workspaceName: "Docs" }), host);
  return host;
}

const q = (host: ParentNode, sel: string) => host.querySelector<HTMLElement>(sel);

describe("What it may touch: Detect again", () => {
  it("is offered while a program is granted, runs the store page's call and reads the lists again", async () => {
    let reads = 0;
    handlers.set("plugin.permissions", () => { reads += 1; return { granted: [granted("program:gemini")], blocked: [] } satisfies PermissionsView; });
    handlers.set("plugin.detectPrograms", () => ({ programs: [] }));
    const host = draw();
    await settle();
    const button = q(host, '[data-action="detect-programs"]');
    expect(button?.textContent).toContain("Detect again");
    button?.click();
    await settle();
    expect(request).toHaveBeenCalledWith("plugin.detectPrograms", { workspace: "w1", plugin: "gemini" });
    expect(reads).toBe(2);
    expect(q(host, '[data-part="detect-programs"]')?.textContent).toContain("Programs detected again.");
  });

  it("is not offered when no program is granted, and says a failure", async () => {
    handlers.set("plugin.permissions", () => ({ granted: [granted("network:https://a.example")], blocked: [] }));
    const host = draw();
    await settle();
    expect(q(host, '[data-action="detect-programs"]')).toBeNull();

    handlers.set("plugin.permissions", () => ({ granted: [granted("program:gemini")], blocked: [] }));
    handlers.set("plugin.detectPrograms", () => { throw new Error("boom"); });
    dispose?.();
    document.body.innerHTML = "";
    const again = draw();
    await settle();
    q(again, '[data-action="detect-programs"]')?.click();
    await settle();
    expect(q(again, '[data-part="detect-programs"] [role="alert"]')?.textContent).toContain("boom");
  });
});

describe("What it may touch: Grant again", () => {
  it("offers a removed manifest item, and grants it back through plugin.changePermissions", async () => {
    const lists: PermissionsView[] = [
      { granted: [], blocked: [], available: [row("program:gemini")] },
      { granted: [granted("program:gemini")], blocked: [] },
    ];
    handlers.set("plugin.permissions", () => lists[0]);
    handlers.set("plugin.changePermissions", () => ({ permissions: lists[1], restarted: false }));
    const host = draw();
    await settle();
    expect(q(host, '[data-action="detect-programs"]')).toBeNull();
    expect(q(host, '[data-available="program:gemini"]')).not.toBeNull();
    q(host, '[data-action="grant-again"]')?.click();
    await settle();
    expect(request).toHaveBeenCalledWith("plugin.changePermissions", { workspace: "w1", plugin: "gemini", change: { grant: ["program:gemini"] } });
    expect(q(host, '[data-available]')).toBeNull();
    expect(q(host, '[data-granted="program:gemini"]')).not.toBeNull();
    expect(q(host, "[data-revoked]")?.textContent).toBe("Granted program:gemini again.");
  });
});
