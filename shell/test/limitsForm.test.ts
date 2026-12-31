// @vitest-environment jsdom
// The numeric-limit forms of Settings › This workspace (LimitsForm.tsx), drawn through the Claude
// Code card: a field is saved when left or on Enter, alone, and only when it changed; Saving… then
// Saved. say it; a value out of range or refused by the server stays in its field with its error;
// Escape puts the value in use back; Reset saves the default at once, after a commit of what was
// typed, and wins; saves go one after another, an older answer never overwriting newer typing; and
// another workspace first gets what was typed for it, never the next one.

import type { Workspace } from "@bindings/Workspace";
import { createComponent, createSignal } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, describe, expect, it, vi } from "vitest";
import { RpcFailure, codes } from "../src/api/rpc";
import { deferred, leave, press, typeIn } from "./fieldKeys";

const setSettings = vi.hoisted(() => vi.fn<(workspace: string, patch: unknown) => Promise<void>>(() => Promise.resolve()));
vi.mock("../src/state/client", async (importOriginal) => ({ ...(await importOriginal<object>()), setSettings }));

import { ClaudeSettings } from "../src/ui/settings/ClaudeSettings";
import { toasts } from "../src/state/toasts";

const workspace = (slug: string, idle = 10) => ({
  slug, name: slug.toUpperCase(), settings: { claudeStartSeconds: 60, claudeIdleMinutes: idle, claudeMaxProcesses: 4, claudeMaxMemoryMb: 4096 },
}) as unknown as Workspace;

let dispose: (() => void) | undefined;
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  setSettings.mockReset();
  setSettings.mockImplementation(() => Promise.resolve());
  for (const t of [...toasts.list]) toasts.dismiss(t.id);
});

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
  const status = () => host.querySelector("[data-save-status]")?.textContent;
  const error = (key: string) => host.querySelector(`#claude-settings-${key}-error`)?.textContent;
  return { host, field, status, error, type: (key: string, text: string) => { typeIn(field(key), text); }, show: (w: Workspace) => { setWs(w); } };
}

