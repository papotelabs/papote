// @vitest-environment jsdom
// Settings › Experimental › Features, drawn (ui/settings/Experimental.tsx): the flags' states (loading,
// failed with Try again, the list), the links shown while MCP servers and Connected accounts are on,
// and a switch's set, with a refused one kept on its row.

import type { ExperimentalFlags } from "@bindings/ExperimentalFlags";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => ({ request: vi.fn<(method: string, params: unknown) => Promise<unknown>>() }));

vi.mock("../src/state/client", () => ({
  // Any `on…` the stores subscribe with at import answers a stop function.
  connection: new Proxy<Record<string, unknown>>({ request: fake.request }, {
    get: (target, key: string) => target[key] ?? (() => () => {}),
  }),
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
}));

const { Experimental } = await import("../src/ui/settings/Experimental");
const { experimental, takeFlags } = await import("../src/state/experimental");

const OFF: ExperimentalFlags = { remoteMarketplace: false, updates: false };
const snapshot = { workspace: { slug: "dev" } } as unknown as WorkspaceSnapshot;

let dispose: (() => void) | undefined;
beforeEach(() => {
  fake.request.mockReset();
  takeFlags(OFF);
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

const flush = () => new Promise((r) => setTimeout(r, 0));
// eslint-disable-next-line @typescript-eslint/no-unnecessary-type-parameters -- the caller names the element it expects
const q = <T extends Element = HTMLElement>(sel: string) => document.querySelector<T>(sel);
const flag = (name: string) => q(`[data-flag='${name}']`);
const toggle = (name: string) => q(`[data-setting='${name}']`);

function draw() {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(Experimental, { snapshot }), host);
}

describe("the flags' states", () => {
  // A fresh module graph: the shared store is already read by the other tests.
  async function drawFresh() {
    vi.resetModules();
    const solid = await import("solid-js");
    const web = await import("solid-js/web");
    const page = await import("../src/ui/settings/Experimental");
    const store = await import("../src/state/experimental");
    const host = document.createElement("div");
    document.body.append(host);
    dispose = web.render(() => solid.createComponent(page.Experimental, { snapshot }), host);
    return store;
  }

  it("says it is reading the flags before the first read answers", async () => {
    await drawFresh();
    expect(q("#experimental-flags")?.getAttribute("data-flags-load")).toBe("loading");
    expect(document.body.textContent).toContain("Reading the experimental features…");
    expect(flag("updates")).toBeNull();
  });

  it("says the read failed, and Try again reads once more", async () => {
    fake.request.mockRejectedValueOnce(new Error("socket closed"));
    const store = await drawFresh();
    await store.loadFlags();
    await flush();
    expect(q("[data-view-error='experimental']")?.textContent).toContain("The experimental features could not be read: socket closed");
    fake.request.mockResolvedValue({ ...OFF, updates: true });
    q<HTMLButtonElement>("[data-action='experimental-retry']")?.click();
    await flush();
    expect(fake.request).toHaveBeenLastCalledWith("experimental.get", {});
    expect(q("[data-view-error='experimental']")).toBeNull();
    expect(toggle("updates")?.getAttribute("aria-checked")).toBe("true");
  });

  it("lists the five flags, each with its switch, once the flags are read", () => {
    draw();
    expect(q("[data-settings-page='experimental']")).not.toBeNull();
    expect(["remoteMarketplace", "updates", "experimentalPlugins", "mcpServers", "connectedAccounts", "remoteBackend"].map((f) => flag(f) !== null)).toEqual([true, true, true, true, true, true]);
    expect(toggle("connectedAccounts")?.getAttribute("aria-checked")).toBe("false");
  });

  it("links the Marketplace from the hints of Remote marketplace and Experimental plugins", () => {
    draw();
    const links = [...document.querySelectorAll("a")].filter((a) => a.getAttribute("href")?.includes("/settings/plugins/marketplace"));
    expect(links).toHaveLength(2);
    expect(links[0]?.textContent).toBe("Marketplace");
  });
});

describe("the links shown while a flag is on", () => {
  const more = (name: string) => [...(flag(name)?.querySelectorAll("[data-part='flag-more'] > span") ?? [])].map((s) => [s.getAttribute("data-shown"), s.textContent]);

  it("shows no link to MCP servers or Connected accounts while they are off, and says where they will be listed", () => {
    draw();
    expect(q("[data-action='open-mcp-servers']")).toBeNull();
    expect(q("[data-action='open-connected-accounts']")).toBeNull();
    // The line is there in both states, so the row keeps its height: the sentence for on is laid out but hidden.
    expect(more("mcpServers")).toEqual([["false", "Now in the list: Experimental › MCP servers"], ["true", "Listed when on: Experimental › MCP servers"]]);
    expect(more("connectedAccounts")).toEqual([["false", "Now in the list: Security › Connected accounts"], ["true", "Listed when on: Security › Connected accounts"]]);
  });

  it("links Security › Connected accounts while its flag is on", () => {
    takeFlags({ ...OFF, connectedAccounts: true });
    draw();
    const link = q<HTMLAnchorElement>("[data-action='open-connected-accounts']");
    expect(link?.textContent).toBe("Security › Connected accounts");
    expect(link?.getAttribute("href")).toContain("/settings/security/connected-accounts");
    expect(link?.getAttribute("href")).toContain("ws=dev");
    expect(toggle("connectedAccounts")?.getAttribute("aria-checked")).toBe("true");
    expect(more("connectedAccounts").map(([shown]) => shown)).toEqual(["true", "false"]);
  });

  it("links Experimental › MCP servers while its flag is on", () => {
    takeFlags({ ...OFF, mcpServers: true });
    draw();
    const link = q<HTMLAnchorElement>("[data-action='open-mcp-servers']");
    expect(link?.textContent).toBe("Experimental › MCP servers");
    expect(link?.getAttribute("href")).toContain("/settings/experimental/mcp-servers");
  });

  it("titles the page Experimental features whichever flags are on, its card named without a second title", () => {
    draw();
    const title = () => q("[data-settings-page='experimental'] h1")?.textContent;
    expect(title()).toBe("Experimental features");
    takeFlags({ ...OFF, mcpServers: true });
    expect(title()).toBe("Experimental features");
    expect(q("#experimental-flags")?.getAttribute("aria-label")).toBe("Features");
    expect(q("#experimental-flags h2")).toBeNull();
  });
});

describe("a switch", () => {
  it("turns a flag on through experimental.set and shows the flags the server answered", async () => {
    fake.request.mockResolvedValue({ ...OFF, connectedAccounts: true });
    draw();
    toggle("connectedAccounts")?.click();
    await flush();
    expect(fake.request).toHaveBeenCalledWith("experimental.set", { flag: "connectedAccounts", enabled: true });
    expect(toggle("connectedAccounts")?.getAttribute("aria-checked")).toBe("true");
    expect(q("[data-action='open-connected-accounts']")).not.toBeNull();
  });

  it("turns a flag off", async () => {
    takeFlags({ ...OFF, updates: true });
    fake.request.mockResolvedValue(OFF);
    draw();
    toggle("updates")?.click();
    await flush();
    expect(fake.request).toHaveBeenCalledWith("experimental.set", { flag: "updates", enabled: false });
    expect(toggle("updates")?.getAttribute("aria-checked")).toBe("false");
  });

  it("keeps a refused switch as it was and says why on its row", async () => {
    fake.request.mockRejectedValue(new Error("server said no"));
    draw();
    toggle("mcpServers")?.click();
    await flush();
    expect(toggle("mcpServers")?.getAttribute("aria-checked")).toBe("false");
    expect(flag("mcpServers")?.querySelector("[data-part='flag-error']")?.textContent).toBe("MCP servers could not be turned on: server said no");
    expect(toggle("mcpServers")?.getAttribute("aria-describedby")).toContain("xp-mcp-error");
  });

  it("says a refused turn-off as such", async () => {
    takeFlags({ ...OFF, mcpServers: true });
    fake.request.mockRejectedValue(new Error("busy"));
    draw();
    toggle("mcpServers")?.click();
    await flush();
    expect(flag("mcpServers")?.querySelector("[data-part='flag-error']")?.textContent).toBe("MCP servers could not be turned off: busy");
  });

  it("disables the switch while its set is under way", async () => {
    fake.request.mockReturnValue(new Promise(() => {}));
    draw();
    toggle("updates")?.click();
    await flush();
    expect(experimental.saving.updates).toBe(true);
    expect(toggle("updates")?.hasAttribute("disabled") || toggle("updates")?.getAttribute("aria-disabled") === "true").toBe(true);
  });
});
