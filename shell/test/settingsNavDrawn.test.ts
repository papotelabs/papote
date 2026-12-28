// @vitest-environment jsdom
// Settings' side list, drawn (ui/settings/SettingsNav.tsx): the six categories, the open one alone
// showing its sub-pages, each entry's address and `aria-current`, the plugins added to the
// workspace under Plugins, and MCP servers under Experimental only while its flag is on.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "ready", data: undefined, error: null }),
  // Two plugins installed, one added to the workspace.
  pluginList: () => [{ id: "git", name: "Git", added: {} }, { id: "files", name: "Files", added: null }],
}));

import { takeFlags } from "../src/state/experimental";
import { SettingsNav, subCount, type NavPlace } from "../src/ui/settings/SettingsNav";

const snapshot = { workspace: { slug: "dev", name: "Dev" } } as unknown as WorkspaceSnapshot;
const at = (place: Partial<NavPlace>): NavPlace => ({ category: null, page: null, plugin: null, under: false, ...place });

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  takeFlags({ remoteMarketplace: false, updates: false });
});

function mount(first: NavPlace) {
  const [place, setPlace] = createSignal(first);
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(SettingsNav, { get place() { return place(); }, snapshot }), host);
  const nav = host.querySelector("nav");
  if (nav === null) throw new Error("no nav");
  return { nav, go: setPlace };
}

const categories = (nav: Element) => [...nav.querySelectorAll<HTMLAnchorElement>("a[data-category]")];
const pages = (nav: Element) => [...nav.querySelectorAll<HTMLAnchorElement>("a[data-settings-link]")].map((a) => a.dataset.settingsLink);
const category = (nav: Element, id: string) => nav.querySelector<HTMLAnchorElement>(`a[data-category="${id}"]`);
const page = (nav: Element, id: string) => nav.querySelector<HTMLAnchorElement>(`a[data-settings-link="${id}"]`);

