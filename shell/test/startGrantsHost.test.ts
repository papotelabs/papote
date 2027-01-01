// @vitest-environment jsdom
// The confirmation of what added plugins ask for when the window connects (ui/settings/
// StartGrantsHost.tsx, with GrantNewDialog): opened once connected, never over another dialog nor
// on the first-run screen; closing it (Not now, Escape) dismisses what is left; a grant refused
// because another window granted it ends with "nothing new" after a check, with no Reload.

import type { PluginPermissions } from "@bindings/PluginPermissions";
import type { PluginReloadResult } from "@bindings/PluginReloadResult";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";

interface Ws { slug: string; name: string; plugins: { id: string; name: string }[] }

const fake = vi.hoisted(() => ({
  ready: null as (() => void) | null,
  setWorkspaces: null as ((list: Ws[]) => void) | null,
  ungranted: [] as (() => Promise<PluginReloadResult[]>)[],
  grant: (): Promise<void> => Promise.resolve(),
  grants: [] as { workspace: string; plugin: string }[],
  dismissed: [] as { workspace: string; plugin: string; permissions: unknown }[],
  reloads: [] as string[],
}));

vi.mock("../src/state/client", async (original) => {
  const real = await original<typeof import("../src/state/client")>();
  const { createStore } = await import("solid-js/store");
  const [ws, setWs] = createStore<{ status: string; list: Ws[] }>({ status: "ready", list: [] });
  fake.setWorkspaces = (list) => { setWs("list", list); };
  const connection = new Proxy(real.connection, {
    get(target, prop) {
      if (prop === "onReady") return (h: () => void) => { fake.ready = h; return () => { fake.ready = null; }; };
      if (prop === "status") return () => ({ kind: "connecting" });
      const value: unknown = Reflect.get(target, prop, target);
      return typeof value === "function" ? (value as (...a: unknown[]) => unknown).bind(target) : value;
    },
  });
  return { ...real, connection, workspaces: { get status() { return ws.status; }, error: null, get list() { return ws.list; } } };
});
vi.mock("../src/state/pluginNewAsks", () => ({
  readUngranted: () => fake.ungranted.shift()?.() ?? Promise.resolve([]),
  dismissNewPermissions: (workspace: string, plugin: string, permissions: unknown) => {
    fake.dismissed.push({ workspace, plugin, permissions });
    return Promise.resolve();
  },
}));
vi.mock("../src/state/plugins", async (original) => ({
  ...(await original<typeof import("../src/state/plugins")>()),
  grantNewPermissions: (workspace: string, plugin: string) => {
    fake.grants.push({ workspace, plugin });
    return fake.grant();
  },
  reloadPlugin: (plugin: string) => {
    fake.reloads.push(plugin);
    return Promise.reject(new Error("no reload when the window connected"));
  },
}));

const { StartGrantsHost } = await import("../src/ui/settings/StartGrantsHost");

const perms = (host: string): PluginPermissions => ({ files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: [host], embed: [], secrets: [], host: [] });
const asks = (...entries: [string, string][]): PluginReloadResult[] =>
  entries.map(([plugin, host]) => ({ plugin, version: "2.0.0", ungranted: [{ workspace: "papote", permissions: perms(host) }], heldBack: [] }));
const WORKSPACES: Ws[] = [{ slug: "papote", name: "Papote", plugins: [{ id: "browser", name: "Browser" }, { id: "files", name: "Files" }] }];

let dispose: (() => void) | null = null;
const dialog = () => document.querySelector<HTMLDialogElement>("dialog[data-dialog=plugin-grant-new]");
const entry = (plugin: string) => document.querySelector(`[data-grant-new][data-plugin=${plugin}]`);
const press = (selector: string) => { document.querySelector<HTMLButtonElement>(selector)?.click(); };

function mount(): void {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(StartGrantsHost, {}), host);
}

/** A connection whose `plugin.ungranted` answers `answer`; returns once the host has taken it in. */
async function connectWith(answer: PluginReloadResult[]): Promise<void> {
  const answered = Promise.resolve(answer);
  fake.ungranted.push(() => answered);
  fake.ready?.();
  expect(fake.ungranted).toHaveLength(0);
  await answered;
  // The read's own continuation, then the host's effect, run in the next microtasks.
  await Promise.resolve();
  await Promise.resolve();
}

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});

beforeEach(() => {
  fake.setWorkspaces?.(WORKSPACES);
  fake.ungranted = [];
  fake.grants = [];
  fake.dismissed = [];
  fake.reloads = [];
  fake.grant = () => Promise.resolve();
});

afterEach(() => {
  dispose?.();
  dispose = null;
  document.body.innerHTML = "";
});

