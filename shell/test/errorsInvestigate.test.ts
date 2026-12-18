// @vitest-environment jsdom
// Investigate beside the errors of a form dialog (ui/lib/feedback/Feedback.tsx), a plugin that failed
// (ui/plugins/PluginTabPage.tsx) and the "can't start" line of a plugin (ui/plugins/UnusableNote.tsx).

import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const startConversation = vi.hoisted(() => vi.fn<(workspace: string | null, text: string) => Promise<string>>(() => Promise.resolve("c_new")));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), startConversation }));
vi.mock("../src/state/router", async (importOriginal) => ({ ...(await importOriginal<object>()), navigate: () => undefined, framedWorkspace: () => "dev" }));

import { FormDialog } from "../src/ui/lib/feedback/Feedback";
import { PluginFailed } from "../src/ui/plugins/PluginTabPage";
import { CantStartLine } from "../src/ui/plugins/UnusableNote";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  // jsdom's <dialog> may lack the modal calls: a plain open is enough here.
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => { dispose?.(); dispose = undefined; document.body.innerHTML = ""; startConversation.mockClear(); });

function mount(draw: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(draw as () => Element, host);
  return host;
}
const flush = () => new Promise((r) => setTimeout(r, 0));
const press = async (root: ParentNode, action: string): Promise<void> => {
  root.querySelector<HTMLButtonElement>(`[data-action="${action}"]`)?.click();
  await flush();
};
const sent = () => startConversation.mock.calls[0]?.[1] ?? "";

describe("a form dialog's error", () => {
  it("offers Investigate with the dialog's title and the error", async () => {
    mount(() => createComponent(FormDialog, { open: true, title: "Rename", error: "Name taken", onSubmit: () => undefined, onClose: () => undefined }));
    await press(document.body, "investigate");
    expect(sent()).toContain("Name taken");
    expect(sent()).toContain("- Page or section: Form dialog: Rename");
  });

  it("offers none without an error", () => {
    mount(() => createComponent(FormDialog, { open: true, title: "Rename", onSubmit: () => undefined, onClose: () => undefined }));
    expect(document.body.querySelector('[data-action="investigate"]')).toBeNull();
  });
});

describe("a plugin that failed", () => {
  it("offers Investigate with its name, error, id and workspace", async () => {
    const host = mount(() => createComponent(PluginFailed, { workspace: "dev", id: "git", name: "Git", error: "spawn failed" }));
    await press(host, "investigate");
    expect(sent()).toContain("Git failed.\nspawn failed");
    expect(sent()).toContain("`git`");
    expect(sent()).toContain("- Workspace: dev");
  });

  it("tells the name alone when it gave no error", async () => {
    const host = mount(() => createComponent(PluginFailed, { workspace: "dev", id: "git", name: "Git", error: null }));
    await press(host, "investigate");
    expect(sent()).toContain("Git failed.");
    expect(sent()).not.toContain("spawn failed");
  });
});

describe("a plugin that can't start", () => {
  it("offers Investigate with each root's reason and the plugin", async () => {
    const host = mount(() => createComponent(CantStartLine, {
      plugin: "rust",
      name: "Rust",
      unusable: [{ root: "~/.cargo", reason: "noHome" }, { root: "src", reason: "noFolder" }],
      extra: [{ root: "C:/data", reason: "appData" }],
    }));
    await press(host, "investigate");
    expect(sent()).toContain("C:/data");
    expect(sent()).toContain("`rust`");
    expect(sent()).toContain("- ~/.cargo: noHome");
    expect(sent()).toContain("- C:/data: appData");
  });
});
