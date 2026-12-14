// @vitest-environment jsdom
// Settings › Security › Risk sizes (ui/settings/SecurityPages.tsx): the sizes hold for every
// workspace, yet the page lists the `?ws` workspace's plugins' tools, so its head keeps the
// workspace picker next to the "Every workspace" badge.

import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

vi.mock("../src/state/plugins", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  usePlugins: () => () => ({ status: "ready", data: undefined, error: null }),
}));
vi.mock("../src/plugins/slots", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  pluginList: () => [{ id: "git", name: "Git", added: {} }, { id: "files", name: "Files", added: null }],
}));
const riskSizes = vi.hoisted(() => vi.fn<(props: { workspace: string; plugins: readonly { id: string; name: string }[] }) => null>(() => null));
vi.mock("../src/ui/settings/RiskSizes", () => ({ RiskSizes: riskSizes }));
vi.mock("../src/ui/settings/WorkspaceScope", () => ({
  WorkspaceScope: (props: { workspace: { slug: string } }) => {
    const el = document.createElement("span");
    el.dataset.picker = props.workspace.slug;
    return el;
  },
}));

import { RiskSizesPage } from "../src/ui/settings/SecurityPages";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
});

describe("Risk sizes' head", () => {
  it("says the sizes hold everywhere and keeps the picker of the workspace whose tools are listed", () => {
    const snapshot = { workspace: { slug: "dev", name: "Dev" } } as unknown as WorkspaceSnapshot;
    const host = document.createElement("div");
    document.body.append(host);
    dispose = render(() => createComponent(RiskSizesPage, { snapshot }), host);
    expect(host.querySelector("[data-settings-scope]")?.getAttribute("data-settings-scope")).toBe("all");
    expect(host.querySelector("[data-picker]")?.getAttribute("data-picker")).toBe("dev");
    expect(riskSizes).toHaveBeenCalledWith({ workspace: "dev", plugins: [{ id: "git", name: "Git" }] });
  });
});
