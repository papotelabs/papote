// @vitest-environment jsdom
// The frame's parts drawn in a page (review S6): the reserved keys behind a modal dialog, the header
// tabs' moves as keymap commands, the toast stack's live regions, the boot screen's slow view, and
// the All tabs list's eye from the keyboard.

import type { PluginTab } from "../src/state/plugins";
import { createComponent } from "solid-js";
import { render } from "solid-js/web";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";

const palette = vi.hoisted(() => ({ toggle: vi.fn(), close: vi.fn() }));
vi.mock("../src/state/palette", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  togglePalette: palette.toggle,
  closePalette: palette.close,
}));
const address = vi.hoisted(() => ({ conversation: null as string | null }));
vi.mock("../src/state/router", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  conversationParam: () => address.conversation,
}));
const opened = vi.hoisted(() => ({ entries: [] as string[] }));
vi.mock("../src/state/notifications", async (importOriginal) => ({
  ...(await importOriginal<object>()),
  openEntry: (n: { id: string }, href: string | null) => { opened.entries.push(`${n.id} ${String(href)}`); },
}));

import type { ChoiceOptions } from "@bindings/ChoiceOptions";
import type { WorkspaceSnapshot } from "@bindings/WorkspaceSnapshot";
import type { Boot } from "../src/state/bootController";
import { setChoices } from "../src/state/choices";
import { StatusBar } from "../src/ui/frame/StatusBar";
import { lendTabMove } from "../src/state/tabStripKeys";
import { toasts } from "../src/state/toasts";
import { updatePrefs } from "../src/state/notificationPrefs";
import { BootPanel } from "../src/ui/boot/BootPanel";
import { AllTabs } from "../src/ui/frame/AllTabs";
import { Toasts } from "../src/ui/frame/Toasts";
import { KeymapHost } from "../src/ui/keys/KeymapHost";

let dispose: (() => void) | undefined;
beforeAll(() => {
  vi.stubGlobal("ResizeObserver", class { observe(): void { /* none */ } disconnect(): void { /* none */ } });
  // The palette scrolls its chosen row into view; jsdom lays nothing out.
  if (typeof Element.prototype.scrollIntoView !== "function") {
    Element.prototype.scrollIntoView = function scrollIntoView(this: Element) { /* nothing to scroll */ };
  }
  // jsdom's <dialog> may lack the modal calls: a plain open is enough here.
  if (typeof HTMLDialogElement.prototype.showModal !== "function") {
    HTMLDialogElement.prototype.showModal = function showModal(this: HTMLDialogElement) { this.open = true; };
    HTMLDialogElement.prototype.close = function close(this: HTMLDialogElement) { this.open = false; };
  }
});
afterEach(() => {
  dispose?.();
  dispose = undefined;
  document.body.innerHTML = "";
  palette.toggle.mockClear();
  palette.close.mockClear();
});

function mount(view: () => unknown): HTMLElement {
  const host = document.createElement("div");
  document.body.append(host);
  dispose = render(() => view() as never, host);
  return host;
}

const key = (target: EventTarget, init: KeyboardEventInit) => {
  const e = new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init });
  target.dispatchEvent(e);
  return e;
};

describe("the reserved keys behind a modal dialog", () => {
  it("Mod+K and Mod+, do nothing while a dialog is open, and work once it is closed", () => {
    mount(() => createComponent(KeymapHost, { workspace: null }));
    const dialog = document.createElement("dialog");
    dialog.setAttribute("open", "");
    document.body.append(dialog);
    const settings = key(document.body, { key: ",", code: "Comma", ctrlKey: true });
    key(document.body, { key: "k", code: "KeyK", ctrlKey: true });
    expect(palette.toggle).not.toHaveBeenCalled();
    expect(palette.close).not.toHaveBeenCalled();
    expect(settings.defaultPrevented).toBe(false);
    dialog.remove();
    key(document.body, { key: "k", code: "KeyK", ctrlKey: true });
    expect(palette.toggle).toHaveBeenCalledTimes(1);
  });
});

