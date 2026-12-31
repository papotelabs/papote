// @vitest-environment jsdom
// The grant confirmation after an install or update (state/installFlow.ts, InstallGrantsHost):
// its words say plugins were updated; closing it dismisses what it left (`plugin.dismissNew`),
// and what another install asked for while it was open is asked next, in a new dialog.

import type { PluginInstallResult } from "@bindings/PluginInstallResult";
import type { PluginPermissions } from "@bindings/PluginPermissions";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

const fake = vi.hoisted(() => ({
  dismissed: [] as string[],
  failing: new Set<string>(),
  // Any `on…` listener is taken and never called; no request is answered.
  connection: new Proxy({}, {
    get: (_target, prop) => (typeof prop === "string" && prop.startsWith("on")
      ? () => () => {}
      : prop === "request" ? () => Promise.reject(new Error("no request in these tests")) : undefined),
  }),
}));

vi.mock("../src/state/client", () => ({
  connection: fake.connection,
  messageOf: (e: unknown) => (e instanceof Error ? e.message : String(e)),
  workspaces: { list: [{ slug: "papote", name: "Papote" }] },
}));
vi.mock("../src/state/plugins", () => ({
  grantNewPermissions: () => Promise.resolve(),
  reloadPlugin: () => Promise.reject(new Error("not used")),
}));
vi.mock("../src/state/pluginNewAsks", () => ({
  dismissNewPermissions: (workspace: string, plugin: string) => {
    if (fake.failing.has(plugin)) return Promise.reject(new Error("busy"));
    fake.dismissed.push(`${plugin}@${workspace}`);
    return Promise.resolve();
  },
}));

const flow = await import("../src/state/installFlow");
const { InstallGrantsHost } = await import("../src/ui/settings/InstallGrantsHost");

const perms = (host: string): PluginPermissions => ({ files: { read: [], write: [], cache: [] }, programs: { always: [], detect: [] }, network: [host], embed: [], secrets: [], host: [] });
const installed = (plugin: string, host: string): PluginInstallResult =>
  ({ plugin, version: "2.0.0", kind: null, ungranted: [{ workspace: "papote", permissions: perms(host) }], heldBack: [], warnings: [] });

let dispose: (() => void) | null = null;
const dialog = () => document.querySelector<HTMLDialogElement>("dialog[data-dialog=plugin-grant-new]");
const shownPlugins = () => [...document.querySelectorAll<HTMLElement>("[data-grant-new]")].map((e) => e.dataset.plugin);

beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});

beforeEach(() => {
  fake.dismissed = [];
  fake.failing.clear();
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(InstallGrantsHost, {}), host);
});

afterEach(async () => {
  // Nothing left open for the next test.
  if (flow.askingGrants()) await flow.grantsAnswered([]);
  dispose?.();
  dispose = null;
  document.body.innerHTML = "";
});

describe("the grant confirmation after an update", () => {
  it("says the plugins were updated, and that what is left can be granted later", async () => {
    flow.askFor(installed("browser", "page.example"));
    await vi.waitFor(() => { expect(dialog()?.open).toBe(true); });
    expect(dialog()?.dataset.occasion).toBe("update");
    expect(dialog()?.querySelector("h2")?.textContent).toBe("Grant what the updated plugins ask for?");
    expect(dialog()?.querySelector("[data-part=grant-later]")).not.toBeNull();
  });

  it("dismisses what it left on close, and asks next what came while it was open", async () => {
    flow.askFor(installed("browser", "page.example"));
    await vi.waitFor(() => { expect(dialog()?.open).toBe(true); });
    flow.askFor(installed("files", "f.example"));
    expect(shownPlugins()).toEqual(["browser"]);
    document.querySelector<HTMLButtonElement>("[data-action=close-grant-new]")?.click();
    await vi.waitFor(() => { expect(fake.dismissed).toEqual(["browser@papote"]); });
    await vi.waitFor(() => { expect(shownPlugins()).toEqual(["files"]); });
    document.querySelector<HTMLButtonElement>("[data-action=close-grant-new]")?.click();
    await vi.waitFor(() => { expect(fake.dismissed).toEqual(["browser@papote", "files@papote"]); });
    expect(dialog()).toBeNull();
    expect(flow.installGrants()).toEqual([]);
  });

  it("answers the entries whose dismissal failed, and goes on with the others", async () => {
    flow.askFor(installed("browser", "page.example"));
    flow.askFor(installed("files", "f.example"));
    fake.failing.add("browser");
    const left = flow.installGrants();
    const failed = await flow.grantsAnswered(left);
    expect(failed.map((g) => g.plugin)).toEqual(["browser"]);
    expect(fake.dismissed).toEqual(["files@papote"]);
  });
});