describe("Settings' side list", () => {
  it("lists the categories in order, each leading to its first sub-page of the workspace", () => {
    const { nav } = mount(at({ category: "workspace", page: "workspace/folder" }));
    expect(nav.getAttribute("aria-label")).toBe("Settings");
    expect(categories(nav).map((a) => a.dataset.category)).toEqual(["papote", "workspace", "agents", "security", "plugins", "experimental"]);
    expect(categories(nav).map((a) => a.getAttribute("href"))).toEqual([
      "/settings/papote/general?ws=dev",
      "/settings/workspace/folder?ws=dev",
      "/settings/agents/providers?ws=dev",
      "/settings/security/secrets?ws=dev",
      "/settings/plugins/marketplace?ws=dev",
      "/settings/experimental/features?ws=dev",
    ]);
    // The Workspace entry says which workspace.
    expect(category(nav, "workspace")?.textContent).toContain("Workspace");
    expect(category(nav, "workspace")?.querySelector("[data-part=nav-workspace]")?.textContent).toBe("Dev");
  });

  it("shows the sub-pages of the open category alone, the page shown marked", () => {
    const { nav, go } = mount(at({ category: "agents", page: "agents/agent-defaults" }));
    expect(pages(nav)).toEqual(["agents/providers", "agents/model-tiers", "agents/agent-defaults", "agents/approval-levels", "agents/risk-sizes"]);
    expect([...nav.querySelectorAll("[data-category-pages]")].map((g) => g.getAttribute("data-category-pages"))).toEqual(["agents"]);
    expect(nav.querySelector("[data-category-pages]")?.getAttribute("role")).toBe("group");
    expect(category(nav, "agents")?.getAttribute("aria-current")).toBe("true");
    expect(category(nav, "papote")?.hasAttribute("aria-current")).toBe(false);
    expect(page(nav, "agents/agent-defaults")?.getAttribute("aria-current")).toBe("page");
    expect(page(nav, "agents/providers")?.hasAttribute("aria-current")).toBe(false);
    expect(page(nav, "agents/model-tiers")?.getAttribute("href")).toBe("/settings/agents/model-tiers?ws=dev");
    // The sub-list comes right after its category, before the next one.
    expect(category(nav, "agents")?.nextElementSibling?.getAttribute("data-category-pages")).toBe("agents");

    go(at({ category: "papote", page: "papote/updates" }));
    expect(pages(nav)).toEqual(["papote/general", "papote/updates", "papote/appearance", "papote/notifications", "papote/keyboard-shortcuts"]);
    expect(category(nav, "agents")?.hasAttribute("aria-current")).toBe(false);
    expect(page(nav, "papote/updates")?.getAttribute("aria-current")).toBe("page");
  });

  it("puts Activity on Limits: Workspace has no such page", () => {
    const { nav } = mount(at({ category: "workspace", page: "workspace/limits" }));
    expect(pages(nav)).toEqual(["workspace/folder", "workspace/limits", "workspace/prepared-conversations"]);
    expect(nav.textContent).not.toContain("Activity");
  });

  it("lists the Marketplace, then the plugins added to the workspace, under Plugins", () => {
    const { nav, go } = mount(at({ category: "plugins", page: "plugins/marketplace" }));
    expect(pages(nav)).toEqual(["plugins/marketplace"]);
    const plugin = [...nav.querySelectorAll<HTMLAnchorElement>("a[data-plugin-settings-link]")];
    expect(plugin.map((a) => a.dataset.pluginSettingsLink)).toEqual(["git"]);
    expect(plugin[0]?.getAttribute("href")).toBe("/settings/plugins/plugin/git?ws=dev");
    expect(page(nav, "plugins/marketplace")?.getAttribute("aria-current")).toBe("page");

    // A store page is under the Marketplace: its entry stays marked, as the section.
    go(at({ category: "plugins", page: "plugins/marketplace", under: true }));
    expect(page(nav, "plugins/marketplace")?.getAttribute("aria-current")).toBe("true");

    // A plugin's own page marks the plugin, not the Marketplace.
    go(at({ category: "plugins", plugin: "git" }));
    expect(page(nav, "plugins/marketplace")?.hasAttribute("aria-current")).toBe(false);
    expect(nav.querySelector("a[data-plugin-settings-link=git]")?.getAttribute("aria-current")).toBe("page");
  });

  it("hides MCP servers until its flag is on, Features listed either way so the flag's switch does not move", () => {
    const { nav } = mount(at({ category: "experimental", page: "experimental/features" }));
    expect(pages(nav)).toEqual(["experimental/features"]);
    expect(category(nav, "experimental")?.getAttribute("aria-current")).toBe("true");
    expect(page(nav, "experimental/features")?.getAttribute("aria-current")).toBe("page");
    expect(nav.textContent).not.toContain("MCP servers");

    takeFlags({ remoteMarketplace: false, updates: false, mcpServers: true });
    expect(pages(nav)).toEqual(["experimental/features", "experimental/mcp-servers"]);
    expect(page(nav, "experimental/mcp-servers")?.getAttribute("href")).toBe("/settings/experimental/mcp-servers?ws=dev");
    expect(page(nav, "experimental/mcp-servers")?.textContent).toContain("MCP servers");
    expect(category(nav, "experimental")?.getAttribute("aria-current")).toBe("true");
    expect(page(nav, "experimental/features")?.getAttribute("aria-current")).toBe("page");

    takeFlags({ remoteMarketplace: false, updates: false, mcpServers: false });
    expect(pages(nav)).toEqual(["experimental/features"]);
  });

  it("opens no category on an address the tree lacks", () => {
    const { nav } = mount(at({}));
    expect(nav.querySelector("[aria-current]")).toBeNull();
    expect(pages(nav)).toEqual([]);
    expect(categories(nav)).toHaveLength(6);
  });
});

describe("subCount", () => {
  it("counts what a category's sub-list would hold", () => {
    const off = { mcpServers: false, connectedAccounts: false };
    expect(subCount("experimental", off, 3)).toBe(1);
    expect(subCount("experimental", { ...off, mcpServers: true }, 3)).toBe(2);
    expect(subCount("plugins", off, 0)).toBe(1);
    expect(subCount("plugins", off, 2)).toBe(3);
    expect(subCount("workspace", off, 2)).toBe(3);
    expect(subCount("security", off, 2)).toBe(1);
    expect(subCount("security", { ...off, connectedAccounts: true }, 2)).toBe(2);
  });
});