describe("what plugins ask for when the window connects", () => {
  it("opens once connected, says plugins were updated, and Not now dismisses only what is left", async () => {
    mount();
    await connectWith(asks(["browser", "page.example"], ["files", "f.example"]));
    await vi.waitFor(() => { expect(dialog()?.open).toBe(true); });
    expect(dialog()?.dataset.occasion).toBe("start");
    expect(dialog()?.querySelector("h2")?.textContent).toBe("Updated plugins ask for more");
    expect(dialog()?.querySelector("#gn-d")?.textContent).toBe("Some plugins were updated and ask for permissions they do not have yet. Until you grant them, parts of these plugins may not work.");
    expect(dialog()?.querySelector("[data-part=grant-later]")?.textContent).toBe("Not now leaves the rest ungranted and stops asking. You can still grant it later on the plugin's page, with Grant again.");

    entry("browser")?.querySelector<HTMLButtonElement>("[data-action=grant-new]")?.click();
    await vi.waitFor(() => { expect(entry("browser")?.querySelector("[data-granted]")).not.toBeNull(); });
    press("[data-action=close-grant-new]");
    await vi.waitFor(() => { expect(fake.dismissed).toHaveLength(1); });
    expect(fake.grants).toEqual([{ workspace: "papote", plugin: "browser" }]);
    expect(fake.dismissed[0]).toEqual({ workspace: "papote", plugin: "files", permissions: perms("f.example") });
    expect(dialog()).toBeNull();
  });

  it("asks nothing when nothing is listed", async () => {
    mount();
    await connectWith([]);
    expect(dialog()).toBeNull();
  });

  it("Escape closes it and dismisses every entry", async () => {
    mount();
    await connectWith(asks(["browser", "page.example"]));
    await vi.waitFor(() => { expect(dialog()?.open).toBe(true); });
    dialog()?.dispatchEvent(new Event("cancel", { cancelable: true }));
    await vi.waitFor(() => { expect(fake.dismissed.map((d) => d.plugin)).toEqual(["browser"]); });
    expect(dialog()).toBeNull();
  });

  it("waits for another open dialog to close", async () => {
    mount();
    const other = document.createElement("dialog");
    other.setAttribute("open", "");
    document.body.append(other);
    await connectWith(asks(["browser", "page.example"]));
    expect(dialog()).toBeNull();
    other.removeAttribute("open");
    await vi.waitFor(() => { expect(dialog()?.open).toBe(true); });
  });

  it("waits while the first-run screen shows (no workspace yet)", async () => {
    fake.setWorkspaces?.([]);
    mount();
    await connectWith(asks(["browser", "page.example"]));
    expect(dialog()).toBeNull();
    fake.setWorkspaces?.(WORKSPACES);
    await vi.waitFor(() => { expect(dialog()?.open).toBe(true); });
  });

  it("a reconnection opens it once, with the new connection's entries", async () => {
    mount();
    await connectWith(asks(["browser", "old.example"]));
    await vi.waitFor(() => { expect(dialog()?.open).toBe(true); });
    await connectWith(asks(["files", "f.example"]));
    await vi.waitFor(() => { expect(entry("files")).not.toBeNull(); });
    expect(entry("browser")).toBeNull();
    expect(document.querySelectorAll("dialog[data-dialog=plugin-grant-new]")).toHaveLength(1);
  });

  it("cannot be closed while a grant is under way", async () => {
    let finish: () => void = () => undefined;
    fake.grant = () => new Promise<void>((resolve) => { finish = resolve; });
    mount();
    await connectWith(asks(["browser", "page.example"]));
    await vi.waitFor(() => { expect(dialog()?.open).toBe(true); });
    press("[data-action=grant-new]");
    // Disabled, or held so while it has the focus (ui/lib/heldDisabled.ts).
    const closeOff = () => {
      const b = document.querySelector<HTMLButtonElement>("[data-action=close-grant-new]");
      return b?.disabled === true || b?.getAttribute("aria-disabled") === "true";
    };
    await vi.waitFor(() => { expect(closeOff()).toBe(true); });
    dialog()?.dispatchEvent(new Event("cancel", { cancelable: true }));
    expect(dialog()).not.toBeNull();
    finish();
    await vi.waitFor(() => { expect(document.querySelector("[data-granted]")).not.toBeNull(); });
    press("[data-action=close-grant-new]");
    await vi.waitFor(() => { expect(dialog()).toBeNull(); });
    expect(fake.dismissed).toEqual([]);
  });

  it("refused because another window granted it: Check again finds nothing new, reloads nothing, and Done dismisses nothing", async () => {
    fake.grant = () => Promise.reject(new RpcFailure({ code: codes.conflict, message: "changed" }));
    mount();
    await connectWith(asks(["browser", "page.example"]));
    await vi.waitFor(() => { expect(dialog()?.open).toBe(true); });
    press("[data-action=grant-new]");
    await vi.waitFor(() => { expect(document.querySelector("[data-action=reload-again]")?.textContent).toBe("Check Browser again"); });
    fake.ungranted.push(() => Promise.resolve([]));
    press("[data-action=reload-again]");
    await vi.waitFor(() => { expect(document.querySelector("[data-nothing-new=browser]")?.textContent).toBe("Browser asks for nothing new now."); });
    expect(document.querySelector("[data-grants-none]")?.textContent).toBe("Nothing is left to grant.");
    expect(document.querySelector("[data-part=grant-later]")).toBeNull();
    expect(document.querySelector("[data-action=close-grant-new]")?.textContent).toBe("Done");
    press("[data-action=close-grant-new]");
    await vi.waitFor(() => { expect(dialog()).toBeNull(); });
    expect(fake.dismissed).toEqual([]);
    expect(fake.reloads).toEqual([]);
  });

  it("says so when the check fails, and keeps the entry", async () => {
    fake.grant = () => Promise.reject(new RpcFailure({ code: codes.conflict, message: "changed" }));
    mount();
    await connectWith(asks(["browser", "page.example"]));
    await vi.waitFor(() => { expect(dialog()?.open).toBe(true); });
    press("[data-action=grant-new]");
    await vi.waitFor(() => { expect(document.querySelector("[data-action=reload-again]")).not.toBeNull(); });
    fake.ungranted.push(() => Promise.reject(new RpcFailure({ code: codes.disconnected, message: "lost" })));
    press("[data-action=reload-again]");
    await vi.waitFor(() => { expect(document.querySelector("[data-reload-error=browser]")?.textContent).toBe("Browser could not be checked again."); });
    expect(entry("browser")).not.toBeNull();
  });
});