describe("the header tabs' moves", () => {
  it("are keymap commands of the tab strip's scope: Alt+Shift+← moves the focused tab", () => {
    mount(() => createComponent(KeymapHost, { workspace: null }));
    const strip = document.createElement("div");
    strip.dataset.keyScope = "tab-strip";
    const tab = document.createElement("a");
    tab.href = "#";
    tab.dataset.key = "files";
    strip.append(tab);
    document.body.append(strip);
    const move = vi.fn();
    const giveBack = lendTabMove(move, () => strip);
    tab.focus();
    const e = key(tab, { key: "ArrowLeft", code: "ArrowLeft", altKey: true, shiftKey: true });
    expect(move).toHaveBeenCalledWith("files", -1);
    expect(e.defaultPrevented).toBe(true);
    // Down the tabs rail, Alt+Shift+↑ and ↓ move it too, toward the start and the end.
    move.mockClear();
    key(tab, { key: "ArrowUp", code: "ArrowUp", altKey: true, shiftKey: true });
    key(tab, { key: "ArrowDown", code: "ArrowDown", altKey: true, shiftKey: true });
    expect(move.mock.calls).toEqual([["files", -1], ["files", 1]]);
    // Outside the strip the same key is not a tab move.
    move.mockClear();
    tab.blur();
    key(document.body, { key: "ArrowRight", code: "ArrowRight", altKey: true, shiftKey: true });
    expect(move).not.toHaveBeenCalled();
    giveBack();
  });
});