describe("a limits form", () => {
  it("has no Save button: a field left sends only itself, then says Saved.", async () => {
    const { host, field, type, status } = mount();
    expect(host.querySelector('button[type="submit"]')).toBeNull();
    type("claudeIdleMinutes", "20");
    expect(setSettings).not.toHaveBeenCalled();
    leave(field("claudeIdleMinutes"));
    expect(status()).toBe("Saving…");
    await vi.waitFor(() => { expect(status()).toBe("Saved."); });
    expect(setSettings.mock.calls).toEqual([["a", { claudeIdleMinutes: 20 }]]);
    expect(host.querySelector("output")?.getAttribute("data-state")).toBe("saved");
  });

  it("saves on Enter, and sends nothing for a field left unchanged", async () => {
    const { field, type, status } = mount();
    leave(field("claudeStartSeconds"));
    type("claudeStartSeconds", "60");
    press(field("claudeStartSeconds"), "Enter");
    expect(setSettings).not.toHaveBeenCalled();
    type("claudeStartSeconds", "90");
    press(field("claudeStartSeconds"), "Enter");
    await vi.waitFor(() => { expect(status()).toBe("Saved."); });
    expect(setSettings.mock.calls).toEqual([["a", { claudeStartSeconds: 90 }]]);
    // The value sent stays in the field until the snapshot has it: no flash of the old one.
    expect(field("claudeStartSeconds").value).toBe("90");
  });

  it("keeps a value out of range in its field, with its error, and sends nothing", async () => {
    const { field, type, error } = mount();
    type("claudeMaxProcesses", "17");
    leave(field("claudeMaxProcesses"));
    await vi.waitFor(() => { expect(error("claudeMaxProcesses")).toBe("Enter 0 for no limit, or a whole number of processes from 1 to 16."); });
    expect(setSettings).not.toHaveBeenCalled();
    expect(field("claudeMaxProcesses").value).toBe("17");
    expect(field("claudeMaxProcesses").getAttribute("aria-invalid")).toBe("true");
    expect(field("claudeMaxProcesses").getAttribute("aria-describedby")).toContain("claude-settings-claudeMaxProcesses-error");
    type("claudeMaxProcesses", "0");
    leave(field("claudeMaxProcesses"));
    await vi.waitFor(() => { expect(setSettings).toHaveBeenCalledWith("a", { claudeMaxProcesses: 0 }); });
  });

  it("shows the server's refusal on the field, and another failure under the card", async () => {
    const { host, field, type, error } = mount();
    setSettings.mockImplementationOnce(() => Promise.reject(new RpcFailure({ code: codes.invalidParams, message: "too many for this machine" })));
    type("claudeMaxProcesses", "12");
    leave(field("claudeMaxProcesses"));
    await vi.waitFor(() => { expect(error("claudeMaxProcesses")).toBe("too many for this machine"); });
    expect(field("claudeMaxProcesses").value).toBe("12");
    expect(host.querySelector("[data-save-error]")).toBeNull();

    setSettings.mockImplementationOnce(() => Promise.reject(new Error("the database is locked")));
    type("claudeIdleMinutes", "30");
    leave(field("claudeIdleMinutes"));
    await vi.waitFor(() => { expect(host.querySelector("[data-save-error]")?.textContent).toContain("the database is locked"); });
    expect(field("claudeIdleMinutes").value).toBe("30");
  });

  it("puts the value in use back on Escape", () => {
    const { field, type, error } = mount();
    type("claudeMaxProcesses", "99");
    leave(field("claudeMaxProcesses"));
    type("claudeMaxProcesses", "98");
    const esc = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    field("claudeMaxProcesses").dispatchEvent(esc);
    expect(esc.defaultPrevented).toBe(true);
    expect(field("claudeMaxProcesses").value).toBe("4");
    expect(error("claudeMaxProcesses")).toBeUndefined();
    // With nothing to put back, Escape is left to what is around.
    const again = new KeyboardEvent("keydown", { key: "Escape", bubbles: true, cancelable: true });
    field("claudeMaxProcesses").dispatchEvent(again);
    expect(again.defaultPrevented).toBe(false);
    expect(setSettings).not.toHaveBeenCalled();
  });

  it("saves the default with Reset, after what was typed, and Reset wins", async () => {
    const first = deferred();
    setSettings.mockImplementationOnce(() => first.promise);
    const { host, field, type, status } = mount();
    const reset = () => host.querySelector<HTMLButtonElement>('[data-action="reset-claudeStartSeconds"]');
    expect(reset()).toBeNull();
    type("claudeStartSeconds", "90");
    expect(reset()?.getAttribute("aria-label")).toBe("Reset to default: Start timeout");
    // Pressing Reset leaves the field first: its 90 is committed, then the default.
    leave(field("claudeStartSeconds"));
    reset()?.click();
    expect(field("claudeStartSeconds").value).toBe("60");
    expect(document.activeElement).toBe(field("claudeStartSeconds"));
    await vi.waitFor(() => { expect(setSettings.mock.calls).toEqual([["a", { claudeStartSeconds: 90 }]]); });
    first.resolve();
    await vi.waitFor(() => { expect(status()).toBe("Saved."); });
    expect(setSettings.mock.calls).toEqual([["a", { claudeStartSeconds: 90 }], ["a", { claudeStartSeconds: 60 }]]);
    expect(field("claudeStartSeconds").value).toBe("60");
    expect(reset()).toBeNull();
  });

  it("sends saves one after another, an older answer never overwriting newer typing", async () => {
    const first = deferred();
    setSettings.mockImplementationOnce(() => first.promise);
    const { field, type, status } = mount();
    type("claudeIdleMinutes", "20");
    leave(field("claudeIdleMinutes"));
    type("claudeIdleMinutes", "30");
    leave(field("claudeIdleMinutes"));
    type("claudeIdleMinutes", "40");
    // The second waits for the first.
    await vi.waitFor(() => { expect(setSettings).toHaveBeenCalledTimes(1); });
    expect(status()).toBe("Saving…");
    first.resolve();
    await vi.waitFor(() => { expect(setSettings).toHaveBeenCalledTimes(2); });
    expect(setSettings.mock.calls[1]).toEqual(["a", { claudeIdleMinutes: 30 }]);
    await vi.waitFor(() => { expect(status()).toBe("Saved."); });
    // What was typed since is kept, not replaced by an answer.
    expect(field("claudeIdleMinutes").value).toBe("40");
  });

  it("saves what was typed to the workspace it was typed for when the page moves to another", async () => {
    const { field, type, show } = mount();
    type("claudeIdleMinutes", "30");
    show(workspace("b", 15));
    expect(field("claudeIdleMinutes").value).toBe("15");
    await vi.waitFor(() => { expect(setSettings.mock.calls).toEqual([["a", { claudeIdleMinutes: 30 }]]); });
    // Leaving the field now sends nothing to b.
    leave(field("claudeIdleMinutes"));
    expect(setSettings).toHaveBeenCalledTimes(1);
  });

  it("says in a toast what could not be saved to the workspace left, not on the next one's field", async () => {
    const { field, type, show, error } = mount();
    type("claudeMaxProcesses", "99");
    show(workspace("b"));
    await vi.waitFor(() => { expect(toasts.list.length).toBe(1); });
    const toast = toasts.list[0];
    expect(toast?.kind === "view" ? toast.view.text : "").toContain("was not saved in A");
    expect(error("claudeMaxProcesses")).toBeUndefined();
    expect(field("claudeMaxProcesses").value).toBe("4");
    expect(setSettings).not.toHaveBeenCalled();
  });

  it("sends what was typed when the page closes", async () => {
    const { type } = mount();
    type("claudeMaxMemoryMb", "8192");
    dispose?.();
    dispose = undefined;
    await vi.waitFor(() => { expect(setSettings.mock.calls).toEqual([["a", { claudeMaxMemoryMb: 8192 }]]); });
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

  it("puts a field's error on a row of its own under the field", async () => {
    const { host, field, type } = mount();
    type("claudeMaxProcesses", "99");
    leave(field("claudeMaxProcesses"));
    const error = await vi.waitFor(() => {
      const el = host.querySelector("#claude-settings-claudeMaxProcesses-error");
      if (el === null) throw new Error("no error yet");
      return el;
    });
    // Under the row's words and field, not in the field's column beside the label.
    expect(error.parentElement?.querySelector("#claude-settings-claudeMaxProcesses-label")).not.toBeNull();
  });
});
