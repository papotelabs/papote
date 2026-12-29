// @vitest-environment jsdom
// Settings › Workspace › Folder drawn (WorkspaceFolder.tsx): "Current folder" follows the
// snapshot's `folder` from one path to another, as the topic's patch changes it after a save,
// without the page being drawn again.

import type { Workspace } from "@bindings/Workspace";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { createStore } from "solid-js/store";
import { afterEach, describe, expect, it, vi } from "vitest";

const setSettings = vi.hoisted(() => vi.fn<(workspace: string, patch: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), setSettings }));

import { WorkspaceFolder } from "../src/ui/settings/WorkspaceFolder";

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setSettings.mockClear();
});

function mount(folder: string | null) {
  const [ws, setWs] = createStore({ slug: "sample", name: "Sample", settings: {}, folder, avatar: null } as unknown as Workspace);
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(WorkspaceFolder, { workspace: ws }), host);
  const current = () => host.querySelector("[data-folder-current]")?.textContent;
  return { host, setWs, current };
}

describe("the current folder", () => {
  it("follows the snapshot from one path to another", () => {
    const { setWs, current } = mount("/work/a");
    expect(current()).toBe("/work/a");
    setWs("folder", "/work/b");
    expect(current()).toBe("/work/b");
    setWs("folder", null);
    expect(current()).toBe("None");
    setWs("folder", "/work/c");
    expect(current()).toBe("/work/c");
  });

  it("shows the folder saved, then the snapshot's once its patch comes", async () => {
    const { host, setWs, current } = mount("/work/a");
    const input = host.querySelector<HTMLInputElement>("#folder-input");
    if (!input) throw new Error("no folder field");
    input.value = "/work/b";
    input.dispatchEvent(new InputEvent("input", { bubbles: true }));
    host.querySelector("form")?.requestSubmit();
    await vi.waitFor(() => { expect([...host.querySelectorAll("output")].map((o) => o.textContent)).toContain("Saved."); });
    expect(setSettings).toHaveBeenCalledWith("sample", { folder: "/work/b" });
    expect(current()).toBe("/work/b");
    setWs("folder", "/work/b");
    expect(current()).toBe("/work/b");
    setWs("folder", "/work/a");
    expect(current()).toBe("/work/a");
  });
});