describe("the toast stack", () => {
  it("is no live region itself: each toast is its own", () => {
    const host = mount(() => createComponent(Toasts, {}));
    const owner = {};
    const id = toasts.pushView(owner, null, "Dice", { text: "Rolled a 6" }, null);
    const app = toasts.pushApp(owner, "rebuild", { title: "The rebuild failed" }, null);
    const stack = host.querySelector("[data-toasts]");
    expect(stack?.hasAttribute("aria-live")).toBe(false);
    expect(host.querySelector(`[data-toast="${String(id)}"]`)?.tagName).toBe("OUTPUT");
    expect(host.querySelector(`[data-toast="${String(app)}"]`)?.getAttribute("role")).toBe("alert");
    toasts.dismiss(id);
    toasts.dismiss(app);
  });

  it("a press on a bell entry's toast opens its conversation; its buttons keep their own action", () => {
    const host = mount(() => createComponent(Toasts, {}));
    const entry = { id: "n_1", kind: "needs-you" as const, title: "Plan", body: "Which colour?", workspace: "diet", conversation: "c_1", read: false, at: 0 };
    const id = toasts.pushBell(entry, null);
    const toast = host.querySelector<HTMLElement>(`[data-toast="${String(id)}"]`);
    expect(toast?.dataset.opens).toBe("open");
    // The title, the text and the card itself open it.
    toast?.querySelector<HTMLElement>("b")?.click();
    toast?.querySelector<HTMLElement>("[data-fold]")?.click();
    toast?.click();
    expect(opened.entries).toEqual(Array.from({ length: 3 }, () => "n_1 /w/diet?c=c_1"));
    // Answer opens it once, not once more for the card under it.
    toast?.querySelector<HTMLElement>("[data-action='entry-answer']")?.click();
    expect(opened.entries).toHaveLength(4);
    // No button sits in another: the card is no button itself.
    expect(toast?.closest("button")).toBeNull();
    expect(toast?.querySelector("button button")).toBeNull();
    // The ✕ closes the toast and opens nothing.
    const buttons = toast?.querySelectorAll<HTMLElement>("button") ?? [];
    buttons[buttons.length - 1]?.click();
    expect(opened.entries).toHaveLength(4);
    expect(host.querySelector(`[data-toast="${String(id)}"]`)).toBeNull();
    opened.entries.length = 0;
  });

  it("a toast whose buttons do something else (Unlock…) opens nothing when pressed", () => {
    const host = mount(() => createComponent(Toasts, {}));
    const id = toasts.pushBell({ id: "n_2", kind: "notice", title: "The secret store is locked", workspace: "diet", secretStoreLocked: true, read: false, at: 0 }, null);
    const toast = host.querySelector<HTMLElement>(`[data-toast="${String(id)}"]`);
    expect(toast?.dataset.opens).toBeUndefined();
    toast?.querySelector<HTMLElement>("b")?.click();
    expect(opened.entries).toEqual([]);
    toasts.dismiss(id);
  });

  it("draws the newest nearest its corner, and drops a pointer's press on a toast it just pushed away", () => {
    const host = mount(() => createComponent(Toasts, {}));
    const stack = host.querySelector<HTMLElement>("[data-toasts]");
    const first = toasts.pushView({}, null, "Dice", { text: "Rolled a 2" }, null);
    const second = toasts.pushView({}, null, "Dice", { text: "Rolled a 5" }, null);
    const order = () => [...host.querySelectorAll<HTMLElement>("[data-toast]")].map((el) => Number(el.dataset.toast));
    // Bottom left by default: the newest last, nearest the bottom edge.
    expect([stack?.dataset.side, stack?.dataset.edge]).toEqual(["left", "bottom"]);
    expect(order()).toEqual([first, second]);
    const close = host.querySelector<HTMLElement>(`[data-toast="${String(first)}"] button`);
    close?.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, detail: 1 }));
    expect(order()).toEqual([first, second]);
    // Another corner moves the stack at once: at the top the newest is first. The focus stays on its control.
    const kept = [first, second].map((id) => host.querySelector<HTMLElement>(`[data-toast="${String(id)}"] button`));
    for (const [i, position] of (["top-right", "bottom-right", "top-right", "bottom-right"] as const).entries()) {
      const control = kept[i < 2 ? 0 : 1];
      control?.focus();
      updatePrefs((p) => { p.toastPosition = position; });
      expect(document.activeElement).toBe(control);
    }
    updatePrefs((p) => { p.toastPosition = "top-right"; });
    expect([stack?.dataset.side, stack?.dataset.edge]).toEqual(["right", "top"]);
    expect(order()).toEqual([second, first]);
    // The keyboard's press (detail 0) goes through: the focus moved with the toast.
    close?.dispatchEvent(new MouseEvent("click", { bubbles: true, cancelable: true, detail: 0 }));
    expect(order()).toEqual([second]);
    toasts.dismiss(second);
    updatePrefs((p) => { p.toastPosition = "bottom-left"; });
  });

  it("a view's error toast puts its action and Investigate on one line under its words", () => {
    const host = mount(() => createComponent(Toasts, {}));
    const run = vi.fn();
    const id = toasts.pushView({}, null, "Git", { text: "The branch list did not come", tone: "danger", cause: "git: exit 128", action: { label: "Retry", open: "https://example.com/pulls" } }, run);
    const toast = host.querySelector<HTMLElement>(`[data-toast="${String(id)}"]`);
    // One line holds both, under the words: no button takes a column of its own beside them.
    const line = toast?.querySelector<HTMLElement>("[data-fold]");
    expect(line?.querySelector("[data-action='toast-action']")?.textContent).toContain("Retry");
    expect(line?.querySelector("[data-host]")?.textContent).toContain("example.com");
    expect(line?.querySelector("[data-action='investigate']")).not.toBeNull();
    line?.querySelector<HTMLElement>("[data-action='toast-action']")?.click();
    expect(run).toHaveBeenCalledTimes(1);
    toasts.dismiss(id);
  });
});

