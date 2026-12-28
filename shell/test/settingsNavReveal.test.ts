// @vitest-environment jsdom
// Settings' side list brings the page's entry into view again when the added plugins arrive after
// its first draw: a direct load of a plugin's page low in the list is seen marked.

import type { PluginView } from "@bindings/PluginView";
import type { PluginsSnapshot } from "@bindings/PluginsSnapshot";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { workspace } from "./runningFixtures";

const [data, setData] = createSignal<PluginsSnapshot | undefined>(undefined);
vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: data() === undefined ? "loading" : "ready", data: data(), error: null }),
}));
const revealCurrent = vi.hoisted(() => vi.fn());
vi.mock("../src/ui/settings/reveal", async (importOriginal) => ({ ...(await importOriginal<object>()), revealCurrent }));

const { SettingsNav } = await import("../src/ui/settings/SettingsNav");

let dispose: (() => void) | undefined;
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; });

const plugin = (id: string) => ({ id, name: id, added: { plugin: id, addedAt: 1 }, tabs: [], settings: null } as unknown as PluginView);

describe("the side list's reveal", () => {
  it("runs again once the added plugins arrive", async () => {
    const host = document.createElement("div");
    document.body.append(host);
    const snapshot = { workspace: workspace("dev") } as unknown as WorkspaceSnapshot;
    dispose = render(() => createComponent(SettingsNav, { place: { category: "plugins", page: null, plugin: "zeta", under: false }, snapshot }), host);
    await vi.waitFor(() => { expect(revealCurrent).toHaveBeenCalledTimes(1); });
    setData({ plugins: { zeta: plugin("zeta") } });
    await vi.waitFor(() => { expect(revealCurrent).toHaveBeenCalledTimes(2); });
    expect(host.querySelector('a[aria-current="page"]')?.textContent).toContain("zeta");
  });
});
