// @vitest-environment jsdom
// The numeric-limit forms of Settings › This workspace (LimitsForm.tsx), drawn through the Claude
// Code card: Save sends only what changed and says so; a value out of range is shown on its field
// and nothing is sent; Reset puts the default back; and another workspace drops what was typed.

import type { Workspace } from "@bindings/Workspace";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";

const setSettings = vi.hoisted(() => vi.fn<(workspace: string, patch: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), setSettings }));

import { ClaudeSettings } from "../src/ui/settings/ClaudeSettings";

const workspace = (slug: string) => ({
  slug, name: slug, settings: { claudeStartSeconds: 60, claudeIdleMinutes: 10, claudeMaxProcesses: 4, claudeMaxMemoryMb: 4096 },
}) as unknown as Workspace;

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setSettings.mockClear();
});

async function settle(): Promise<void> {
  for (let i = 0; i < 10; i += 1) await Promise.resolve();
}

function mount() {
  const [ws, setWs] = createSignal(workspace("a"));
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => createComponent(ClaudeSettings, { get workspace() { return ws(); } }), host);
  const field = (key: string) => {
    const el = host.querySelector(`input[data-setting="${key}"]`);
    if (!(el instanceof HTMLInputElement)) throw new Error(`no field ${key}`);
    return el;
  };
  const type = (key: string, text: string) => {
    const el = field(key);
    el.value = text;
    el.dispatchEvent(new InputEvent("input", { bubbles: true }));
  };
  const save = () => { host.querySelector("form")?.requestSubmit(); };
  return { host, field, type, save, switchTo: (slug: string) => { setWs(workspace(slug)); } };
}

describe("a limits form", () => {
  it("sends only the changed field, then says it saved", async () => {
    const { host, type, save } = mount();
    type("claudeIdleMinutes", "20");
    save();
    await settle();
    expect(setSettings).toHaveBeenCalledWith("a", { claudeIdleMinutes: 20 });
    expect(host.querySelector("output")?.textContent).toBe("Saved.");
  });

  it("shows a value out of range on its field and sends nothing", async () => {
    const { host, field, type, save } = mount();
    type("claudeMaxProcesses", "99");
    save();
    await settle();
    expect(setSettings).not.toHaveBeenCalled();
    expect(field("claudeMaxProcesses").getAttribute("aria-invalid")).toBe("true");
    expect(host.querySelector("#claude-settings-claudeMaxProcesses-error")?.textContent).not.toBe("");
  });

  it("words 0 processes as no limit beside the field and in its hint, and a count as a count", () => {
    const { host, field, type } = mount();
    const unit = () => field("claudeMaxProcesses").closest("label")?.textContent.trim();
    const hint = host.querySelector("#claude-settings-claudeMaxProcesses-hint")?.textContent ?? "";
    expect(hint).toContain("0 for no limit, or 1 to 16. Default: no limit.");
    expect(hint).toContain("memory up to Memory per process tree");
    expect(hint).not.toContain("{memory}");
    expect(unit()).toBe("processes");
    type("claudeMaxProcesses", "0");
    expect(unit()).toBe("processes (no limit)");
    type("claudeMaxProcesses", "1");
    expect(unit()).toBe("process");
  });

  it("saves 0 processes, and refuses 17 without asking for \"0 processes\"", async () => {
    const { host, type, save } = mount();
    type("claudeMaxProcesses", "17");
    save();
    await settle();
    expect(setSettings).not.toHaveBeenCalled();
    expect(host.querySelector("#claude-settings-claudeMaxProcesses-error")?.textContent).toBe("Enter 0 for no limit, or a whole number of processes from 1 to 16.");
    type("claudeMaxProcesses", "0");
    save();
    await settle();
    expect(setSettings).toHaveBeenCalledWith("a", { claudeMaxProcesses: 0 });
  });

  it("puts the default back with Reset, drawn only away from the default, and focuses the field", () => {
    const { host, field, type } = mount();
    const reset = () => host.querySelector<HTMLButtonElement>('[data-action="reset-claudeStartSeconds"]');
    expect(reset()).toBeNull();
    type("claudeStartSeconds", "90");
    expect(reset()?.getAttribute("aria-label")).toBe("Reset to default: Start timeout");
    reset()?.click();
    expect(field("claudeStartSeconds").value).toBe("60");
    expect(reset()).toBeNull();
    expect(document.activeElement).toBe(field("claudeStartSeconds"));
  });

  it("puts a field's error on a row of its own under the field, tied to it", async () => {
    const { host, field, type, save } = mount();
    type("claudeMaxProcesses", "99");
    save();
    await settle();
    const error = host.querySelector("#claude-settings-claudeMaxProcesses-error");
    // Under the row's words and field, not in the field's column beside the label.
    expect(error?.parentElement?.querySelector("#claude-settings-claudeMaxProcesses-label")).not.toBeNull();
    expect(field("claudeMaxProcesses").getAttribute("aria-describedby")).toContain("claude-settings-claudeMaxProcesses-error");
  });

  it("drops what was typed when the page moves to another workspace", () => {
    const { field, type, switchTo } = mount();
    type("claudeIdleMinutes", "30");
    switchTo("b");
    expect(field("claudeIdleMinutes").value).toBe("10");
  });
});