describe("the boot screen's slow view", () => {
  it("keeps the live region on the step line, not on Show details and the log", () => {
    const status = { step: "server", phase: { kind: "starting" }, log: [{ atMs: 0, source: "server", level: "info", text: "listening" }] };
    const boot = { status: () => status, slow: () => true, waiting: () => null } as unknown as Boot;
    const host = mount(() => createComponent(BootPanel, { boot }));
    const slow = host.querySelector("[data-boot-state=slow]");
    expect(slow?.tagName).toBe("DIV");
    expect(host.querySelectorAll('output, [role="status"], [aria-live]')).toHaveLength(1);
    host.querySelector<HTMLButtonElement>("[aria-controls=boot-log]")?.click();
    const log = host.querySelector("#boot-log");
    expect(log?.textContent).toContain("listening");
    expect(log?.closest('output, [role="status"], [aria-live]')).toBeNull();
    expect(log?.getAttribute("role")).toBe("region");
    expect(log?.getAttribute("aria-label")).toBe("Start-up log");
    expect((log as HTMLElement | null)?.tabIndex).toBe(0);
  });
});

describe("the All tabs list", () => {
  const tab = (segment: string, title: string) =>
    ({ segment, plugin: { id: segment, name: title }, tab: { title, icon: "file" } }) as unknown as PluginTab;

  it("shows or hides the focused row's tab on Space; its eye is out of the option's tree and the tab order", () => {
    const onHide = vi.fn();
    const host = mount(() =>
      createComponent(AllTabs, {
        slug: "dev",
        tabs: [tab("files", "Files"), tab("git", "Git")],
        hidden: new Set(["git"]),
        current: null,
        hiddenCurrent: null,
        status: "ready",
        error: null,
        anchorRef: () => undefined,
        onHide,
        onMove: () => undefined,
        onReset: () => undefined,
      }),
    );
    host.querySelector<HTMLButtonElement>("[data-action=all-tabs]")?.click();
    const options = [...document.querySelectorAll<HTMLElement>('[role="option"]')];
    expect(options).toHaveLength(2);
    // The eye is no control inside the option (axe's nested-interactive): not a button, not focusable, hidden from the tree.
    const eye = options[0]?.querySelector<HTMLElement>("[data-action=hide-tab]");
    expect(eye?.tagName).toBe("SPAN");
    expect(eye?.hasAttribute("tabindex")).toBe(false);
    expect(options[0]?.querySelector("button, a, input, [tabindex]")).toBeNull();
    expect(eye?.getAttribute("aria-hidden")).toBe("true");
    // A click on it hides the tab, and does not pick the row.
    eye?.click();
    expect(onHide).toHaveBeenLastCalledWith("files", true);
    expect(document.querySelectorAll('[role="option"]')).toHaveLength(2);
    onHide.mockClear();
    const space = (row: HTMLElement | undefined) => { if (row) key(row, { key: " ", code: "Space" }); };
    space(options[0]);
    expect(onHide).toHaveBeenLastCalledWith("files", true);
    space(options[1]);
    expect(onHide).toHaveBeenLastCalledWith("git", false);
  });
});

describe("the status bar's model chip", () => {
  const snapshot = (conversations: Record<string, unknown>) =>
    ({ workspace: { slug: "dev", settings: { maxStepsPerTurn: 100, maxCostPerTurn: 5 } }, conversations }) as unknown as WorkspaceSnapshot;

  it("reads `?c=` as a conversation id only: `toString` finds none", () => {
    address.conversation = "toString";
    const host = mount(() => createComponent(StatusBar, { snapshot: snapshot({}) }));
    expect(host.querySelector('[data-status="model"]')).toBeNull();
    address.conversation = null;
  });

  it("shows the open conversation's provider and model by name, never their ids", () => {
    address.conversation = "c1";
    const host = mount(() => createComponent(StatusBar, { snapshot: snapshot({ c1: { provider: "demo", model: "demo" } }) }));
    // No options yet: the provider's known name, the model's id as the last resort.
    expect(host.querySelector('[data-status="model"]')?.textContent).toContain("Demo · demo");
    const options = { agents: [], providers: [{ id: "demo", label: "Demo provider", models: [{ id: "demo", label: "Demo model" }] }] };
    setChoices({ status: "ready", error: null, options: options as unknown as ChoiceOptions });
    expect(host.querySelector('[data-status="model"]')?.textContent).toContain("Demo provider · Demo model");
    setChoices({ status: "loading", error: null, options: null });
    address.conversation = null;
  });
});
